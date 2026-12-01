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

pub const APP_DIR: &str = "Nodus";
pub const STATE_FILE: &str = "state.json";
pub const MAX_RECENTS: usize = 10;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EditorMode {
    #[default]
    LivePreview,
    Source,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct NoteViewState {
    pub mode: EditorMode,
    pub reading: bool,
    pub cursor: usize,
    pub scroll_y: f32,
}

impl Default for NoteViewState {
    fn default() -> Self {
        Self {
            mode: EditorMode::LivePreview,
            reading: false,
            cursor: 0,
            scroll_y: 0.0,
        }
    }
}

/// Persisted state for one workspace. A missing field in an older state file
/// falls back to its default instead of failing to load.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct SessionState {
    pub tabs: Vec<NoteId>,
    pub active: Option<NoteId>,
    /// Legacy workspace-wide reading flag. Kept to migrate older state files.
    pub reading: bool,
    /// View and editing position remembered for notes, including closed tabs.
    pub note_views: BTreeMap<NoteId, NoteViewState>,
    pub sidebar_width: f32,
    pub backlinks_open: bool,
    pub graph_open: bool,
}

impl Default for SessionState {
    fn default() -> Self {
        Self {
            tabs: Vec::new(),
            active: None,
            reading: false,
            note_views: BTreeMap::new(),
            sidebar_width: 268.0,
            backlinks_open: true,
            graph_open: false,
        }
    }
}

fn default_graph_motion() -> bool {
    true
}

/// Everything Nodus remembers between launches.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct AppState {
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

impl Default for AppState {
    fn default() -> Self {
        Self {
            last_workspace: None,
            recent_workspaces: Vec::new(),
            graph_sound: false,
            graph_motion: true,
            sessions: BTreeMap::new(),
        }
    }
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

    /// Load state, treating a missing or corrupt file as empty. A corrupt file
    /// is preserved as `state.corrupt.json` instead of being deleted.
    pub fn load_from(path: &Path) -> Self {
        let Ok(contents) = fs::read_to_string(path) else {
            return Self::default();
        };
        match serde_json::from_str(&contents) {
            Ok(state) => state,
            Err(_) => {
                let corrupt = path.with_extension("corrupt.json");
                let _ = fs::remove_file(&corrupt);
                let _ = fs::rename(path, corrupt);
                Self::default()
            }
        }
    }

    pub fn save(&self) -> Result<()> {
        let path =
            Self::default_path().context("this system has no config directory for Nodus state")?;
        self.save_to(&path)
    }

    pub fn save_to(&self, path: &Path) -> Result<()> {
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
    session.tabs.retain(|note| existing.contains(note));
    session.tabs.dedup();
    session.note_views.retain(|note, _| existing.contains(note));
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
        session.sidebar_width = 268.0;
    }
    session.sidebar_width = session.sidebar_width.clamp(180.0, 480.0);
    for view in session.note_views.values_mut() {
        if !view.scroll_y.is_finite() || view.scroll_y < 0.0 {
            view.scroll_y = 0.0;
        }
    }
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
        session.note_views.insert(
            note("Notes/B.md"),
            NoteViewState {
                mode: EditorMode::Source,
                reading: false,
                cursor: 42,
                scroll_y: 320.0,
            },
        );
        state.save_to(&path).unwrap();

        let loaded = AppState::load_from(&path);
        assert_eq!(loaded.last_workspace, state.last_workspace);
        let session = loaded.session(dir.path()).unwrap();
        assert_eq!(session.tabs.len(), 2);
        assert!(session.reading);
        assert_eq!(session.active, Some(note("Notes/B.md")));
        let view = &session.note_views[&note("Notes/B.md")];
        assert_eq!(view.mode, EditorMode::Source);
        assert_eq!(view.cursor, 42);
        assert_eq!(view.scroll_y, 320.0);
    }

    #[test]
    fn missing_state_is_empty() {
        let dir = tempfile::tempdir().unwrap();
        let state = AppState::load_from(&dir.path().join("nothing.json"));
        assert!(state.last_workspace.is_none());
        assert!(state.recent_workspaces.is_empty());
        assert!(!state.graph_sound);
        assert!(state.graph_motion);
        assert!(state.sessions.is_empty());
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
        assert_eq!(state.session("C:/vault").unwrap().sidebar_width, 268.0);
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
        session
            .note_views
            .insert(note("Gone.md"), NoteViewState::default());
        session
            .note_views
            .insert(note("A.md"), NoteViewState::default());
        reconcile_session(&mut session, &[note("A.md")]);
        assert_eq!(session.tabs, vec![note("A.md")]);
        assert_eq!(session.active, Some(note("A.md")));
        assert!(!session.note_views.contains_key(&note("Gone.md")));
        assert!(session.note_views.contains_key(&note("A.md")));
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
        assert_eq!(session.sidebar_width, 268.0);
        session.sidebar_width = 9999.0;
        reconcile_session(&mut session, &[]);
        assert_eq!(session.sidebar_width, 480.0);
    }
}
