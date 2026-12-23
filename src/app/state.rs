//! UI-only runtime state: open tabs, navigation history, explorer flattening, modals, and toasts.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime};

use gpui::{Context, Entity, Subscription};

use crate::app::{NodusRoot, editor::NoteEditor};
use crate::developer_workspace::DeveloperWorkspace;
use crate::history::HistoryStore;
use crate::history::SnapshotInfo;
use crate::index::SharedNoteIndex;
use crate::notes::NoteId;
use crate::persistence::EditorMode;
use crate::workspace::{FileKind, FileNode, Workspace};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WorkspaceIntent {
    Open,
    Create,
}

#[derive(Clone, Debug)]
pub enum WorkspaceSetup {
    Welcome,
    Scanning {
        path: PathBuf,
        intent: WorkspaceIntent,
        request: u64,
    },
    Preview {
        path: PathBuf,
        intent: WorkspaceIntent,
        name: String,
        note_count: usize,
    },
    Error {
        message: String,
    },
}

/// An active workspace loaded into memory alongside its derived link/search index.
pub struct WorkspaceRuntime {
    pub lease: std::sync::Arc<crate::workspace::WorkspaceLease>,
    pub workspace: Workspace,
    pub index: SharedNoteIndex,
    pub developer: DeveloperWorkspace,
    pub history: HistoryStore,
    pub unreadable: Vec<(NoteId, String)>,
}

impl WorkspaceRuntime {
    /// Replace a note after a save, parsing its Markdown once for the
    /// aggregate index and code-reference index.
    pub fn update_note(&mut self, note: NoteId, text: &str) {
        let text: std::sync::Arc<str> = std::sync::Arc::from(text);
        let signals = crate::markdown::extract_note_signals(&text);
        self.developer.update_links(&note, &signals.links);
        self.index.update_prepared(note, text, signals);
    }

    /// Add a newly created note, parsing its Markdown once for both indexes.
    pub fn add_note(&mut self, note: NoteId, text: &str) {
        let text: std::sync::Arc<str> = std::sync::Arc::from(text);
        let signals = crate::markdown::extract_note_signals(&text);
        self.developer.update_links(&note, &signals.links);
        self.index.add_prepared(note, text, signals);
    }
}

pub use crate::persistence::{PaneTabs, SplitPane, TabKey};

#[derive(Clone, Debug)]
pub struct ConflictState {
    pub disk_text: String,
}

pub struct NoteTab {
    pub note: NoteId,
    pub editor: Option<Entity<NoteEditor>>,
    pub editor_subscription: Option<Subscription>,
    pub disk_mtime: Option<SystemTime>,
    pub disk_revision: [u8; 32],
    pub disk_missing: bool,
    pub editor_mode: EditorMode,
    pub reading: bool,
    pub reading_scroll: super::reading_scroll::ReadingScroll,
    pub reading_scroll_y: f32,
    pub cursor: usize,
    pub scroll_y: f32,
    pub conflict: Option<ConflictState>,
    pub pending_scroll_line: Option<usize>,
    pub last_edit_at: Option<Instant>,
}

pub struct ImageTab {
    pub relative: PathBuf,
    pub absolute: PathBuf,
    pub name: String,
}

pub enum TabItem {
    Note(NoteTab),
    Image(ImageTab),
}

impl TabItem {
    pub fn key(&self) -> TabKey {
        match self {
            TabItem::Note(tab) => TabKey::Note(tab.note.clone()),
            TabItem::Image(img) => TabKey::Image(img.relative.clone()),
        }
    }

    pub fn title(&self) -> String {
        self.key().title()
    }

    pub fn is_dirty(&self, cx: &mut Context<NodusRoot>) -> bool {
        match self {
            TabItem::Note(tab) => {
                let Some(editor) = tab.editor.as_ref() else {
                    return false;
                };
                editor.read(cx).is_dirty()
            }
            TabItem::Image(_) => false,
        }
    }

    pub fn has_conflict(&self) -> bool {
        match self {
            TabItem::Note(tab) => tab.conflict.is_some(),
            TabItem::Image(_) => false,
        }
    }

    pub fn note(&self) -> Option<&NoteTab> {
        match self {
            TabItem::Note(tab) => Some(tab),
            TabItem::Image(_) => None,
        }
    }

    pub fn note_mut(&mut self) -> Option<&mut NoteTab> {
        match self {
            TabItem::Note(tab) => Some(tab),
            TabItem::Image(_) => None,
        }
    }
}

/// Lower and upper ratio bounds that keep both panes at least `min_pane`
/// pixels along the split axis. When the area cannot fit two minimum panes the
/// ratio is pinned to the center.
pub fn split_ratio_bounds(total: f32, gap: f32, min_pane: f32) -> (f32, f32) {
    let usable = total - gap;
    if !usable.is_finite() || usable <= 0.0 || usable < min_pane * 2.0 {
        return (0.5, 0.5);
    }
    let minimum = (min_pane / usable).clamp(0.0, 0.5);
    (minimum, 1.0 - minimum)
}

pub fn clamp_split_ratio(ratio: f32, total: f32, gap: f32, min_pane: f32) -> f32 {
    let ratio = if ratio.is_finite() { ratio } else { 0.5 };
    let (minimum, maximum) = split_ratio_bounds(total, gap, min_pane);
    ratio.clamp(minimum, maximum)
}

/// Ratio for a pointer position along the split axis. `coordinate` and
/// `origin` share the same coordinate space; `total` includes the divider gap.
pub fn split_ratio_for_pointer(
    coordinate: f32,
    origin: f32,
    total: f32,
    gap: f32,
    min_pane: f32,
) -> f32 {
    let usable = total - gap;
    if !usable.is_finite() || usable <= 0.0 {
        return 0.5;
    }
    let ratio = (coordinate - origin - gap * 0.5) / usable;
    clamp_split_ratio(ratio, total, gap, min_pane)
}

pub use crate::navigation::NavigationHistory;

/// Flattened row for virtualized File Explorer rendering.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeRow {
    pub path: PathBuf,
    pub name: String,
    pub kind: FileKind,
    pub depth: usize,
    pub expanded: bool,
    pub note_count: usize,
}

#[derive(Debug, PartialEq, Eq)]
pub enum TreeRowInteraction {
    Activate,
    Move { source: PathBuf, target: PathBuf },
    None,
}

pub fn finish_tree_interaction(
    source: &mut Option<PathBuf>,
    target: &mut Option<PathBuf>,
    released: &Path,
    kind: FileKind,
) -> TreeRowInteraction {
    let source = source.take();
    let target = target.take();
    match source {
        Some(source) if source == released => TreeRowInteraction::Activate,
        Some(source) if kind.is_folder() && target.as_deref() == Some(released) => {
            TreeRowInteraction::Move {
                source,
                target: released.to_path_buf(),
            }
        }
        _ => TreeRowInteraction::None,
    }
}

pub fn flatten_tree(root: &FileNode, expanded: &HashSet<PathBuf>) -> Vec<TreeRow> {
    let mut rows = Vec::new();
    for child in &root.children {
        push_tree_node(child, 0, expanded, &mut rows);
    }
    rows
}

/// Filter the complete tree, revealing matching branches without changing the
/// user's saved folder expansion. Matching folders include all descendants.
pub fn filter_tree(root: &FileNode, expanded: &HashSet<PathBuf>, filter: &str) -> Vec<TreeRow> {
    let filter = filter.trim().to_lowercase();
    if filter.is_empty() {
        return flatten_tree(root, expanded);
    }
    let mut rows = Vec::new();
    for child in &root.children {
        push_filtered_node(child, 0, &filter, false, &mut rows);
    }
    rows
}

fn push_filtered_node(
    node: &FileNode,
    depth: usize,
    filter: &str,
    ancestor_matches: bool,
    rows: &mut Vec<TreeRow>,
) {
    let matches = ancestor_matches || node.name.to_lowercase().contains(filter);
    let position = rows.len();
    rows.push(TreeRow {
        path: node.path.clone(),
        name: node.name.clone(),
        kind: node.kind,
        depth,
        expanded: node.is_folder(),
        note_count: if node.is_folder() {
            node.note_count()
        } else {
            0
        },
    });
    for child in &node.children {
        push_filtered_node(child, depth + 1, filter, matches, rows);
    }
    if !matches && rows.len() == position + 1 {
        rows.pop();
    }
}

fn push_tree_node(
    node: &FileNode,
    depth: usize,
    expanded: &HashSet<PathBuf>,
    rows: &mut Vec<TreeRow>,
) {
    let is_expanded = node.is_folder() && expanded.contains(&node.path);
    rows.push(TreeRow {
        path: node.path.clone(),
        name: node.name.clone(),
        kind: node.kind,
        depth,
        expanded: is_expanded,
        note_count: if node.is_folder() {
            node.note_count()
        } else {
            0
        },
    });
    if is_expanded {
        for child in &node.children {
            push_tree_node(child, depth + 1, expanded, rows);
        }
    }
}

/// Collect parent folders of a relative path so revealing an entry can expand them.
pub fn ancestor_folders(relative: &Path) -> Vec<PathBuf> {
    let mut folders = Vec::new();
    let mut current = relative.parent();
    while let Some(parent) = current {
        if parent.as_os_str().is_empty() {
            break;
        }
        folders.push(parent.to_path_buf());
        current = parent.parent();
    }
    folders.reverse();
    folders
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidebarMode {
    Files,
    Search,
    Tags,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Success,
    Error,
}

#[derive(Clone, Debug)]
pub struct Toast {
    pub id: u64,
    pub message: String,
    pub kind: ToastKind,
    pub created_at: Instant,
    /// Set when the toast starts leaving. The view animates it out and then
    /// drops it, so a dismissed toast never disappears in one frame.
    pub closing: bool,
    /// Animated distance above the stack anchor, in pixels.
    pub offset: f32,
    /// Enter and exit lift, in pixels. Negative is lower on screen, so a new
    /// toast rises into place and a leaving one falls away.
    pub lift: f32,
    /// Animated opacity, 0..=1.
    pub opacity: f32,
    /// Last measured height, used to stack toasts above one another.
    pub height: f32,
}

impl Toast {
    pub fn visible(id: u64, message: String, kind: ToastKind) -> Self {
        Self {
            id,
            message,
            kind,
            created_at: Instant::now(),
            closing: false,
            offset: 0.0,
            lift: -8.0,
            opacity: 0.0,
            height: 34.0,
        }
    }
}

#[derive(Clone, Debug)]
pub enum ModalKind {
    Backups,
    BackupPreview {
        source: PathBuf,
        name: String,
        files: usize,
        bytes: u64,
        comparison: Option<(usize, usize)>,
    },
    ResumeLoading {
        request: u64,
    },
    ResumeChanged,
    Resume {
        brief: crate::resume::ResumeBrief,
    },
    Settings,
    ThemePicker {
        results: Vec<&'static crate::themes::ThemeEntry>,
        selected: usize,
        scroll: gpui::ScrollHandle,
    },
    Bookmarks,
    Properties {
        note: NoteId,
    },
    RenamePreview {
        plan: crate::note_rename::RenamePlan,
    },
    Recovery {
        drafts: Vec<crate::recovery::DraftInfo>,
        trash: Vec<crate::recovery::TrashInfo>,
    },
    RecoveryPreview {
        draft: crate::recovery::DraftInfo,
        local_text: String,
        disk_text: String,
        base_text: String,
    },
    DailyNotes,
    LinkDiscovery {
        note: NoteId,
    },
    MentionDestination {
        note: NoteId,
        mention: crate::backlinks::UnlinkedMention,
    },
    CreateWorkspaceName {
        parent: PathBuf,
    },
    InsertLink {
        selection: super::writing::Selection,
    },
    ExtractNote {
        selection: super::writing::Selection,
    },
    NewNote {
        parent: PathBuf,
    },
    NewFolder {
        parent: PathBuf,
    },
    RenameEntry {
        relative: PathBuf,
        current_name: String,
    },
    DeleteConfirm {
        relative: PathBuf,
        is_folder: bool,
    },
    WorkspaceSwitcher,
    QuickSwitcher,
    SearchPanel,
    Outline {
        note: NoteId,
        revision: u64,
        headings: Option<std::sync::Arc<Vec<crate::markdown::outline::Heading>>>,
    },
    FindReplace {
        replace: bool,
    },
    WikiLinkPicker {
        target: String,
        candidates: Vec<NoteId>,
        heading: Option<String>,
    },
    CommandPalette,
    ShortcutsHelp,
    QuickCapture,
    VaultHealth,
    ProjectBoard,
    History {
        note: NoteId,
        snapshots: Vec<SnapshotInfo>,
    },
    HistoryPreview {
        note: NoteId,
        snapshot: SnapshotInfo,
        contents: String,
        expected_current: String,
    },
    ExternalConflict {
        note: NoteId,
        disk_text: String,
        local_text: String,
    },
    TemplatePicker,
    InsertTemplate {
        selection: super::writing::Selection,
    },
    DeveloperWorkspace,
    CodeCapture,
    ConfirmDropImport {
        to_import: usize,
        skip_existing: usize,
        skip_non_md: usize,
    },
    ConfirmDragMove,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_moves_remap_nested_tabs_and_leave_sibling_names_unchanged() {
        let note = TabKey::Note(NoteId::parse("Projects/Sub/Plan.md").unwrap());
        assert_eq!(
            note.remap(Path::new("Projects"), Path::new("Archive")),
            TabKey::Note(NoteId::parse("Archive/Sub/Plan.md").unwrap())
        );
        let image = TabKey::Image(PathBuf::from("Projects/image.png"));
        assert_eq!(
            image.remap(Path::new("Projects"), Path::new("Archive")),
            TabKey::Image(PathBuf::from("Archive/image.png"))
        );
        let sibling = TabKey::Note(NoteId::parse("Projects-old/Plan.md").unwrap());
        assert_eq!(
            sibling.remap(Path::new("Projects"), Path::new("Archive")),
            sibling
        );
    }

    #[test]
    fn folder_click_activates_before_clearing_pointer_state() {
        let mut source = Some(PathBuf::from("Projects"));
        let mut target = None;
        assert_eq!(
            finish_tree_interaction(
                &mut source,
                &mut target,
                Path::new("Projects"),
                FileKind::Folder
            ),
            TreeRowInteraction::Activate
        );
        assert_eq!(source, None);
        assert_eq!(target, None);
    }

    #[test]
    fn note_click_activates_and_move_preserves_the_original_source() {
        let mut source = Some(PathBuf::from("Plan.md"));
        let mut target = Some(PathBuf::from("Archive"));
        assert_eq!(
            finish_tree_interaction(
                &mut source,
                &mut target,
                Path::new("Plan.md"),
                FileKind::Note
            ),
            TreeRowInteraction::Activate
        );
        source = Some(PathBuf::from("Plan.md"));
        target = Some(PathBuf::from("Archive"));
        assert_eq!(
            finish_tree_interaction(
                &mut source,
                &mut target,
                Path::new("Archive"),
                FileKind::Folder
            ),
            TreeRowInteraction::Move {
                source: PathBuf::from("Plan.md"),
                target: PathBuf::from("Archive")
            }
        );
        assert_eq!(source, None);
        assert_eq!(target, None);
    }

    #[test]
    fn release_without_press_or_over_a_file_does_not_activate_or_move() {
        let mut source = None;
        let mut target = Some(PathBuf::from("Projects"));
        assert_eq!(
            finish_tree_interaction(
                &mut source,
                &mut target,
                Path::new("Projects"),
                FileKind::Folder
            ),
            TreeRowInteraction::None
        );
        source = Some(PathBuf::from("Plan.md"));
        target = Some(PathBuf::from("Other.md"));
        assert_eq!(
            finish_tree_interaction(
                &mut source,
                &mut target,
                Path::new("Other.md"),
                FileKind::Note
            ),
            TreeRowInteraction::None
        );
        assert_eq!(source, None);
        assert_eq!(target, None);
    }

    fn note(path: &str) -> NoteId {
        NoteId::parse(path).unwrap()
    }

    #[test]
    fn navigation_history_back_forward_and_branch_truncate() {
        let mut history = NavigationHistory::new();
        assert!(!history.can_back());
        assert!(!history.can_forward());

        history.visit(note("A.md"));
        history.visit(note("B.md"));
        history.visit(note("C.md"));
        assert!(history.can_back());
        assert!(!history.can_forward());

        assert_eq!(history.back(), Some(note("B.md")));
        assert_eq!(history.back(), Some(note("A.md")));
        assert_eq!(history.back(), None);
        assert!(history.can_forward());

        assert_eq!(history.forward(), Some(note("B.md")));
        history.visit(note("D.md"));
        assert!(!history.can_forward());
        assert_eq!(history.back(), Some(note("B.md")));
    }

    #[test]
    fn navigation_history_removes_and_renames_entries() {
        let mut history = NavigationHistory::new();
        history.visit(note("A.md"));
        history.visit(note("B.md"));
        history.visit(note("C.md"));
        history.rename_note(&note("B.md"), &note("B2.md"));
        assert_eq!(history.back(), Some(note("B2.md")));
        history.remove_note(&note("B2.md"));
        assert_eq!(history.back(), Some(note("A.md")));
    }

    #[test]
    fn flatten_tree_respects_expanded_folders() {
        let root = FileNode {
            path: PathBuf::new(),
            name: "Root".into(),
            kind: FileKind::Folder,
            children: vec![
                FileNode {
                    path: PathBuf::from("Docs"),
                    name: "Docs".into(),
                    kind: FileKind::Folder,
                    children: vec![FileNode {
                        path: PathBuf::from("Docs/A.md"),
                        name: "A.md".into(),
                        kind: FileKind::Note,
                        children: vec![],
                    }],
                },
                FileNode {
                    path: PathBuf::from("Index.md"),
                    name: "Index.md".into(),
                    kind: FileKind::Note,
                    children: vec![],
                },
            ],
        };

        let collapsed = flatten_tree(&root, &HashSet::new());
        assert_eq!(collapsed.len(), 2);
        assert_eq!(collapsed[0].name, "Docs");
        assert!(!collapsed[0].expanded);
        assert_eq!(collapsed[0].note_count, 1);

        let mut expanded = HashSet::new();
        expanded.insert(PathBuf::from("Docs"));
        let rows = flatten_tree(&root, &expanded);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[1].name, "A.md");
        assert_eq!(rows[1].depth, 1);
    }

    fn filter_fixture() -> FileNode {
        fn node(path: &str, children: Vec<FileNode>) -> FileNode {
            FileNode {
                path: PathBuf::from(path),
                name: Path::new(path)
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned(),
                kind: if path.ends_with(".md") {
                    FileKind::Note
                } else {
                    FileKind::Folder
                },
                children,
            }
        }
        node(
            "Root",
            vec![
                node(
                    "Docs",
                    vec![
                        node(
                            "Docs/Projects",
                            vec![
                                node("Docs/Projects/Plan.md", vec![]),
                                node("Docs/Projects/Other.md", vec![]),
                            ],
                        ),
                        node("Docs/Readme.md", vec![]),
                    ],
                ),
                node("Index.md", vec![]),
            ],
        )
    }

    #[test]
    fn filter_reveals_collapsed_nested_notes_and_preserves_ancestors() {
        let rows = filter_tree(&filter_fixture(), &HashSet::new(), "pLaN");
        let visible: Vec<_> = rows
            .iter()
            .map(|row| (row.name.as_str(), row.depth, row.expanded))
            .collect();
        assert_eq!(
            visible,
            vec![
                ("Docs", 0, true),
                ("Projects", 1, true),
                ("Plan.md", 2, false)
            ]
        );
    }

    #[test]
    fn matching_folder_reveals_its_contents_without_unrelated_siblings() {
        let rows = filter_tree(&filter_fixture(), &HashSet::new(), "projects");
        let visible: Vec<_> = rows.iter().map(|row| row.name.as_str()).collect();
        assert_eq!(visible, vec!["Docs", "Projects", "Plan.md", "Other.md"]);
        let rows = filter_tree(&filter_fixture(), &HashSet::new(), "docs");
        assert_eq!(rows.len(), 5);
        assert_eq!(rows[4].name, "Readme.md");
    }

    #[test]
    fn no_matches_returns_no_rows_and_clearing_filter_restores_expansion() {
        let tree = filter_fixture();
        let expanded = HashSet::from([PathBuf::from("Docs")]);
        assert!(filter_tree(&tree, &expanded, "missing").is_empty());
        assert_eq!(filter_tree(&tree, &expanded, "plan").len(), 3);
        let rows = filter_tree(&tree, &expanded, "   ");
        let visible: Vec<_> = rows
            .iter()
            .map(|row| (row.name.as_str(), row.expanded))
            .collect();
        assert_eq!(
            visible,
            vec![
                ("Docs", true),
                ("Projects", false),
                ("Readme.md", false),
                ("Index.md", false)
            ]
        );
        assert_eq!(expanded, HashSet::from([PathBuf::from("Docs")]));
    }

    fn note_key(path: &str) -> TabKey {
        TabKey::Note(NoteId::parse(path).unwrap())
    }

    #[test]
    fn split_panes_keep_focus_predictable_across_switching_moving_and_closing() {
        let mut panes = PaneTabs::new();
        let (a, b, c) = (note_key("A.md"), note_key("B.md"), note_key("C.md"));
        panes.open(a.clone());
        panes.open(b.clone());
        panes.open(c.clone());
        assert_eq!(panes.primary, vec![a.clone(), b.clone(), c.clone()]);
        assert_eq!(panes.active_tab(), Some(&c));

        assert!(panes.begin_split(c.clone(), a.clone()));
        assert_eq!(panes.primary, vec![b.clone(), c.clone()]);
        assert_eq!(panes.secondary, vec![a.clone()]);
        assert_eq!(panes.active_tab(), Some(&c));
        assert_eq!(panes.focused(), SplitPane::Primary);

        assert!(panes.select_in_pane(SplitPane::Secondary, &a));
        assert_eq!(panes.focused(), SplitPane::Secondary);
        assert_eq!(panes.active_tab(), Some(&a));

        panes.open(c.clone());
        assert_eq!(panes.secondary, vec![a.clone(), c.clone()]);
        assert_eq!(panes.active_tab(), Some(&c));
        assert_eq!(panes.cycle_focused(true), Some(a.clone()));
        assert_eq!(panes.cycle_focused(false), Some(c.clone()));

        assert_eq!(panes.move_active_between_panes(), Some(c.clone()));
        assert_eq!(panes.primary, vec![b.clone(), c.clone()]);
        assert_eq!(panes.secondary, vec![a.clone()]);
        assert_eq!(panes.focused(), SplitPane::Primary);
        assert_eq!(panes.active_tab(), Some(&c));

        assert_eq!(panes.move_active_between_panes(), Some(c.clone()));
        assert_eq!(panes.focused(), SplitPane::Secondary);
        assert_eq!(panes.active_tab(), Some(&c));
        assert_eq!(panes.primary_active, Some(b.clone()));

        assert!(panes.close(&c));
        assert_eq!(panes.secondary, vec![a.clone()]);
        assert_eq!(panes.active_tab(), Some(&a));
        assert_eq!(panes.focused(), SplitPane::Secondary);

        assert!(panes.close(&a));
        assert!(!panes.is_split());
        assert_eq!(panes.focused(), SplitPane::Primary);
        assert_eq!(panes.primary, vec![b.clone()]);
        assert_eq!(panes.active_tab(), Some(&b));

        assert!(panes.close(&b));
        assert!(panes.primary.is_empty());
        assert_eq!(panes.active_tab(), None);
    }

    #[test]
    fn closing_last_primary_tab_promotes_the_secondary_pane() {
        let mut panes = PaneTabs::new();
        let (a, b, c) = (note_key("A.md"), note_key("B.md"), note_key("C.md"));
        panes.open(a.clone());
        panes.open(b.clone());
        panes.begin_split(b.clone(), a.clone());
        panes.select_in_pane(SplitPane::Secondary, &a);
        assert!(panes.close(&b));
        assert!(!panes.is_split());
        assert_eq!(panes.primary, vec![a.clone()]);
        assert_eq!(panes.focused(), SplitPane::Primary);
        assert_eq!(panes.active_tab(), Some(&a));

        let mut panes = PaneTabs::new();
        panes.open(a.clone());
        panes.open(b.clone());
        panes.open(c.clone());
        assert!(panes.close(&c));
        assert_eq!(panes.active_tab(), Some(&b));
        assert!(panes.close(&b));
        assert_eq!(panes.active_tab(), Some(&a));
        assert!(panes.close(&a));
        assert_eq!(panes.active_tab(), None);
    }

    #[test]
    fn unsplit_merges_lists_and_keeps_the_focused_pane_active() {
        let mut panes = PaneTabs::new();
        let (a, b, c) = (note_key("A.md"), note_key("B.md"), note_key("C.md"));
        for key in [&a, &b, &c] {
            panes.open(key.clone());
        }
        panes.begin_split(c.clone(), a.clone());
        panes.select_in_pane(SplitPane::Secondary, &a);
        panes.unsplit();
        assert!(!panes.is_split());
        assert_eq!(panes.focused(), SplitPane::Primary);
        assert_eq!(panes.primary, vec![b.clone(), c.clone(), a.clone()]);
        assert_eq!(panes.active_tab(), Some(&a));
    }

    #[test]
    fn moving_the_last_tab_collapses_the_split_with_the_moved_tab_active() {
        let mut panes = PaneTabs::new();
        let (a, b) = (note_key("A.md"), note_key("B.md"));
        panes.open(a.clone());
        panes.open(b.clone());
        panes.begin_split(b.clone(), a.clone());
        assert_eq!(panes.move_active_between_panes(), Some(b.clone()));
        assert!(!panes.is_split());
        assert_eq!(panes.primary, vec![a.clone(), b.clone()]);
        assert_eq!(panes.active_tab(), Some(&b));
        assert_eq!(panes.focused(), SplitPane::Primary);
    }

    #[test]
    fn opening_in_focused_pane_lists_in_both_panes_and_close_is_pane_local() {
        let mut panes = PaneTabs::new();
        let (a, b, c) = (note_key("A.md"), note_key("B.md"), note_key("C.md"));
        panes.open(a.clone());
        panes.open(b.clone());
        panes.open(c.clone());
        panes.begin_split(c.clone(), a.clone());
        panes.select_in_pane(SplitPane::Secondary, &a);

        panes.focus_or_open(c.clone());
        assert_eq!(panes.primary, vec![b.clone(), c.clone()]);
        assert_eq!(panes.secondary, vec![a.clone(), c.clone()]);
        assert_eq!(panes.active_tab(), Some(&c));
        assert_eq!(panes.focused(), SplitPane::Secondary);

        panes.select_in_pane(SplitPane::Secondary, &a);
        panes.open(c.clone());
        assert_eq!(panes.secondary, vec![a.clone(), c.clone()]);
        assert_eq!(panes.active_tab(), Some(&c));

        panes.select_in_pane(SplitPane::Secondary, &a);
        assert!(panes.focus_key(&c));
        assert_eq!(panes.focused(), SplitPane::Secondary);
        assert_eq!(panes.active_tab(), Some(&c));

        assert!(panes.close_in(SplitPane::Secondary, &c));
        assert_eq!(panes.secondary, vec![a.clone()]);
        assert_eq!(panes.primary, vec![b.clone(), c.clone()]);
        assert_eq!(panes.contains(&c), Some(SplitPane::Primary));
        assert_eq!(panes.active_tab(), Some(&a));
        assert_eq!(panes.focused(), SplitPane::Secondary);

        assert!(panes.close_in(SplitPane::Primary, &c));
        assert_eq!(panes.primary, vec![b.clone()]);
        assert_eq!(panes.contains(&c), None);
    }

    #[test]
    fn remap_renames_tabs_and_actives_in_both_panes() {
        let mut panes = PaneTabs::new();
        let old_a = note_key("Projects/A.md");
        let old_b = note_key("Projects/B.md");
        panes.open(old_a.clone());
        panes.open(old_b.clone());
        panes.begin_split(old_b.clone(), old_a.clone());
        panes.remap(Path::new("Projects"), Path::new("Archive"));
        assert_eq!(panes.primary, vec![note_key("Archive/B.md")]);
        assert_eq!(panes.secondary, vec![note_key("Archive/A.md")]);
        assert_eq!(panes.active_tab(), Some(&note_key("Archive/B.md")));
        assert_eq!(
            panes.active(SplitPane::Secondary),
            Some(&note_key("Archive/A.md"))
        );
    }

    #[test]
    fn split_ratio_stays_inside_both_minimum_panes() {
        assert_eq!(split_ratio_bounds(1000.0, 8.0, 380.0).0, 380.0 / 992.0);
        assert_eq!(clamp_split_ratio(0.01, 1000.0, 8.0, 380.0), 380.0 / 992.0);
        assert_eq!(
            clamp_split_ratio(0.99, 1000.0, 8.0, 380.0),
            1.0 - 380.0 / 992.0
        );
        assert_eq!(clamp_split_ratio(0.5, 1000.0, 8.0, 380.0), 0.5);
        assert_eq!(clamp_split_ratio(f32::NAN, 1000.0, 8.0, 380.0), 0.5);
        assert_eq!(split_ratio_bounds(700.0, 8.0, 380.0), (0.5, 0.5));
        assert_eq!(clamp_split_ratio(0.2, 700.0, 8.0, 380.0), 0.5);
        assert_eq!(clamp_split_ratio(0.2, 300.0, 8.0, 160.0), 0.5);
        assert_eq!(split_ratio_for_pointer(504.0, 0.0, 1008.0, 8.0, 380.0), 0.5);
        assert_eq!(
            split_ratio_for_pointer(0.0, 0.0, 1008.0, 8.0, 380.0),
            380.0 / 1000.0
        );
        assert_eq!(
            split_ratio_for_pointer(940.0, 100.0, 1008.0, 8.0, 380.0),
            1.0 - 380.0 / 1000.0
        );
    }
}
