//! Application state that is not note content: the last workspace, recent
//! workspaces, and per-workspace sessions. It lives in the OS config directory,
//! never inside a workspace, and is written atomically.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::notes::NoteId;
use crate::workspace::atomic_write;

mod panes;
mod writer;
pub use panes::{PaneLayout, PaneTabs, SplitPane, TabKey};

pub const APP_DIR: &str = "Nodus";
pub const STATE_FILE: &str = "state.json";
pub const MAX_RECENTS: usize = 10;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EditorMode {
    #[default]
    Source,
    LivePreview,
    Reading,
}

/// A reading position independent of unmeasured preceding block heights.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ReadingAnchor {
    pub block: usize,
    pub offset: f32,
}

/// Restored editor position for one note.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NotePosition {
    pub cursor: usize,
    pub scroll_y: f32,
    /// Legacy estimated reading scroll distance. A block anchor is authoritative
    /// when available; source-editor scroll remains independent.
    pub reading_scroll_y: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reading_anchor: Option<ReadingAnchor>,
    pub mode: Option<EditorMode>,
    /// Source extent loaded before restoring a reading scroll offset.
    pub reading_lines: usize,
}

/// Persisted state for one workspace. A missing field in an older state file
/// falls back to its default instead of failing to load.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct SessionState {
    pub tabs: Vec<NoteId>,
    pub recent_notes: Vec<NoteId>,
    pub active: Option<NoteId>,
    pub reading: bool,
    pub live_preview: bool,
    pub sidebar_width: f32,
    pub backlinks_open: bool,
    pub graph_open: bool,
    /// Per-note cursor and scroll offsets, keyed by note.
    pub positions: BTreeMap<NoteId, NotePosition>,
    pub pane_layout: Option<PaneLayout>,
}

impl Default for SessionState {
    fn default() -> Self {
        Self {
            tabs: Vec::new(),
            recent_notes: Vec::new(),
            active: None,
            reading: false,
            live_preview: false,
            sidebar_width: 240.0,
            backlinks_open: false,
            graph_open: false,
            positions: BTreeMap::new(),
            pane_layout: None,
        }
    }
}

fn default_graph_motion() -> bool {
    true
}

/// Everything Nodus remembers between launches.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AppState {
    pub plugins: crate::plugins::Plugins,
    #[serde(skip)]
    storage_path: Option<PathBuf>,
    #[serde(skip)]
    writer: std::sync::Arc<std::sync::OnceLock<Result<writer::Writer<AppState>, String>>>,
    // Loading defaults after an I/O error must not authorize overwriting the original.
    #[serde(skip)]
    load_error: Option<String>,
    pub preferences: crate::preferences::Preferences,
    pub bookmarks: BTreeMap<String, Vec<crate::preferences::Bookmark>>,
    pub daily_preferences: crate::daily_notes::DailyPreferences,
    pub last_workspace: Option<PathBuf>,
    pub recent_workspaces: Vec<PathBuf>,
    /// Global graph presentation preferences.
    #[serde(default)]
    pub graph_sound: bool,
    #[serde(default = "default_graph_motion")]
    pub graph_motion: bool,
    /// Keyed by [`workspace_key`].
    pub sessions: BTreeMap<String, SessionState>,
}

impl AppState {
    /// The default state path: `%APPDATA%\Nodus\state.json` on Windows,
    /// `~/.config/Nodus/state.json` on Linux, and the equivalent on macOS.
    pub fn default_path() -> Option<PathBuf> {
        dirs::config_dir().map(|directory| directory.join(APP_DIR).join(STATE_FILE))
    }

    pub fn load() -> Self {
        Self::default_path()
            .map(|path| Self::load_from(&path))
            .unwrap_or_default()
    }

    /// Preserve damaged files separately. If reading or preservation fails,
    /// keep the session in memory and require a reload before overwriting it.
    pub fn load_from(path: &Path) -> Self {
        let mut state = match Self::try_load(path) {
            Ok(state) => state,
            Err(error) => Self {
                load_error: Some(error.to_string()),
                ..Self::default()
            },
        };
        state.storage_path = Some(path.to_path_buf());
        state
    }

    fn try_load(path: &Path) -> std::io::Result<Self> {
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self::default());
            }
            Err(error) => return Err(error),
        };
        if let Ok(mut state) = serde_json::from_slice::<Self>(&bytes) {
            state.preferences = state.preferences.normalized();
            return Ok(state);
        }
        let mut backup = path.with_extension("corrupt.json");
        let mut number = 1;
        while backup.try_exists()? {
            number += 1;
            backup = path.with_extension(format!("corrupt.{number}.json"));
        }
        fs::rename(path, backup)?;
        Ok(Self::default())
    }

    /// Queue the latest complete state. Clones share the writer, so a later
    /// synchronous settings save cannot be overwritten by an older session.
    pub fn save_background(&self) -> Result<async_channel::Receiver<Result<(), String>>> {
        let writer = self
            .writer
            .get_or_init(|| {
                writer::Writer::start(|state: AppState| {
                    state.save_direct().map_err(|error| format!("{error:#}"))
                })
            })
            .as_ref()
            .map_err(|error| anyhow::anyhow!(error.clone()))?;
        let mut snapshot = self.clone();
        // A waiting snapshot must not retain its own writer channel.
        snapshot.writer = Default::default();
        writer.submit(snapshot).map_err(anyhow::Error::msg)
    }

    pub fn save(&self) -> Result<()> {
        self.save_background()?
            .recv_blocking()
            .context("Session writer stopped before saving")?
            .map_err(anyhow::Error::msg)
    }

    fn save_direct(&self) -> Result<()> {
        let path = self
            .storage_path
            .clone()
            .or_else(Self::default_path)
            .context("this system has no config directory for Nodus state")?;
        self.save_to(&path)
    }

    pub fn save_to(&self, path: &Path) -> Result<()> {
        if self.storage_path.as_deref() == Some(path)
            && let Some(error) = &self.load_error
        {
            anyhow::bail!(
                "Session could not be loaded safely. Check storage and restart Nodus. {error}"
            );
        }
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)
                .with_context(|| format!("could not create {}", parent.display()))?;
        }
        let json = serde_json::to_string_pretty(self).context("could not serialize Nodus state")?;
        atomic_write(path, &json)
    }

    /// Make a workspace the most recent one, without duplicates.
    pub fn remember_workspace(&mut self, path: impl AsRef<Path>) {
        let path =
            std::path::absolute(path.as_ref()).unwrap_or_else(|_| path.as_ref().to_path_buf());
        let key = workspace_key(&path);
        self.recent_workspaces
            .retain(|candidate| workspace_key(candidate) != key);
        self.recent_workspaces.insert(0, path.clone());
        self.recent_workspaces.truncate(MAX_RECENTS);
        self.last_workspace = Some(path);
    }

    pub fn forget_workspace(&mut self, path: impl AsRef<Path>) {
        let key = workspace_key(path.as_ref());
        self.recent_workspaces
            .retain(|candidate| workspace_key(candidate) != key);
        self.sessions.remove(&key);
        if self
            .last_workspace
            .as_ref()
            .is_some_and(|last| workspace_key(last) == key)
        {
            self.last_workspace = self.recent_workspaces.first().cloned();
        }
    }

    pub fn session(&self, workspace: impl AsRef<Path>) -> Option<&SessionState> {
        self.sessions.get(&workspace_key(workspace.as_ref()))
    }

    pub fn session_mut(&mut self, workspace: impl AsRef<Path>) -> &mut SessionState {
        self.sessions
            .entry(workspace_key(workspace.as_ref()))
            .or_default()
    }

    pub fn set_session(&mut self, workspace: impl AsRef<Path>, session: SessionState) {
        self.sessions
            .insert(workspace_key(workspace.as_ref()), session);
    }
}

/// Stable, case-insensitive key for a workspace path.
pub fn workspace_key(path: &Path) -> String {
    path.to_string_lossy()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_lowercase()
}

/// Validate that a persisted session only references notes that still exist.
/// Missing notes are dropped; the active note falls back to the last tab.
pub fn reconcile_session(session: &mut SessionState, notes: &[NoteId]) {
    let existing: std::collections::HashSet<&NoteId> = notes.iter().collect();
    if let Some(layout) = &mut session.pane_layout {
        layout.normalize_ratio();
        let keys: Vec<_> = layout
            .tabs
            .primary
            .iter()
            .chain(&layout.tabs.secondary)
            .filter(|key| match key {
                TabKey::Note(note) => existing.contains(note),
                TabKey::Image(_) => true,
            })
            .cloned()
            .collect();
        layout.tabs.restore_loaded(&keys);
        for key in keys {
            if let TabKey::Note(note) = key
                && !session.tabs.contains(&note)
            {
                session.tabs.push(note);
            }
        }
    }
    let mut seen_recent = std::collections::HashSet::new();
    session
        .recent_notes
        .retain(|note| existing.contains(note) && seen_recent.insert(note.clone()));
    session
        .recent_notes
        .truncate(crate::navigation::switcher::MAX_RECENT_NOTES);
    session.tabs.retain(|note| existing.contains(note));
    session.tabs.dedup();
    session.positions.retain(|note, _| existing.contains(note));
    for position in session.positions.values_mut() {
        if position
            .reading_anchor
            .is_some_and(|anchor| !anchor.offset.is_finite() || anchor.offset < 0.0)
        {
            position.reading_anchor = None;
        }
        if !position.scroll_y.is_finite() || position.scroll_y < 0.0 {
            position.scroll_y = 0.0;
        }
        if !position.reading_scroll_y.is_finite() || position.reading_scroll_y < 0.0 {
            position.reading_scroll_y = 0.0;
        }
    }
    if session
        .active
        .as_ref()
        .is_some_and(|active| !existing.contains(active))
    {
        session.active = session.tabs.last().cloned();
    }
    if session.active.is_none() {
        session.active = session.tabs.last().cloned();
    }
    if !session.sidebar_width.is_finite() {
        session.sidebar_width = SessionState::default().sidebar_width;
    }
    session.sidebar_width = session.sidebar_width.clamp(180.0, 480.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(path: &str) -> NoteId {
        NoteId::parse(path).unwrap()
    }

    #[test]
    fn round_trips_through_json() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        let mut state = AppState::default();
        state.remember_workspace(dir.path());
        let session = state.session_mut(dir.path());
        session.tabs = vec![note("A.md"), note("Notes/B.md")];
        session.active = Some(note("Notes/B.md"));
        session.reading = true;
        session.positions.insert(
            note("Notes/B.md"),
            NotePosition {
                cursor: 42,
                scroll_y: 180.0,
                reading_scroll_y: 96.0,
                ..NotePosition::default()
            },
        );
        state.save_to(&path).unwrap();

        let loaded = AppState::load_from(&path);
        assert_eq!(loaded.last_workspace, state.last_workspace);
        let session = loaded.session(dir.path()).unwrap();
        assert_eq!(session.tabs.len(), 2);
        assert!(session.reading);
        assert_eq!(session.active, Some(note("Notes/B.md")));
        assert_eq!(
            session.positions.get(&note("Notes/B.md")),
            Some(&NotePosition {
                cursor: 42,
                scroll_y: 180.0,
                reading_scroll_y: 96.0,
                ..NotePosition::default()
            })
        );
    }

    #[test]
    fn missing_state_is_empty() {
        let dir = tempfile::tempdir().unwrap();
        let state = AppState::load_from(&dir.path().join("nothing.json"));
        assert!(state.last_workspace.is_none());
        assert!(state.recent_workspaces.is_empty());
        assert!(state.sessions.is_empty());
    }

    #[test]
    fn loading_an_older_profile_upgrades_typography_once_and_keeps_the_chosen_scheme() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("state.json");
        let new_profile = AppState::load_from(&path);
        assert_eq!(
            new_profile.preferences.theme_id,
            crate::themes::DEFAULT_THEME
        );
        assert_eq!(
            new_profile.preferences.color_scheme,
            crate::themes::ColorScheme::Dark
        );
        atomic_write(
            &path,
            r#"{"preferences":{
            "theme_id":"rune:onedarkpro", "color_scheme":"system",
            "font_size":18, "line_height":1.8, "editor_width":860
        }}"#,
        )
        .unwrap();
        let mut state = AppState::load_from(&path);
        assert_eq!(state.preferences.theme_id, "rune:onedarkpro");
        assert_eq!(
            state.preferences.color_scheme,
            crate::themes::ColorScheme::System
        );
        assert_eq!(state.preferences.font_size, 18.0);
        assert_eq!(state.preferences.line_height, 1.8);
        assert_eq!(state.preferences.editor_width, 696.0);
        state.preferences.editor_width = 860.0;
        state.save().unwrap();
        assert_eq!(AppState::load_from(&path).preferences, state.preferences);
    }

    #[test]
    fn saving_loaded_state_keeps_its_explicit_storage_path() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("isolated/state.json");
        let mut state = AppState::load_from(&path);
        state.graph_sound = true;
        state.save().unwrap();
        assert!(AppState::load_from(&path).graph_sound);
        let json = fs::read_to_string(&path).unwrap();
        assert!(!json.contains("storage_path"));
        let mut reloaded = AppState::load_from(&path);
        reloaded.graph_sound = false;
        reloaded.save().unwrap();
        assert!(!AppState::load_from(&path).graph_sound);
    }

    #[test]
    fn corrupt_load_never_replaces_an_earlier_recovery_copy() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        let previous = path.with_extension("corrupt.json");
        fs::write(&previous, b"first").unwrap();
        fs::write(&path, b"second").unwrap();
        AppState::load_from(&path).save().unwrap();
        assert_eq!(fs::read(previous).unwrap(), b"first");
        assert!(
            fs::read_dir(dir.path())
                .unwrap()
                .any(|entry| fs::read(entry.unwrap().path()).unwrap() == b"second")
        );
    }

    #[test]
    fn unreadable_state_cannot_later_be_overwritten_with_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        fs::create_dir(&path).unwrap();
        let state = AppState::load_from(&path);
        fs::remove_dir(&path).unwrap();
        fs::write(&path, b"restored by another process").unwrap();
        assert!(state.save().is_err());
        assert_eq!(fs::read(path).unwrap(), b"restored by another process");
    }

    #[test]
    fn corrupt_state_is_preserved_and_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        fs::write(&path, "{ not json").unwrap();
        let state = AppState::load_from(&path);
        assert!(state.recent_workspaces.is_empty());
        assert!(!path.exists());
        assert!(dir.path().join("state.corrupt.json").exists());
    }

    #[test]
    fn older_state_with_missing_fields_uses_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        fs::write(&path, r#"{"sessions":{"c:/vault":{}}}"#).unwrap();
        let state = AppState::load_from(&path);
        assert!(state.last_workspace.is_none());
        assert_eq!(state.session("C:/vault").unwrap().sidebar_width, 240.0);
    }

    #[test]
    #[cfg(windows)] // uses Windows `C:/...` absolute paths, which aren't absolute on Linux
    fn recent_workspaces_dedupe_and_cap() {
        let mut state = AppState::default();
        for index in 0..(MAX_RECENTS + 4) {
            state.remember_workspace(format!("C:/vault{index}"));
        }
        assert_eq!(state.recent_workspaces.len(), MAX_RECENTS);
        assert_eq!(
            workspace_key(&state.recent_workspaces[0]),
            format!("c:/vault{}", MAX_RECENTS + 3)
        );
        state.remember_workspace(format!("C:/vault{}", MAX_RECENTS + 3));
        assert_eq!(state.recent_workspaces.len(), MAX_RECENTS);
        assert_eq!(
            workspace_key(&state.recent_workspaces[0]),
            format!("c:/vault{}", MAX_RECENTS + 3)
        );
    }

    #[test]
    #[cfg(windows)] // uses Windows `C:/...` absolute paths, which aren't absolute on Linux
    fn forget_removes_recents_and_session() {
        let mut state = AppState::default();
        state.remember_workspace("C:/one");
        state.remember_workspace("C:/two");
        state.session_mut("C:/two").reading = true;
        state.forget_workspace("C:/two");
        assert_eq!(state.recent_workspaces.len(), 1);
        assert!(state.session("C:/two").is_none());
        assert_eq!(
            workspace_key(state.last_workspace.as_ref().unwrap()),
            "c:/one"
        );
    }

    #[test]
    fn workspace_keys_are_case_insensitive_and_separator_agnostic() {
        assert_eq!(
            workspace_key(Path::new(r"C:\Vault\Notes")),
            "c:/vault/notes"
        );
        assert_eq!(
            workspace_key(Path::new("C:/vault/notes/")),
            "c:/vault/notes"
        );
    }

    #[test]
    fn reconcile_drops_missing_tabs() {
        let mut session = SessionState {
            tabs: vec![note("A.md"), note("Gone.md"), note("A.md")],
            active: Some(note("Gone.md")),
            ..SessionState::default()
        };
        session.positions.insert(
            note("Gone.md"),
            NotePosition {
                cursor: 1,
                scroll_y: 2.0,
                reading_scroll_y: 0.0,
                ..NotePosition::default()
            },
        );
        session.positions.insert(
            note("A.md"),
            NotePosition {
                cursor: 3,
                scroll_y: f32::NAN,
                reading_scroll_y: f32::INFINITY,
                ..NotePosition::default()
            },
        );
        reconcile_session(&mut session, &[note("A.md")]);
        assert_eq!(session.tabs, vec![note("A.md")]);
        assert_eq!(session.active, Some(note("A.md")));
        assert!(!session.positions.contains_key(&note("Gone.md")));
        assert_eq!(session.positions[&note("A.md")].scroll_y, 0.0);
        assert_eq!(session.positions[&note("A.md")].reading_scroll_y, 0.0);
        assert_eq!(session.positions[&note("A.md")].cursor, 3);
    }

    #[test]
    fn save_creates_parent_directories() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested/deeper/state.json");
        AppState::default().save_to(&path).unwrap();
        assert!(path.exists());
    }

    #[test]
    fn invalid_sidebar_width_is_clamped() {
        let mut session = SessionState {
            sidebar_width: f32::NAN,
            ..SessionState::default()
        };
        reconcile_session(&mut session, &[]);
        assert_eq!(session.sidebar_width, 240.0);
        session.sidebar_width = 9999.0;
        reconcile_session(&mut session, &[]);
        assert_eq!(session.sidebar_width, 480.0);
    }

    #[test]
    fn legacy_positions_default_reading_scroll_and_notes_keep_independent_offsets() {
        let legacy: SessionState =
            serde_json::from_str(r#"{"positions":{"A.md":{"cursor":7,"scroll_y":12.0}}}"#).unwrap();
        assert_eq!(
            legacy.positions[&note("A.md")],
            NotePosition {
                cursor: 7,
                scroll_y: 12.0,
                reading_scroll_y: 0.0,
                ..NotePosition::default()
            }
        );

        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("state.json");
        let mut state = AppState::default();
        state.remember_workspace(directory.path());
        let session = state.session_mut(directory.path());
        session.tabs = vec![note("A.md"), note("B.md")];
        session.positions.insert(
            note("A.md"),
            NotePosition {
                cursor: 1,
                scroll_y: 10.0,
                reading_scroll_y: 120.0,
                ..NotePosition::default()
            },
        );
        session.positions.insert(
            note("B.md"),
            NotePosition {
                cursor: 2,
                scroll_y: 20.0,
                reading_scroll_y: 640.0,
                ..NotePosition::default()
            },
        );
        state.save_to(&path).unwrap();

        let loaded = AppState::load_from(&path);
        let session = loaded.session(directory.path()).unwrap();
        assert_eq!(session.positions[&note("A.md")].reading_scroll_y, 120.0);
        assert_eq!(session.positions[&note("B.md")].reading_scroll_y, 640.0);
        assert_eq!(session.positions[&note("A.md")].scroll_y, 10.0);
        assert_eq!(session.positions[&note("B.md")].scroll_y, 20.0);
    }

    #[test]
    fn reconcile_clamps_negative_reading_scroll() {
        let mut session = SessionState {
            tabs: vec![note("A.md")],
            active: Some(note("A.md")),
            ..SessionState::default()
        };
        session.positions.insert(
            note("A.md"),
            NotePosition {
                cursor: 0,
                scroll_y: 0.0,
                reading_scroll_y: -24.0,
                ..NotePosition::default()
            },
        );
        reconcile_session(&mut session, &[note("A.md")]);
        assert_eq!(session.positions[&note("A.md")].reading_scroll_y, 0.0);
    }

    #[test]
    fn live_preview_preference_round_trips_and_legacy_sessions_use_source() {
        let legacy: SessionState = serde_json::from_str(r#"{"reading":false}"#).unwrap();
        assert!(!legacy.live_preview);
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("state.json");
        let mut state = AppState::default();
        state.session_mut(directory.path()).live_preview = true;
        state.save_to(&path).unwrap();
        assert!(
            AppState::load_from(&path)
                .session(directory.path())
                .unwrap()
                .live_preview
        );
    }
}
