//! UI-independent pane membership and persisted layout.
use crate::notes::NoteId;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TabKey {
    Note(NoteId),
    Image(PathBuf),
}

impl TabKey {
    pub fn remap(&self, source: &Path, destination: &Path) -> Self {
        match self {
            Self::Note(note) => note
                .as_path()
                .strip_prefix(source)
                .ok()
                .and_then(|tail| NoteId::parse(destination.join(tail)))
                .map(Self::Note)
                .unwrap_or_else(|| self.clone()),
            Self::Image(path) => path
                .strip_prefix(source)
                .ok()
                .map(|tail| {
                    Self::Image(if tail.as_os_str().is_empty() {
                        destination.to_path_buf()
                    } else {
                        destination.join(tail)
                    })
                })
                .unwrap_or_else(|| self.clone()),
        }
    }
    pub fn title(&self) -> String {
        match self {
            TabKey::Note(note) => note.title(),
            TabKey::Image(path) => path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.display().to_string()),
        }
    }

    pub fn note(&self) -> Option<&NoteId> {
        match self {
            TabKey::Note(note) => Some(note),
            TabKey::Image(_) => None,
        }
    }
}

/// Which split pane owns focus or receives an open tab.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SplitPane {
    #[default]
    Primary,
    Secondary,
}

impl SplitPane {
    pub fn other(self) -> Self {
        match self {
            Self::Primary => Self::Secondary,
            Self::Secondary => Self::Primary,
        }
    }
}

/// Tab membership and active selection for the primary pane and, while split,
/// the secondary pane. `open_tabs` owns the shared editor buffers; these lists
/// only hold keys, so moving a tab between panes keeps its selection and
/// unsaved edits.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PaneTabs {
    pub primary: Vec<TabKey>,
    pub secondary: Vec<TabKey>,
    pub primary_active: Option<TabKey>,
    pub secondary_active: Option<TabKey>,
    focused: SplitPane,
}

impl PaneTabs {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_split(&self) -> bool {
        !self.secondary.is_empty()
    }

    pub fn focused(&self) -> SplitPane {
        self.focused
    }

    pub fn tabs(&self, pane: SplitPane) -> &[TabKey] {
        match pane {
            SplitPane::Primary => &self.primary,
            SplitPane::Secondary => &self.secondary,
        }
    }

    pub fn active(&self, pane: SplitPane) -> Option<&TabKey> {
        match pane {
            SplitPane::Primary => self.primary_active.as_ref(),
            SplitPane::Secondary => self.secondary_active.as_ref(),
        }
    }

    pub fn active_tab(&self) -> Option<&TabKey> {
        self.active(self.focused)
    }

    pub fn contains(&self, key: &TabKey) -> Option<SplitPane> {
        if self.primary.contains(key) {
            Some(SplitPane::Primary)
        } else if self.is_split() && self.secondary.contains(key) {
            Some(SplitPane::Secondary)
        } else {
            None
        }
    }

    fn set_active(&mut self, pane: SplitPane, key: Option<TabKey>) {
        match pane {
            SplitPane::Primary => self.primary_active = key,
            SplitPane::Secondary => self.secondary_active = key,
        }
    }

    fn fix_active(&mut self, pane: SplitPane) {
        let active_is_listed = self
            .active(pane)
            .is_some_and(|active| self.tabs(pane).contains(active));
        if !active_is_listed {
            let next = self.tabs(pane).first().cloned();
            self.set_active(pane, next);
        }
    }

    /// Collapse an empty split pane and keep focus/active selections valid.
    fn normalize(&mut self) {
        let mut seen = std::collections::HashSet::new();
        self.primary.retain(|key| seen.insert(key.clone()));
        seen.clear();
        self.secondary.retain(|key| seen.insert(key.clone()));
        if self.primary.is_empty() && !self.secondary.is_empty() {
            self.primary = std::mem::take(&mut self.secondary);
            self.primary_active = self.secondary_active.take();
            self.focused = SplitPane::Primary;
        }
        if self.secondary.is_empty() {
            self.secondary_active = None;
            self.focused = SplitPane::Primary;
        }
        if !self.is_split() && self.focused == SplitPane::Secondary {
            self.focused = SplitPane::Primary;
        }
        self.fix_active(SplitPane::Primary);
        if self.is_split() {
            self.fix_active(SplitPane::Secondary);
        }
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Add a newly opened tab to the focused pane and activate it. If the
    /// focused pane already lists the key, just activate it there.
    pub fn open(&mut self, key: TabKey) {
        let pane = if self.is_split() {
            self.focused
        } else {
            SplitPane::Primary
        };
        if self.tabs(pane).contains(&key) {
            self.focus_key(&key);
            return;
        }
        match pane {
            SplitPane::Primary => self.primary.push(key.clone()),
            SplitPane::Secondary => self.secondary.push(key.clone()),
        }
        self.set_active(pane, Some(key));
        self.focused = pane;
    }

    /// Focus the pane listing `key` and make it that pane's active tab. The
    /// focused pane wins when both panes list the same key.
    pub fn focus_key(&mut self, key: &TabKey) -> bool {
        let pane = if self.tabs(self.focused).contains(key) {
            self.focused
        } else {
            let Some(pane) = self.contains(key) else {
                return false;
            };
            pane
        };
        self.focused = pane;
        self.set_active(pane, Some(key.clone()));
        true
    }

    /// Activate an already-loaded tab, opening it in the focused pane if it is
    /// not listed there yet (for example after recovery removal).
    pub fn focus_or_open(&mut self, key: TabKey) {
        self.open(key);
    }

    /// Select a tab inside a specific pane and focus that pane.
    pub fn select_in_pane(&mut self, pane: SplitPane, key: &TabKey) -> bool {
        if pane == SplitPane::Secondary && !self.is_split() {
            return false;
        }
        if !self.tabs(pane).contains(key) {
            return false;
        }
        self.focused = pane;
        self.set_active(pane, Some(key.clone()));
        true
    }

    /// Focus a pane without changing its active tab.
    pub fn focus_pane(&mut self, pane: SplitPane) -> bool {
        if pane == SplitPane::Secondary && !self.is_split() {
            return false;
        }
        self.focused = pane;
        true
    }

    /// Start a split with `active` in the primary pane and `secondary` in the
    /// new secondary pane. Both keys must already be listed in the primary pane.
    pub fn begin_split(&mut self, active: TabKey, secondary: TabKey) -> bool {
        if active == secondary {
            return false;
        }
        if !self.primary.contains(&active) || !self.primary.contains(&secondary) {
            return false;
        }
        self.primary.retain(|key| key != &secondary);
        self.secondary.clear();
        self.secondary.push(secondary.clone());
        self.primary_active = Some(active);
        self.secondary_active = Some(secondary);
        self.focused = SplitPane::Primary;
        true
    }

    /// Merge both panes back into a single primary pane, keeping the focused
    /// pane's active tab active.
    pub fn unsplit(&mut self) {
        let prior_active = self.active_tab().cloned();
        let mut merged = std::mem::take(&mut self.primary);
        for key in self.secondary.drain(..) {
            if !merged.contains(&key) {
                merged.push(key);
            }
        }
        self.secondary_active = None;
        self.focused = SplitPane::Primary;
        self.primary = merged;
        if prior_active
            .as_ref()
            .is_some_and(|key| self.primary.contains(key))
        {
            self.primary_active = prior_active;
        } else {
            self.fix_active(SplitPane::Primary);
        }
    }

    /// Remove a closed tab from one pane only. Returns true when the tab was
    /// listed in that pane.
    pub fn close_in(&mut self, pane: SplitPane, key: &TabKey) -> bool {
        if pane == SplitPane::Secondary && !self.is_split() {
            return false;
        }
        let was_active = self.active(pane) == Some(key);
        let replacement = match pane {
            SplitPane::Primary => {
                let Some(index) = self.primary.iter().position(|listed| listed == key) else {
                    return false;
                };
                self.primary.remove(index);
                self.primary
                    .get(index)
                    .or_else(|| self.primary.last())
                    .cloned()
            }
            SplitPane::Secondary => {
                let Some(index) = self.secondary.iter().position(|listed| listed == key) else {
                    return false;
                };
                self.secondary.remove(index);
                self.secondary
                    .get(index)
                    .or_else(|| self.secondary.last())
                    .cloned()
            }
        };
        if was_active {
            self.set_active(pane, replacement);
        }
        self.normalize();
        true
    }

    /// Remove a closed tab from the focused pane, falling back to whichever
    /// pane lists it. Returns true when the tab was listed in a pane.
    pub fn close(&mut self, key: &TabKey) -> bool {
        let pane = if self.tabs(self.focused).contains(key) {
            self.focused
        } else {
            let Some(pane) = self.contains(key) else {
                return false;
            };
            pane
        };
        self.close_in(pane, key)
    }

    /// Cycle the focused pane's active tab. Switching stays inside that pane.
    pub fn cycle_focused(&mut self, forward: bool) -> Option<TabKey> {
        let pane = self.focused;
        let list = self.tabs(pane);
        if list.len() <= 1 {
            return None;
        }
        let active = self.active(pane)?;
        let index = list.iter().position(|key| key == active)?;
        let next = if forward {
            (index + 1) % list.len()
        } else if index == 0 {
            list.len() - 1
        } else {
            index - 1
        };
        let key = list[next].clone();
        self.set_active(pane, Some(key.clone()));
        Some(key)
    }

    /// Move the focused pane's active tab to the other pane. The destination
    /// pane takes focus and activates the moved tab. Returns the moved key.
    pub fn move_active_between_panes(&mut self) -> Option<TabKey> {
        let source = self.focused;
        self.move_active_from(source)
    }

    /// Move a pane's active tab to the other pane. The destination pane takes
    /// focus and activates the moved tab. Returns the moved key.
    pub fn move_active_from(&mut self, source: SplitPane) -> Option<TabKey> {
        if !self.is_split() {
            return None;
        }
        let destination = source.other();
        let key = self.active(source)?.clone();
        let source_list = match source {
            SplitPane::Primary => &mut self.primary,
            SplitPane::Secondary => &mut self.secondary,
        };
        let index = source_list.iter().position(|listed| listed == &key)?;
        source_list.remove(index);
        let replacement = source_list
            .get(index)
            .or_else(|| source_list.last())
            .cloned();
        self.set_active(source, replacement);
        let destination_list = match destination {
            SplitPane::Primary => &mut self.primary,
            SplitPane::Secondary => &mut self.secondary,
        };
        if !destination_list.contains(&key) {
            destination_list.push(key.clone());
        }
        self.set_active(destination, Some(key.clone()));
        self.focused = destination;
        self.normalize();
        Some(key)
    }

    /// Drop keys that are no longer loaded (removed notes, retired tabs).
    pub fn retain_keys(&mut self, keys: &[TabKey]) {
        self.primary.retain(|key| keys.contains(key));
        self.secondary.retain(|key| keys.contains(key));
        self.normalize();
    }

    /// Reconcile a saved layout against buffers that actually loaded.
    pub fn restore_loaded(&mut self, keys: &[TabKey]) {
        self.retain_keys(keys);
        for key in keys {
            if self.contains(key).is_none() {
                self.primary.push(key.clone());
            }
        }
        self.normalize();
    }

    /// Remap every listed tab and active selection, for renames and folder moves.
    pub fn remap_with(&mut self, mut map: impl FnMut(&TabKey) -> TabKey) {
        fn remap_list(list: &mut Vec<TabKey>, map: &mut impl FnMut(&TabKey) -> TabKey) {
            let capacity = list.len();
            let mapped: Vec<TabKey> = list.drain(..).map(|key| map(&key)).fold(
                Vec::with_capacity(capacity),
                |mut unique, key| {
                    if !unique.contains(&key) {
                        unique.push(key);
                    }
                    unique
                },
            );
            *list = mapped;
        }
        remap_list(&mut self.primary, &mut map);
        remap_list(&mut self.secondary, &mut map);
        self.primary_active = self.primary_active.as_ref().map(&mut map);
        self.secondary_active = self.secondary_active.as_ref().map(&mut map);
        self.normalize();
    }

    pub fn remap(&mut self, source: &Path, destination: &Path) {
        self.remap_with(|key| key.remap(source, destination));
    }
}

impl<'de> Deserialize<'de> for TabKey {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(rename_all = "snake_case")]
        enum SavedKey {
            Note(NoteId),
            Image(NoteId),
        }
        match SavedKey::deserialize(deserializer)? {
            SavedKey::Note(note) if note.is_markdown() => Ok(Self::Note(note)),
            SavedKey::Image(path) if crate::workspace::is_image_path(path.as_path()) => {
                Ok(Self::Image(path.as_path().to_owned()))
            }
            _ => Err(serde::de::Error::custom(
                "Tab must reference a workspace note or image",
            )),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct PaneLayout {
    pub tabs: PaneTabs,
    pub vertical: bool,
    pub ratio: f32,
}
impl Default for PaneLayout {
    fn default() -> Self {
        Self {
            tabs: PaneTabs::default(),
            vertical: true,
            ratio: 0.5,
        }
    }
}
impl PaneLayout {
    pub fn normalize_ratio(&mut self) {
        self.ratio = if self.ratio.is_finite() {
            self.ratio.clamp(0.0, 1.0)
        } else {
            0.5
        };
    }
}
