//! Application shell: window root, workspace lifecycle, tabs, navigation, modals, and toasts.

pub mod actions;
pub mod assets;
pub mod components;
pub mod editor;
pub mod live_preview;
pub mod quick_switcher;
pub mod search_panel;
pub mod sidebar;
pub mod state;
pub mod tags;
pub mod text_field;
pub mod theme;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Context, Entity, FileDropEvent, FocusHandle, Focusable, MouseButton,
    MouseMoveEvent, MouseUpEvent, PathBuilder, PathPromptOptions, Render, SharedString,
    Subscription, Window, WindowBounds, WindowOptions, bounds, canvas, div, fill, img, point,
    prelude::*, px, size,
};

use crate::app::actions::*;
use crate::app::assets::{NodusAssets, icon};
use crate::app::components::{empty_state, icon_button, primary_button, secondary_button};
use crate::app::editor::{EditorEvent, NoteEditor};
use crate::app::quick_switcher::render_quick_switcher;
use crate::app::search_panel::render_search_panel;
use crate::app::sidebar::render_sidebar;
use crate::app::state::{
    ConflictState, ImageTab, ModalKind, NavigationHistory, NoteTab, SidebarMode, TabItem, TabKey,
    Toast, ToastKind, TreeRow, WorkspaceIntent, WorkspaceRuntime, WorkspaceSetup, ancestor_folders,
    flatten_tree,
};
use crate::app::text_field::{TextField, TextFieldEvent};
use crate::app::theme::Theme;
use crate::audio::GraphSound;
use crate::developer_workspace::{
    CodeLocation, DeveloperWorkspace, RepositoryState, read_code_location,
};
use crate::extensions::{LoadedTemplate, TemplateCatalog};
use crate::graph::Graph;
use crate::history::SnapshotInfo;
use crate::index::NoteIndex;
use crate::notes::NoteId;
use crate::persistence::{
    AppState as PersistedState, EditorMode, NoteViewState, SessionState, reconcile_session,
};
use crate::project_views::{ProjectBoard, ProjectView, build_board};
use crate::search::SearchHit;
use crate::update;
use crate::vault_health::{VaultHealthReport, analyze_vault};
use crate::workspace::{
    FileKind, Workspace, atomic_write, create_folder, create_note, create_note_with_contents,
    delete_entry, modified_time, move_entry, open_external, read_note, rename_entry,
};

pub struct NodusRoot {
    pub persisted: Mutex<PersistedState>,
    pub runtime: Option<WorkspaceRuntime>,
    pub scanning: bool,
    pub workspace_setup: WorkspaceSetup,
    pub setup_request: u64,
    pub open_tabs: Vec<TabItem>,
    pub active_tab: Option<TabKey>,
    pub history: NavigationHistory,
    pub expanded_folders: HashSet<PathBuf>,
    pub tree_rows: Vec<TreeRow>,
    pub file_filter: String,
    pub file_filter_field: Entity<TextField>,
    pub file_filter_subscription: Option<Subscription>,
    pub selected_entry: Option<PathBuf>,
    pub sidebar_mode: SidebarMode,
    pub selected_tag: Option<String>,
    pub sidebar_search_query: String,
    pub sidebar_search_field: Entity<TextField>,
    pub sidebar_search_results: Vec<crate::search::SearchHit>,
    pub sidebar_search_subscription: Option<Subscription>,
    pub sidebar_open: bool,
    pub sidebar_width: f32,
    pub resizing_sidebar: bool,
    pub backlinks_open: bool,
    pub graph_open: bool,
    pub graph_motion: bool,
    pub graph_sound_enabled: bool,
    pub graph_sound: Option<GraphSound>,
    pub graph_last_sound_at: Option<Instant>,
    pub graph_time: f32,
    pub graph_animation_frame: u64,
    pub graph_animation_running: bool,
    pub graph_window_active: bool,
    pub graph_local: bool,
    pub graph_cache: Option<crate::graph::Graph>,
    pub graph_cache_layout: Option<crate::graph::GraphLayout>,
    pub graph_cache_revision: u64,
    pub graph_cache_local: bool,
    pub graph_cache_active: Option<NoteId>,
    pub graph_pan: (f32, f32),
    pub graph_zoom: f32,
    pub graph_dragging: bool,
    pub graph_drag_last: Option<(f32, f32)>,
    pub graph_hovered: Option<NoteId>,
    pub graph_depth: usize,
    pub theme: Theme,
    pub split_active: bool,
    pub split_vertical: bool,
    pub split_primary: Option<TabKey>,
    pub split_secondary: Option<TabKey>,
    pub modal: Option<ModalKind>,
    pub modal_field: Option<Entity<TextField>>,
    pub modal_subscription: Option<Subscription>,
    pub quick_switcher_filter: String,
    pub quick_switcher_selected: usize,
    pub search_query: String,
    pub search_results: Vec<SearchHit>,
    pub search_request_id: u64,
    pub search_selected: usize,
    pub toasts: Vec<Toast>,
    pub next_toast_id: u64,
    pub autosave_pending: HashSet<NoteId>,
    pub position_save_pending: bool,
    pub focus_editor_requested: bool,
    pub syncing: bool,
    pub vault_health_report: Option<VaultHealthReport>,
    pub project_board: Option<ProjectBoard>,
    pub project_view: ProjectView,
    pub extensions: TemplateCatalog,
    pub focus_handle: FocusHandle,
    pub drop_active: bool,
    pub drop_paths: Vec<PathBuf>,
    pub pending_drop_files: Vec<(PathBuf, PathBuf, NoteId)>,
    pub pending_drop_skip_existing: usize,
    pub pending_drop_skip_non_md: usize,
    pub drag_source: Option<PathBuf>,
    pub drag_target: Option<PathBuf>,
    pub pending_drag_source: Option<PathBuf>,
    pub pending_drag_target: Option<PathBuf>,
    pub update_available: Option<update::UpdateInfo>,
    pub checking_update: bool,
}

impl Focusable for NodusRoot {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl NodusRoot {
    pub fn new(persisted: PersistedState, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let graph_motion = persisted.graph_motion;
        let graph_sound_enabled = persisted.graph_sound;
        let initial_workspace = persisted
            .last_workspace
            .clone()
            .filter(|path| path.is_dir());

        let sidebar_search_field = cx.new(|cx| TextField::new("Search notes...", cx));
        let sidebar_search_subscription = cx.subscribe_in(
            &sidebar_search_field,
            window,
            |this, _, event: &TextFieldEvent, _, cx| {
                if let TextFieldEvent::Changed(value) = event {
                    this.sidebar_search_query = value.clone();
                    if let Some(rt) = &mut this.runtime {
                        this.sidebar_search_results = rt.index.search(value, 100);
                    } else {
                        this.sidebar_search_results.clear();
                    }
                    cx.notify();
                }
            },
        );

        let file_filter_field = cx.new(|cx| TextField::new("Filter files...", cx));
        let file_filter_subscription = cx.subscribe_in(
            &file_filter_field,
            window,
            |this, _, event: &TextFieldEvent, _, cx| {
                if let TextFieldEvent::Changed(value) = event {
                    this.file_filter = value.clone();
                    cx.notify();
                }
            },
        );
        let mut root = Self {
            persisted: Mutex::new(persisted),
            runtime: None,
            scanning: false,
            workspace_setup: WorkspaceSetup::Welcome,
            setup_request: 0,
            open_tabs: Vec::new(),
            active_tab: None,
            history: NavigationHistory::new(),
            expanded_folders: HashSet::new(),
            tree_rows: Vec::new(),
            file_filter: String::new(),
            file_filter_field,
            file_filter_subscription: Some(file_filter_subscription),
            selected_entry: None,
            sidebar_mode: SidebarMode::Files,
            selected_tag: None,
            sidebar_search_query: String::new(),
            sidebar_search_field,
            sidebar_search_results: Vec::new(),
            sidebar_search_subscription: Some(sidebar_search_subscription),
            sidebar_open: true,
            sidebar_width: 268.0,
            resizing_sidebar: false,
            backlinks_open: true,
            graph_open: false,
            graph_motion,
            graph_sound_enabled,
            graph_sound: if graph_sound_enabled {
                GraphSound::new().map(|mut sound| {
                    sound.set_enabled(true);
                    sound
                })
            } else {
                None
            },
            graph_last_sound_at: None,
            graph_time: 0.0,
            graph_animation_frame: 0,
            graph_animation_running: false,
            graph_window_active: window.is_window_active(),
            graph_local: false,
            graph_cache: None,
            graph_cache_layout: None,
            graph_cache_revision: 0,
            graph_cache_local: false,
            graph_cache_active: None,
            graph_pan: (0.0, 0.0),
            graph_zoom: 1.0,
            graph_dragging: false,
            graph_drag_last: None,
            graph_hovered: None,
            graph_depth: 2,
            theme: Theme::dark(),
            split_active: false,
            split_vertical: true,
            split_primary: None,
            split_secondary: None,
            modal: None,
            modal_field: None,
            modal_subscription: None,
            quick_switcher_filter: String::new(),
            quick_switcher_selected: 0,
            search_query: String::new(),
            search_results: Vec::new(),
            search_request_id: 0,
            search_selected: 0,
            toasts: Vec::new(),
            next_toast_id: 1,
            autosave_pending: HashSet::new(),
            position_save_pending: false,
            focus_editor_requested: false,
            syncing: false,
            vault_health_report: None,
            project_board: None,
            project_view: ProjectView {
                group_by: "status".into(),
                filter: None,
                sort_by: Some("title".into()),
            },
            extensions: load_extensions(),
            focus_handle: cx.focus_handle(),
            drop_active: false,
            drop_paths: Vec::new(),
            pending_drop_files: Vec::new(),
            pending_drop_skip_existing: 0,
            pending_drop_skip_non_md: 0,
            drag_source: None,
            drag_target: None,
            pending_drag_source: None,
            pending_drag_target: None,
            update_available: None,
            checking_update: false,
        };

        window.set_window_title("Nodus");
        if let Some(path) = initial_workspace {
            root.load_workspace_async(path, false, window, cx);
        }
        root.check_for_updates(cx, false);
        root
    }

    pub fn active_note(&self) -> Option<&NoteId> {
        self.active_tab.as_ref().and_then(TabKey::note)
    }

    pub fn active_tab_item(&self) -> Option<&TabItem> {
        let key = self.active_tab.as_ref()?;
        self.open_tabs.iter().find(|tab| &tab.key() == key)
    }

    pub fn active_tab_item_mut(&mut self) -> Option<&mut TabItem> {
        let key = self.active_tab.as_ref()?.clone();
        self.open_tabs.iter_mut().find(|tab| tab.key() == key)
    }

    pub fn push_toast(
        &mut self,
        kind: ToastKind,
        message: impl Into<String>,
        cx: &mut Context<Self>,
    ) {
        let id = self.next_toast_id;
        self.next_toast_id += 1;
        self.toasts.push(Toast {
            id,
            message: message.into(),
            kind,
            created_at: Instant::now(),
        });
        if self.toasts.len() > 4 {
            self.toasts.remove(0);
        }
        cx.spawn(async move |weak, cx| {
            cx.background_executor().timer(Duration::from_secs(4)).await;
            let _ = weak.update(cx, |this, cx| {
                this.toasts.retain(|t| t.id != id);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub fn check_for_updates(&mut self, cx: &mut Context<Self>, notify: bool) {
        if self.checking_update {
            return;
        }
        self.checking_update = true;
        cx.notify();

        let http = cx.http_client();
        cx.spawn(async move |weak, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { update::check(http).await })
                .await;

            let _ = weak.update(cx, |this, cx| {
                this.checking_update = false;
                let had_update = result.is_some();
                this.update_available = result;

                if notify || had_update {
                    if let Some(info) = &this.update_available {
                        this.push_toast(
                            ToastKind::Info,
                            format!("Nodus {} is available", info.version),
                            cx,
                        );
                    } else if notify {
                        this.push_toast(ToastKind::Info, "You're up to date", cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn open_update(&mut self, cx: &mut Context<Self>) {
        if let Some(info) = &self.update_available {
            let url = info
                .installer_url
                .clone()
                .unwrap_or_else(|| info.release_url.clone());
            let _ = open::that(&url);
        } else {
            self.check_for_updates(cx, true);
        }
    }

    pub fn load_workspace_async(
        &mut self,
        path: PathBuf,
        create_if_missing: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dirty_notes: Vec<NoteId> = self
            .open_tabs
            .iter()
            .filter_map(|tab| match tab {
                TabItem::Note(note)
                    if note
                        .editor
                        .as_ref()
                        .is_some_and(|editor| editor.read(cx).is_dirty()) =>
                {
                    Some(note.note.clone())
                }
                _ => None,
            })
            .collect();
        for note in dirty_notes {
            if !self.save_note(&note, cx) {
                return;
            }
        }
        self.save_session_state();
        self.scanning = true;
        self.modal = None;
        self.modal_field = None;
        cx.notify();

        let window_handle = window.window_handle();
        cx.spawn(async move |weak, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let workspace = if create_if_missing {
                        Workspace::create(&path)?
                    } else {
                        Workspace::open(&path)?
                    };
                    let (notes, unreadable) = workspace.read_all_notes();
                    let developer = DeveloperWorkspace::build(workspace.root(), &notes);
                    let index = NoteIndex::build(notes);
                    let history = crate::history::HistoryStore::for_workspace(workspace.root())?;
                    Ok::<WorkspaceRuntime, anyhow::Error>(WorkspaceRuntime {
                        workspace,
                        index,
                        developer,
                        history,
                        unreadable,
                    })
                })
                .await;

            let _ = weak.update(cx, |this, cx| {
                this.scanning = false;
                match result {
                    Ok(runtime) => {
                        this.apply_loaded_workspace(runtime, cx);
                        let _ = window_handle.update(cx, |_, window, _| {
                            if let Some(rt) = &this.runtime {
                                window
                                    .set_window_title(&format!("{} — Nodus", rt.workspace.name()));
                            }
                        });
                    }
                    Err(err) => {
                        this.push_toast(
                            ToastKind::Error,
                            format!("Could not open workspace: {err}"),
                            cx,
                        );
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn begin_setup_scan(&mut self, path: PathBuf, intent: WorkspaceIntent, cx: &mut Context<Self>) {
        self.setup_request = self.setup_request.wrapping_add(1);
        let request = self.setup_request;
        self.workspace_setup = WorkspaceSetup::Scanning {
            path: path.clone(),
            intent: intent.clone(),
            request,
        };
        cx.notify();
        cx.spawn(async move |weak, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { Workspace::open(&path) })
                .await;
            let _ = weak.update(cx, |this, cx| {
                if !matches!(
                    &this.workspace_setup,
                    WorkspaceSetup::Scanning {
                        request: active,
                        ..
                    } if *active == request
                ) {
                    return;
                }
                this.workspace_setup = match result {
                    Ok(workspace) => WorkspaceSetup::Preview {
                        path: workspace.root().to_path_buf(),
                        name: workspace.name().to_string(),
                        note_count: workspace.notes().len(),
                        intent,
                    },
                    Err(error) => WorkspaceSetup::Error {
                        message: format!("Could not inspect workspace: {error}"),
                    },
                };
                cx.notify();
            });
        })
        .detach();
    }

    fn confirm_setup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let WorkspaceSetup::Preview { path, intent, .. } = self.workspace_setup.clone() else {
            return;
        };
        match intent {
            WorkspaceIntent::Create => {
                self.setup_request = self.setup_request.wrapping_add(1);
                let request = self.setup_request;
                self.workspace_setup = WorkspaceSetup::Scanning {
                    path: path.clone(),
                    intent: WorkspaceIntent::Create,
                    request,
                };
                cx.notify();
                let window_handle = window.window_handle();
                let setup_path = path.clone();
                cx.spawn(async move |weak, cx| {
                    let result = cx.background_executor().spawn(async move {
                        let workspace = match Workspace::create_new(&path) {
                            Ok(workspace) => workspace,
                            Err(_) if path.is_dir() => return Ok(None),
                            Err(error) => return Err(error),
                        };
                        let welcome_note = create_note_with_contents(
                            workspace.root(),
                            Path::new(""),
                            "Welcome",
                            "# Welcome to Nodus\n\nCreate notes and folders to organize your ideas. Link notes with [[WikiLinks]].\n\nEverything in your workspace is stored as Markdown files on disk.\n",
                        )
                        .map_err(|error| {
                            anyhow::anyhow!(
                                "workspace folder was created, but Welcome.md could not be written: {error}"
                            )
                        })?;
                        let workspace = workspace.refresh()?;
                        let (notes, unreadable) = workspace.read_all_notes();
                        let developer = DeveloperWorkspace::build(workspace.root(), &notes);
                        let history = crate::history::HistoryStore::for_workspace(workspace.root())?;
                        Ok(Some((
                            WorkspaceRuntime {
                                index: NoteIndex::build(notes),
                                developer,
                                workspace,
                                history,
                                unreadable,
                            },
                            welcome_note,
                        )))
                    })
                    .await;
                    let _ = weak.update(cx, |this, cx| {
                        if !matches!(
                            &this.workspace_setup,
                            WorkspaceSetup::Scanning {
                                request: active,
                                ..
                            } if *active == request
                        ) {
                            return;
                        }
                        match result {
                            Ok(Some((runtime, welcome_note))) => {
                                let root = runtime.workspace.root().to_path_buf();
                                {
                                    let mut persisted = this.persisted.lock().unwrap();
                                    let session = persisted.session_mut(&root);
                                    session.tabs = vec![welcome_note.clone()];
                                    session.active = Some(welcome_note);
                                    let _ = persisted.save();
                                }
                                this.workspace_setup = WorkspaceSetup::Welcome;
                                this.apply_loaded_workspace(runtime, cx);
                                let _ = window_handle.update(cx, |_, window, _| {
                                    window.set_window_title("Welcome — Nodus")
                                });
                            }
                            Ok(None) => this.begin_setup_scan(setup_path, WorkspaceIntent::Open, cx),
                            Err(error) => {
                                this.workspace_setup = WorkspaceSetup::Error {
                                    message: error.to_string(),
                                }
                            }
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
            WorkspaceIntent::Open => {
                self.setup_request = self.setup_request.wrapping_add(1);
                let request = self.setup_request;
                self.workspace_setup = WorkspaceSetup::Scanning {
                    path: path.clone(),
                    intent: WorkspaceIntent::Open,
                    request,
                };
                cx.notify();
                let window_handle = window.window_handle();
                cx.spawn(async move |weak, cx| {
                    let result = cx
                        .background_executor()
                        .spawn(async move {
                            let workspace = Workspace::open(&path)?;
                            let (notes, unreadable) = workspace.read_all_notes();
                            let developer = DeveloperWorkspace::build(workspace.root(), &notes);
                            let history =
                                crate::history::HistoryStore::for_workspace(workspace.root())?;
                            Ok::<WorkspaceRuntime, anyhow::Error>(WorkspaceRuntime {
                                index: NoteIndex::build(notes),
                                developer,
                                workspace,
                                history,
                                unreadable,
                            })
                        })
                        .await;
                    let _ = weak.update(cx, |this, cx| {
                        if !matches!(
                            &this.workspace_setup,
                            WorkspaceSetup::Scanning {
                                request: active,
                                ..
                            } if *active == request
                        ) {
                            return;
                        }
                        match result {
                            Ok(runtime) => {
                                this.workspace_setup = WorkspaceSetup::Welcome;
                                this.apply_loaded_workspace(runtime, cx);
                            }
                            Err(error) => {
                                this.workspace_setup = WorkspaceSetup::Error {
                                    message: format!("Could not open workspace: {error}"),
                                }
                            }
                        }
                        if let Some(runtime) = &this.runtime {
                            let title = format!("{} — Nodus", runtime.workspace.name());
                            let _ = window_handle
                                .update(cx, |_, window, _| window.set_window_title(&title));
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
        }
    }

    fn apply_loaded_workspace(&mut self, runtime: WorkspaceRuntime, cx: &mut Context<Self>) {
        let root_path = runtime.workspace.root().to_path_buf();
        let workspace_notes = runtime.workspace.notes().to_vec();
        let unreadable_count = runtime.unreadable.len();

        let mut session = {
            let mut persisted = self.persisted.lock().unwrap();
            persisted.remember_workspace(&root_path);
            let mut s = persisted.session(&root_path).cloned().unwrap_or_default();
            reconcile_session(&mut s, &workspace_notes);
            let _ = persisted.save();
            s
        };

        self.open_tabs.clear();
        self.active_tab = None;
        self.history.clear();
        self.expanded_folders.clear();
        self.selected_entry = None;
        self.selected_tag = None;
        self.sidebar_search_query.clear();
        self.sidebar_search_results.clear();
        self.file_filter.clear();
        self.file_filter_field
            .update(cx, |field, cx| field.set_text("", false, cx));
        self.graph_cache = None;
        self.graph_cache_layout = None;
        self.graph_cache_revision = 0;
        self.graph_cache_active = None;
        self.graph_pan = (0.0, 0.0);
        self.graph_zoom = 1.0;
        self.graph_dragging = false;
        self.graph_drag_last = None;
        self.graph_hovered = None;
        self.graph_depth = 2;
        self.sidebar_search_field
            .update(cx, |field, cx| field.set_text("", false, cx));
        self.sidebar_width = session.sidebar_width;
        self.backlinks_open = session.backlinks_open;
        self.graph_open = session.graph_open;
        self.runtime = Some(runtime);
        self.start_graph_animation(cx);
        self.rebuild_tree_rows();

        let tabs_to_open = std::mem::take(&mut session.tabs);
        let active_to_restore = session.active.take();

        for note in tabs_to_open {
            self.open_note_internal(note, false, cx);
        }
        if let Some(active) = active_to_restore {
            self.open_note_internal(active, true, cx);
        }
        if unreadable_count > 0 {
            self.push_toast(
                ToastKind::Info,
                format!("{unreadable_count} non-UTF-8 Markdown file(s) skipped from index"),
                cx,
            );
        }
        self.focus_editor_requested = true;
        self.save_session_state();
    }

    pub fn rebuild_tree_rows(&mut self) {
        if let Some(runtime) = &self.runtime {
            self.tree_rows = flatten_tree(runtime.workspace.tree(), &self.expanded_folders);
        } else {
            self.tree_rows.clear();
        }
    }

    pub fn save_session_state(&self) {
        let Some(runtime) = &self.runtime else {
            return;
        };
        let root_path = runtime.workspace.root();
        let tabs: Vec<NoteId> = self
            .open_tabs
            .iter()
            .filter_map(|t| t.note().map(|n| n.note.clone()))
            .collect();
        let active = self.active_note().cloned();
        let reading = self
            .active_tab_item()
            .and_then(|t| t.note())
            .is_some_and(|n| n.reading);

        let mut persisted = self.persisted.lock().unwrap();
        let mut note_views = persisted
            .session(root_path)
            .map(|session| session.note_views.clone())
            .unwrap_or_default();
        for tab in &self.open_tabs {
            let TabItem::Note(note_tab) = tab else {
                continue;
            };
            note_views.insert(
                note_tab.note.clone(),
                NoteViewState {
                    mode: note_tab.editor_mode,
                    reading: note_tab.reading,
                    cursor: note_tab.cursor,
                    scroll_y: note_tab.scroll_y,
                },
            );
        }

        let session = SessionState {
            tabs,
            active,
            reading,
            note_views,
            sidebar_width: self.sidebar_width,
            backlinks_open: self.backlinks_open,
            graph_open: self.graph_open,
        };
        persisted.set_session(root_path, session);
        let _ = persisted.save();
    }

    pub fn open_note(
        &mut self,
        note: NoteId,
        record_history: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_note_internal(note, record_history, cx);
        self.save_session_state();
        self.focus_active_editor(window, cx);
        cx.notify();
    }

    fn focus_active_editor(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(TabItem::Note(note)) = self.active_tab_item()
            && !note.reading
            && let Some(editor) = &note.editor
        {
            window.focus(&editor.read(cx).focus_handle());
        } else {
            window.focus(&self.focus_handle);
        }
    }

    pub fn set_editor_mode(
        &mut self,
        mode: EditorMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(TabItem::Note(note)) = self.active_tab_item_mut() else {
            return;
        };
        note.editor_mode = mode;
        note.reading = false;
        let editor = note.editor.clone();
        if let Some(editor) = editor {
            editor.update(cx, |editor, _| editor.set_editor_mode(mode));
        }
        self.save_session_state();
        self.focus_active_editor(window, cx);
        cx.notify();
    }

    fn follow_wikilink(&mut self, target: &str, cx: &mut Context<Self>) {
        let resolution = self
            .runtime
            .as_ref()
            .map(|runtime| runtime.index.resolve(target));
        match resolution {
            Some(crate::backlinks::LinkResolution::Note(note)) => {
                self.open_note_internal(note, true, cx);
                self.save_session_state();
                self.focus_editor_requested = true;
                cx.notify();
            }
            Some(crate::backlinks::LinkResolution::Ambiguous(notes)) => {
                self.push_toast(
                    ToastKind::Error,
                    format!(
                        "WikiLink is ambiguous: {}",
                        notes
                            .iter()
                            .map(NoteId::title)
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                    cx,
                );
            }
            Some(crate::backlinks::LinkResolution::Missing) | None => {
                self.push_toast(ToastKind::Info, format!("No note matches [[{target}]]"), cx);
            }
        }
    }

    fn open_note_internal(&mut self, note: NoteId, record_history: bool, cx: &mut Context<Self>) {
        let key = TabKey::Note(note.clone());
        for folder in ancestor_folders(note.as_path()) {
            self.expanded_folders.insert(folder);
        }
        self.rebuild_tree_rows();
        self.selected_entry = Some(note.as_path().to_path_buf());

        if self.open_tabs.iter().any(|t| t.key() == key) {
            self.active_tab = Some(key);
            if record_history {
                self.history.visit(note);
            }
            return;
        }

        let Some(runtime) = &self.runtime else {
            return;
        };
        let note_view = {
            let persisted = self.persisted.lock().unwrap();
            persisted
                .session(runtime.workspace.root())
                .and_then(|session| {
                    session.note_views.get(&note).cloned().or_else(|| {
                        (session.note_views.is_empty() && session.reading).then(|| NoteViewState {
                            reading: true,
                            ..NoteViewState::default()
                        })
                    })
                })
                .unwrap_or_default()
        };
        let abs = runtime.workspace.note_path(&note);
        match read_note(&abs) {
            Ok(text) => {
                let mtime = modified_time(&abs);
                let editor = cx.new(|cx| NoteEditor::new(text, cx));
                editor.update(cx, |editor, _| {
                    editor.set_editor_mode(note_view.mode);
                    editor.restore_position(note_view.cursor, note_view.scroll_y);
                });
                let edited_note = note.clone();
                let editor_subscription = cx.subscribe(
                    &editor,
                    move |this, _, event: &EditorEvent, cx| match event {
                        EditorEvent::Edited => this.schedule_autosave(edited_note.clone(), cx),
                        EditorEvent::PositionChanged { cursor, scroll_y } => {
                            if let Some(tab) = this.open_tabs.iter_mut().find_map(|tab| match tab {
                                TabItem::Note(tab) if tab.note == edited_note => Some(tab),
                                _ => None,
                            }) {
                                tab.cursor = *cursor;
                                tab.scroll_y = *scroll_y;
                            }
                            this.schedule_position_save(cx);
                        }
                        EditorEvent::OpenWikiLink(target) => this.follow_wikilink(target, cx),
                    },
                );
                let note_tab = NoteTab {
                    note: note.clone(),
                    editor: Some(editor),
                    editor_subscription: Some(editor_subscription),
                    disk_mtime: mtime,
                    editor_mode: note_view.mode,
                    reading: note_view.reading,
                    cursor: note_view.cursor,
                    scroll_y: note_view.scroll_y,
                    conflict: None,
                    pending_scroll_line: None,
                    last_edit_at: None,
                };
                self.open_tabs.push(TabItem::Note(note_tab));
                self.active_tab = Some(key);
                self.focus_editor_requested = true;
                if record_history {
                    self.history.visit(note);
                }
            }
            Err(err) => {
                self.push_toast(ToastKind::Error, format!("Cannot open {}: {err}", note), cx);
            }
        }
    }

    pub fn open_image(&mut self, relative: &Path, cx: &mut Context<Self>) {
        let Some(runtime) = &self.runtime else {
            return;
        };
        let key = TabKey::Image(relative.to_path_buf());
        if !self.open_tabs.iter().any(|t| t.key() == key) {
            let abs = runtime.workspace.root().join(relative);
            let name = relative
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| relative.display().to_string());
            self.open_tabs.push(TabItem::Image(ImageTab {
                relative: relative.to_path_buf(),
                absolute: abs,
                name,
            }));
        }
        self.active_tab = Some(key);
        cx.notify();
    }

    pub fn on_tree_row_clicked(
        &mut self,
        relative: &Path,
        kind: FileKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.selected_entry = Some(relative.to_path_buf());
        match kind {
            FileKind::Folder => {
                if self.expanded_folders.contains(relative) {
                    self.expanded_folders.remove(relative);
                } else {
                    self.expanded_folders.insert(relative.to_path_buf());
                }
                self.rebuild_tree_rows();
            }
            FileKind::Note => {
                if let Some(note) = NoteId::parse(relative) {
                    self.open_note(note, true, window, cx);
                }
            }
            FileKind::Image => {
                self.open_image(relative, cx);
            }
            FileKind::Other => {
                if let Some(runtime) = &self.runtime {
                    let abs = runtime.workspace.root().join(relative);
                    if let Err(err) = open_external(&abs) {
                        self.push_toast(ToastKind::Error, err.to_string(), cx);
                    }
                }
            }
        }
        cx.notify();
    }

    pub fn close_tab_by_key(&mut self, key: &TabKey, cx: &mut Context<Self>) {
        let Some(idx) = self.open_tabs.iter().position(|t| &t.key() == key) else {
            return;
        };
        if let Some(note) = key.note()
            && !self.save_note(note, cx)
        {
            return;
        }
        self.open_tabs.remove(idx);
        if self.active_tab.as_ref() == Some(key) {
            if self.open_tabs.is_empty() {
                self.active_tab = None;
            } else {
                let next_idx = idx.min(self.open_tabs.len() - 1);
                self.active_tab = Some(self.open_tabs[next_idx].key());
            }
        }
        self.save_session_state();
        cx.notify();
    }

    pub fn set_sidebar_mode(
        &mut self,
        mode: SidebarMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.sidebar_mode = mode;
        if mode == SidebarMode::Search {
            self.sidebar_search_field.read(cx).focus(window);
        }
        cx.notify();
    }

    pub fn prompt_open_workspace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let setup = self.runtime.is_none();
        if setup {
            self.setup_request = self.setup_request.wrapping_add(1);
            self.workspace_setup = WorkspaceSetup::Welcome;
        }
        let setup_request = self.setup_request;
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Select Workspace Folder".into()),
        });
        let window_handle = window.window_handle();
        cx.spawn(async move |weak, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(folder) = paths.into_iter().next()
            {
                let _ = window_handle.update(cx, |_, window, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        if setup {
                            if this.setup_request == setup_request {
                                this.begin_setup_scan(folder, WorkspaceIntent::Open, cx);
                            }
                        } else {
                            this.load_workspace_async(folder, false, window, cx);
                        }
                    });
                });
            }
        })
        .detach();
    }

    pub fn prompt_create_workspace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let setup = self.runtime.is_none();
        if setup {
            self.setup_request = self.setup_request.wrapping_add(1);
            self.workspace_setup = WorkspaceSetup::Welcome;
        }
        let setup_request = self.setup_request;
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(
                if setup {
                    "Choose Parent Folder for New Workspace"
                } else {
                    "Choose Folder for New Workspace"
                }
                .into(),
            ),
        });
        let window_handle = window.window_handle();
        cx.spawn(async move |weak, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(folder) = paths.into_iter().next()
            {
                let _ = window_handle.update(cx, |_, window, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        if setup {
                            if this.setup_request == setup_request {
                                this.open_text_modal(
                                    ModalKind::CreateWorkspaceName { parent: folder },
                                    "Workspace name",
                                    "",
                                    false,
                                    window,
                                    cx,
                                );
                            }
                        } else {
                            this.load_workspace_async(folder, true, window, cx);
                        }
                    });
                });
            }
        })
        .detach();
    }

    fn selected_parent_folder(&self) -> PathBuf {
        let Some(runtime) = &self.runtime else {
            return PathBuf::new();
        };
        let Some(sel) = &self.selected_entry else {
            return PathBuf::new();
        };
        if let Some(node) = runtime.workspace.tree().find(sel) {
            if node.is_folder() {
                return sel.clone();
            }
        }
        sel.parent().map(Path::to_path_buf).unwrap_or_default()
    }

    fn open_text_modal(
        &mut self,
        kind: ModalKind,
        placeholder: &'static str,
        initial: &str,
        select_all: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let field = cx.new(|cx| {
            let mut f = TextField::new(placeholder, cx);
            if !initial.is_empty() {
                f.set_text(initial, select_all, cx);
            }
            f
        });
        field.read(cx).focus(window);
        let sub = cx.subscribe_in(
            &field,
            window,
            |this, _, event: &TextFieldEvent, window, cx| match event {
                TextFieldEvent::Submit(value) => {
                    this.handle_modal_submit(value.clone(), window, cx)
                }
                TextFieldEvent::Cancel => this.dismiss_modal(window, cx),
                TextFieldEvent::Changed(_) => {}
            },
        );
        self.modal = Some(kind);
        self.modal_field = Some(field);
        self.modal_subscription = Some(sub);
        cx.notify();
    }

    fn handle_modal_submit(&mut self, value: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(modal) = self.modal.clone() else {
            return;
        };
        if matches!(modal, ModalKind::CodeCapture) {
            self.capture_code_range(value.trim(), window, cx);
            return;
        }
        if matches!(modal, ModalKind::QuickCapture) {
            let body = value.trim();
            if body.is_empty() {
                self.push_toast(ToastKind::Error, "Capture text cannot be empty", cx);
                return;
            }
            let Some(runtime) = &mut self.runtime else {
                return;
            };
            let root = runtime.workspace.root().to_path_buf();
            let inbox = root.join("Inbox");
            let contents = format!("# Capture\n\n{body}\n");
            let result = std::fs::create_dir_all(&inbox)
                .map_err(anyhow::Error::from)
                .and_then(|_| {
                    create_note_with_contents(&root, Path::new("Inbox"), "Capture", &contents)
                });
            match result {
                Ok(note) => {
                    runtime.index.add(note.clone(), &contents);
                    runtime.developer.update_note(note.clone(), &contents);
                    if let Ok(workspace) = runtime.workspace.refresh() {
                        runtime.workspace = workspace;
                    }
                    self.dismiss_modal(window, cx);
                    self.open_note(note, true, window, cx);
                    self.push_toast(ToastKind::Success, "Captured to Inbox", cx);
                }
                Err(error) => self.push_toast(
                    ToastKind::Error,
                    format!("Could not capture note: {error}"),
                    cx,
                ),
            }
            return;
        }
        if let ModalKind::CreateWorkspaceName { parent } = modal {
            let name = value.trim();
            if !crate::notes::is_safe_file_name(name) {
                self.workspace_setup = WorkspaceSetup::Error {
                    message: "Enter a valid single folder name.".into(),
                };
                self.dismiss_modal(window, cx);
                cx.notify();
                return;
            }
            let target =
                std::path::absolute(parent.join(name)).unwrap_or_else(|_| parent.join(name));
            self.dismiss_modal(window, cx);
            if target.exists() {
                self.begin_setup_scan(target, WorkspaceIntent::Open, cx);
            } else {
                self.workspace_setup = WorkspaceSetup::Preview {
                    path: target,
                    name: name.to_string(),
                    note_count: 0,
                    intent: WorkspaceIntent::Create,
                };
                cx.notify();
            }
            return;
        }
        let Some(runtime) = &mut self.runtime else {
            return;
        };
        let root = runtime.workspace.root().to_path_buf();

        match modal {
            ModalKind::NewNote { parent } => {
                let title = if value.trim().is_empty() {
                    "Untitled"
                } else {
                    value.trim()
                };
                match create_note(&root, &parent, title) {
                    Ok(note_id) => {
                        match runtime.workspace.refresh() {
                            Ok(ws) => runtime.workspace = ws,
                            Err(err) => {
                                self.push_toast(ToastKind::Error, err.to_string(), cx);
                                return;
                            }
                        }
                        runtime.index.add(note_id.clone(), "");
                        runtime.developer.update_note(note_id.clone(), "");
                        self.dismiss_modal(window, cx);
                        self.open_note(note_id, true, window, cx);
                        self.push_toast(ToastKind::Success, "Note created", cx);
                    }
                    Err(err) => self.push_toast(ToastKind::Error, err.to_string(), cx),
                }
            }
            ModalKind::NewFolder { parent } => {
                let name = value.trim();
                if name.is_empty() {
                    self.push_toast(ToastKind::Error, "Folder name cannot be empty", cx);
                    return;
                }
                match create_folder(&root, &parent, name) {
                    Ok(rel) => {
                        match runtime.workspace.refresh() {
                            Ok(ws) => runtime.workspace = ws,
                            Err(err) => {
                                self.push_toast(ToastKind::Error, err.to_string(), cx);
                                return;
                            }
                        }
                        self.expanded_folders.insert(parent);
                        self.expanded_folders.insert(rel.clone());
                        self.selected_entry = Some(rel);
                        self.rebuild_tree_rows();
                        self.dismiss_modal(window, cx);
                        self.push_toast(ToastKind::Success, "Folder created", cx);
                    }
                    Err(err) => self.push_toast(ToastKind::Error, err.to_string(), cx),
                }
            }
            ModalKind::RenameEntry { relative, .. } => {
                let new_name = value.trim();
                if new_name.is_empty() {
                    self.push_toast(ToastKind::Error, "Name cannot be empty", cx);
                    return;
                }
                match rename_entry(&root, &relative, new_name) {
                    Ok(new_rel) => {
                        let old_note = NoteId::parse(&relative);
                        let new_note = NoteId::parse(&new_rel);
                        if let (Some(old_id), Some(new_id)) = (old_note, new_note) {
                            for tab in &mut self.open_tabs {
                                if let Some(nt) = tab.note_mut()
                                    && nt.note == old_id
                                {
                                    nt.note = new_id.clone();
                                }
                            }
                            if self.active_tab == Some(TabKey::Note(old_id.clone())) {
                                self.active_tab = Some(TabKey::Note(new_id.clone()));
                            }
                            self.history.rename_note(&old_id, &new_id);
                        }
                        self.selected_entry = Some(new_rel);
                        self.dismiss_modal(window, cx);
                        self.refresh_workspace_sync(cx);
                        self.save_session_state();
                        self.push_toast(ToastKind::Success, "Renamed", cx);
                    }
                    Err(err) => self.push_toast(ToastKind::Error, err.to_string(), cx),
                }
            }
            _ => {}
        }
    }

    fn confirm_delete_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ModalKind::DeleteConfirm { relative, .. }) = self.modal.clone() else {
            return;
        };
        let Some(runtime) = &self.runtime else {
            return;
        };
        let root = runtime.workspace.root().to_path_buf();
        match delete_entry(&root, &relative) {
            Ok(()) => {
                self.open_tabs.retain(|tab| match tab.key() {
                    TabKey::Note(id) => !id.as_path().starts_with(&relative),
                    TabKey::Image(path) => !path.starts_with(&relative),
                });
                if let Some(active) = &self.active_tab {
                    if !self.open_tabs.iter().any(|t| &t.key() == active) {
                        self.active_tab = self.open_tabs.last().map(TabItem::key);
                    }
                }
                if let Some(note_id) = NoteId::parse(&relative) {
                    self.history.remove_note(&note_id);
                }
                if self.selected_entry.as_ref() == Some(&relative) {
                    self.selected_entry = None;
                }
                self.dismiss_modal(window, cx);
                self.refresh_workspace_sync(cx);
                self.save_session_state();
                self.push_toast(ToastKind::Success, "Moved to recycle bin", cx);
            }
            Err(err) => self.push_toast(ToastKind::Error, err.to_string(), cx),
        }
    }

    pub fn refresh_workspace_sync(&mut self, cx: &mut Context<Self>) {
        let Some(runtime) = &mut self.runtime else {
            return;
        };
        match runtime.workspace.refresh() {
            Ok(ws) => {
                let (notes, unreadable) = ws.read_all_notes();
                let note_text: HashMap<NoteId, String> = notes.iter().cloned().collect();
                runtime.developer.rebuild_references(&notes);
                runtime.index = NoteIndex::build(notes);
                runtime.unreadable = unreadable;
                runtime.workspace = ws;
                for item in &mut self.open_tabs {
                    let TabItem::Note(tab) = item else {
                        continue;
                    };
                    let Some(text) = note_text.get(&tab.note) else {
                        continue;
                    };
                    let path = runtime.workspace.note_path(&tab.note);
                    let mtime = modified_time(&path);
                    if mtime == tab.disk_mtime {
                        continue;
                    }
                    if let Some(editor) = &tab.editor {
                        if editor.read(cx).is_dirty() {
                            tab.conflict = Some(ConflictState {
                                disk_text: text.clone(),
                            });
                        } else {
                            editor.update(cx, |editor, _| {
                                editor.reload(text.clone());
                                editor.mark_saved();
                            });
                            tab.disk_mtime = mtime;
                            tab.conflict = None;
                        }
                    }
                }
                self.rebuild_tree_rows();
                cx.notify();
            }
            Err(err) => {
                self.push_toast(ToastKind::Error, format!("Refresh failed: {err}"), cx);
            }
        }
    }

    pub fn reveal_selected(&mut self, cx: &mut Context<Self>) {
        let Some(runtime) = &self.runtime else {
            return;
        };
        let Some(rel) = &self.selected_entry else {
            return;
        };
        cx.reveal_path(&runtime.workspace.root().join(rel));
    }

    pub fn dismiss_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.modal = None;
        self.modal_field = None;
        self.modal_subscription = None;
        window.focus(&self.focus_handle);
        cx.notify();
    }

    // --- Action Handlers ---

    pub fn save_active_note(&mut self, _: &Save, _window: &mut Window, cx: &mut Context<Self>) {
        let Some(note) = self.active_note().cloned() else {
            return;
        };
        self.save_note(&note, cx);
    }

    pub fn sync_vault(&mut self, _: &SyncVault, _window: &mut Window, cx: &mut Context<Self>) {
        if self.syncing {
            return;
        }
        let dirty_notes: Vec<NoteId> = self
            .open_tabs
            .iter()
            .filter_map(|tab| match tab {
                TabItem::Note(note)
                    if note
                        .editor
                        .as_ref()
                        .is_some_and(|editor| editor.read(cx).is_dirty()) =>
                {
                    Some(note.note.clone())
                }
                _ => None,
            })
            .collect();
        for note in dirty_notes {
            if !self.save_note(&note, cx) {
                return;
            }
        }
        let Some(root) = self
            .runtime
            .as_ref()
            .map(|runtime| runtime.workspace.root().to_path_buf())
        else {
            self.push_toast(ToastKind::Info, "Open a Git-backed workspace to sync", cx);
            return;
        };
        self.syncing = true;
        self.push_toast(
            ToastKind::Info,
            "Syncing with the configured Git remote…",
            cx,
        );
        cx.notify();
        cx.spawn(async move |weak, cx| {
            let result = cx.background_executor().spawn(async move {
                let pull = Command::new("git").args(["-C"]).arg(&root).args(["pull", "--rebase"]).env("GIT_TERMINAL_PROMPT", "0").output()?;
                if !pull.status.success() { anyhow::bail!("pull failed"); }
                let push = Command::new("git").args(["-C"]).arg(&root).args(["push"]).env("GIT_TERMINAL_PROMPT", "0").output()?;
                if !push.status.success() { anyhow::bail!("push failed"); }
                Ok::<(), anyhow::Error>(())
            }).await;
            let _ = weak.update(cx, |this, cx| {
                this.syncing = false;
                this.refresh_workspace_sync(cx);
                match result {
                    Ok(()) => {
                        this.push_toast(ToastKind::Success, "Workspace synced", cx);
                    }
                    Err(_) => this.push_toast(ToastKind::Error, "Git sync failed. Check the remote, credentials, and uncommitted changes in your Git client.", cx),
                }
                cx.notify();
            });
        }).detach();
    }

    fn schedule_autosave(&mut self, note: NoteId, cx: &mut Context<Self>) {
        let Some(tab) = self.open_tabs.iter_mut().find_map(|tab| match tab {
            TabItem::Note(tab) if tab.note == note => Some(tab),
            _ => None,
        }) else {
            return;
        };
        tab.last_edit_at = Some(Instant::now());
        if !self.autosave_pending.insert(note.clone()) {
            return;
        }
        let Some(workspace_root) = self
            .runtime
            .as_ref()
            .map(|runtime| runtime.workspace.root().to_path_buf())
        else {
            self.autosave_pending.remove(&note);
            return;
        };
        cx.spawn(async move |weak, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(600))
                    .await;
                let keep_waiting = weak
                    .update(cx, |this, cx| {
                        if this
                            .runtime
                            .as_ref()
                            .is_none_or(|runtime| runtime.workspace.root() != workspace_root)
                        {
                            this.autosave_pending.remove(&note);
                            return false;
                        }
                        let last_edit = this.open_tabs.iter().find_map(|tab| match tab {
                            TabItem::Note(tab) if tab.note == note => tab.last_edit_at,
                            _ => None,
                        });
                        if last_edit.is_some_and(|at| at.elapsed() < Duration::from_millis(600)) {
                            return true;
                        }
                        this.autosave_pending.remove(&note);
                        this.save_note(&note, cx);
                        false
                    })
                    .unwrap_or(false);
                if !keep_waiting {
                    break;
                }
            }
        })
        .detach();
    }

    fn schedule_position_save(&mut self, cx: &mut Context<Self>) {
        if self.position_save_pending {
            return;
        }
        self.position_save_pending = true;
        cx.spawn(async move |weak, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(350))
                .await;
            let _ = weak.update(cx, |this, _cx| {
                this.position_save_pending = false;
                this.save_session_state();
            });
        })
        .detach();
    }

    fn save_note(&mut self, note: &NoteId, cx: &mut Context<Self>) -> bool {
        let Some((editor, expected_mtime, conflict)) =
            self.open_tabs.iter().find_map(|tab| match tab {
                TabItem::Note(tab) if &tab.note == note => {
                    Some((tab.editor.clone(), tab.disk_mtime, tab.conflict.clone()))
                }
                _ => None,
            })
        else {
            return false;
        };
        let Some(editor) = editor else {
            return false;
        };
        let text = editor.read(cx).text().to_string();
        if !editor.read(cx).is_dirty() {
            return true;
        }
        if let Some(conflict) = conflict {
            self.modal = Some(ModalKind::ExternalConflict {
                note: note.clone(),
                disk_text: conflict.disk_text,
                local_text: text,
            });
            cx.notify();
            return false;
        }
        let Some(runtime) = &self.runtime else {
            return false;
        };
        let path = runtime.workspace.note_path(note);
        let history = runtime.history.clone();
        let disk_mtime = modified_time(&path);
        let disk_text = match read_note(&path) {
            Ok(text) => text,
            Err(error) => {
                self.push_toast(
                    ToastKind::Error,
                    format!("Could not read {} before saving: {error}", note),
                    cx,
                );
                return false;
            }
        };
        if disk_mtime != expected_mtime {
            if let Some(TabItem::Note(tab)) = self
                .open_tabs
                .iter_mut()
                .find(|tab| matches!(tab, TabItem::Note(nt) if &nt.note == note))
            {
                tab.conflict = Some(ConflictState {
                    disk_text: disk_text.clone(),
                });
            }
            self.modal = Some(ModalKind::ExternalConflict {
                note: note.clone(),
                disk_text,
                local_text: text,
            });
            cx.notify();
            return false;
        }
        if disk_text != text {
            if let Err(error) = history
                .capture_before_write(note, &disk_text)
                .and_then(|_| atomic_write(&path, &text))
            {
                self.push_toast(
                    ToastKind::Error,
                    format!("Could not save {}: {error}", note),
                    cx,
                );
                return false;
            }
        }
        if let Some(runtime) = &mut self.runtime {
            runtime.index.update(note.clone(), &text);
            runtime.developer.update_note(note.clone(), &text);
        }
        if let Some(TabItem::Note(tab)) = self
            .open_tabs
            .iter_mut()
            .find(|tab| matches!(tab, TabItem::Note(nt) if &nt.note == note))
        {
            tab.disk_mtime = modified_time(&path);
            tab.conflict = None;
            tab.last_edit_at = None;
        }
        editor.update(cx, |editor, _| editor.mark_saved());
        cx.notify();
        true
    }

    fn resolve_external_conflict(
        &mut self,
        note: NoteId,
        expected_disk_text: String,
        local_text: String,
        keep_local: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(runtime) = &self.runtime else {
            return;
        };
        let path = runtime.workspace.note_path(&note);
        let current_disk = match read_note(&path) {
            Ok(text) => text,
            Err(error) => {
                self.push_toast(
                    ToastKind::Error,
                    format!("Could not read changed note: {error}"),
                    cx,
                );
                return;
            }
        };
        if current_disk != expected_disk_text {
            if let Some(TabItem::Note(tab)) = self
                .open_tabs
                .iter_mut()
                .find(|tab| matches!(tab, TabItem::Note(open) if open.note == note))
            {
                tab.conflict = Some(ConflictState {
                    disk_text: current_disk.clone(),
                });
            }
            self.modal = Some(ModalKind::ExternalConflict {
                note,
                disk_text: current_disk,
                local_text,
            });
            self.push_toast(
                ToastKind::Info,
                "The file changed again. Review the latest copy before resolving.",
                cx,
            );
            cx.notify();
            return;
        }

        let resulting_text = if keep_local {
            if let Some(runtime) = &self.runtime {
                if let Err(error) = runtime
                    .history
                    .capture_before_write(&note, &current_disk)
                    .and_then(|_| atomic_write(&path, &local_text))
                {
                    self.push_toast(
                        ToastKind::Error,
                        format!("Could not keep the local version: {error}"),
                        cx,
                    );
                    return;
                }
            }
            local_text
        } else {
            current_disk
        };

        if let Some(runtime) = &mut self.runtime {
            runtime.index.update(note.clone(), &resulting_text);
            runtime.developer.update_note(note.clone(), &resulting_text);
        }
        if let Some(TabItem::Note(tab)) = self
            .open_tabs
            .iter_mut()
            .find(|tab| matches!(tab, TabItem::Note(open) if open.note == note))
        {
            if let Some(editor) = &tab.editor {
                editor.update(cx, |editor, _| {
                    editor.reload(resulting_text);
                    editor.mark_saved();
                });
            }
            tab.disk_mtime = modified_time(&path);
            tab.conflict = None;
            tab.last_edit_at = None;
        }
        self.dismiss_modal(window, cx);
        self.push_toast(
            ToastKind::Success,
            if keep_local {
                "Kept your version"
            } else {
                "Loaded the external version"
            },
            cx,
        );
        cx.notify();
    }

    pub fn open_workspace_action(
        &mut self,
        _: &OpenWorkspace,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.prompt_open_workspace(window, cx);
    }

    pub fn create_workspace_action(
        &mut self,
        _: &CreateWorkspace,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.prompt_create_workspace(window, cx);
    }

    pub fn refresh_workspace(
        &mut self,
        _: &RefreshWorkspace,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.refresh_workspace_sync(cx);
        self.push_toast(ToastKind::Info, "Workspace refreshed", cx);
    }

    pub fn open_new_note_modal(
        &mut self,
        _: &NewNote,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.runtime.is_none() {
            self.push_toast(ToastKind::Info, "Open a workspace first", cx);
            return;
        }
        let parent = self.selected_parent_folder();
        self.open_text_modal(
            ModalKind::NewNote { parent },
            "Note title...",
            "",
            false,
            window,
            cx,
        );
    }

    pub fn open_new_folder_modal(
        &mut self,
        _: &NewFolder,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.runtime.is_none() {
            self.push_toast(ToastKind::Info, "Open a workspace first", cx);
            return;
        }
        let parent = self.selected_parent_folder();
        self.open_text_modal(
            ModalKind::NewFolder { parent },
            "Folder name...",
            "",
            false,
            window,
            cx,
        );
    }

    pub fn open_rename_selected_modal(
        &mut self,
        _: &RenameSelected,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(relative) = self.selected_entry.clone() else {
            return;
        };
        let current_name = relative
            .file_stem()
            .or_else(|| relative.file_name())
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.open_text_modal(
            ModalKind::RenameEntry {
                relative,
                current_name: current_name.clone(),
            },
            "New name...",
            &current_name,
            true,
            window,
            cx,
        );
    }

    pub fn open_delete_selected_modal(
        &mut self,
        _: &DeleteSelected,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(relative) = self.selected_entry.clone() else {
            return;
        };
        let is_folder = self
            .runtime
            .as_ref()
            .and_then(|rt| rt.workspace.tree().find(&relative))
            .is_some_and(|node| node.is_folder());
        self.modal = Some(ModalKind::DeleteConfirm {
            relative,
            is_folder,
        });
        self.modal_field = None;
        cx.notify();
    }

    pub fn close_active_tab(&mut self, _: &CloseTab, _window: &mut Window, cx: &mut Context<Self>) {
        if let Some(key) = self.active_tab.clone() {
            self.close_tab_by_key(&key, cx);
        }
    }

    pub fn next_tab(&mut self, _: &NextTab, _window: &mut Window, cx: &mut Context<Self>) {
        if self.open_tabs.len() <= 1 {
            return;
        }
        if let Some(active) = &self.active_tab
            && let Some(idx) = self.open_tabs.iter().position(|t| &t.key() == active)
        {
            let next = (idx + 1) % self.open_tabs.len();
            self.active_tab = Some(self.open_tabs[next].key());
            self.save_session_state();
            cx.notify();
        }
    }

    pub fn prev_tab(&mut self, _: &PrevTab, _window: &mut Window, cx: &mut Context<Self>) {
        if self.open_tabs.len() <= 1 {
            return;
        }
        if let Some(active) = &self.active_tab
            && let Some(idx) = self.open_tabs.iter().position(|t| &t.key() == active)
        {
            let prev = if idx == 0 {
                self.open_tabs.len() - 1
            } else {
                idx - 1
            };
            self.active_tab = Some(self.open_tabs[prev].key());
            self.save_session_state();
            cx.notify();
        }
    }

    pub fn navigate_back(&mut self, _: &NavigateBack, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(note) = self.history.back() {
            self.open_note(note, false, window, cx);
        }
    }

    pub fn navigate_forward(
        &mut self,
        _: &NavigateForward,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(note) = self.history.forward() {
            self.open_note(note, false, window, cx);
        }
    }

    pub fn toggle_sidebar(
        &mut self,
        _: &ToggleSidebar,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.sidebar_open = !self.sidebar_open;
        cx.notify();
    }

    pub fn toggle_backlinks(
        &mut self,
        _: &ToggleBacklinks,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.backlinks_open = !self.backlinks_open;
        self.save_session_state();
        cx.notify();
    }

    pub fn toggle_graph(&mut self, _: &ToggleGraph, _window: &mut Window, cx: &mut Context<Self>) {
        self.graph_open = !self.graph_open;
        if self.graph_open {
            self.start_graph_animation(cx);
        }
        self.save_session_state();
        cx.notify();
    }

    fn start_graph_animation(&mut self, cx: &mut Context<Self>) {
        if self.graph_animation_running || !self.graph_open || !self.graph_motion {
            return;
        }
        self.graph_animation_running = true;
        cx.spawn(async move |weak, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(33))
                    .await;
                let keep_running = weak
                    .update(cx, |this, cx| {
                        if !this.graph_open || !this.graph_motion {
                            this.graph_animation_running = false;
                            return false;
                        }
                        if this.graph_window_active {
                            let frame_step = if this
                                .graph_cache
                                .as_ref()
                                .is_some_and(|graph| graph.nodes.len() > 120)
                            {
                                2
                            } else {
                                1
                            };
                            this.graph_animation_frame = this.graph_animation_frame.wrapping_add(1);
                            if this.graph_animation_frame % frame_step == 0 {
                                this.graph_time += frame_step as f32 / 30.0;
                                cx.notify();
                            }
                        }
                        true
                    })
                    .unwrap_or(false);
                if !keep_running {
                    break;
                }
            }
        })
        .detach();
    }

    fn save_graph_preferences(&self) {
        let mut persisted = self.persisted.lock().unwrap();
        persisted.graph_motion = self.graph_motion;
        persisted.graph_sound = self.graph_sound_enabled;
        let _ = persisted.save();
    }

    fn toggle_graph_motion(&mut self, cx: &mut Context<Self>) {
        self.graph_motion = !self.graph_motion;
        self.save_graph_preferences();
        if self.graph_motion {
            self.start_graph_animation(cx);
        }
        cx.notify();
    }

    fn toggle_graph_sound(&mut self, cx: &mut Context<Self>) {
        let enabled = !self.graph_sound_enabled;
        if enabled && self.graph_sound.is_none() {
            self.graph_sound = GraphSound::new();
        }
        if enabled && self.graph_sound.is_none() {
            self.push_toast(
                ToastKind::Info,
                "Audio output is unavailable on this device",
                cx,
            );
            return;
        }
        self.graph_sound_enabled = enabled;
        if let Some(sound) = &mut self.graph_sound {
            sound.set_enabled(enabled);
            if enabled {
                sound.toggle_tone();
            }
        }
        self.save_graph_preferences();
        cx.notify();
    }

    fn trace_graph_note(&mut self, note: &NoteId, x: f32) {
        if !self.graph_sound_enabled {
            return;
        }
        let now = Instant::now();
        if self
            .graph_last_sound_at
            .is_some_and(|last| now.duration_since(last) < Duration::from_millis(170))
        {
            return;
        }
        self.graph_last_sound_at = Some(now);
        let hash = note
            .as_path()
            .to_string_lossy()
            .bytes()
            .fold(2_166_136_261_u32, |hash, byte| {
                hash.wrapping_mul(16_777_619) ^ u32::from(byte)
            });
        if let Some(sound) = &self.graph_sound {
            sound.pluck((hash % 5) as u8, (x / 620.0 * 2.0 - 1.0).clamp(-1.0, 1.0));
        }
    }

    pub fn set_theme(&mut self, _: &SetTheme, _window: &mut Window, cx: &mut Context<Self>) {
        // Cycle through themes on each invocation.
        let names: Vec<&str> = theme::ALL_THEMES.iter().map(|(name, _)| *name).collect();
        let current = self.theme_name();
        let next_index = names
            .iter()
            .position(|n| *n == current)
            .map(|i| (i + 1) % names.len())
            .unwrap_or(0);
        self.theme = theme::ALL_THEMES[next_index].1;
        self.save_session_state();
        cx.notify();
    }

    /// Returns the name of the currently active theme.
    pub fn theme_name(&self) -> &'static str {
        for (name, t) in theme::ALL_THEMES {
            if self.theme == t {
                return name;
            }
        }
        "Dark"
    }

    /// Handle file drop events from the OS (drag and drop files/folders onto the window).
    pub fn handle_file_drop(
        &mut self,
        event: &FileDropEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            FileDropEvent::Entered { paths, .. } => {
                self.drop_active = true;
                self.drop_paths = paths.paths().to_vec();
                cx.notify();
            }
            FileDropEvent::Pending { .. } => {
                self.drop_active = true;
                cx.notify();
            }
            FileDropEvent::Submit { .. } => {
                let paths = std::mem::take(&mut self.drop_paths);
                self.drop_active = false;
                cx.notify();
                if !paths.is_empty() {
                    self.plan_drop_import(paths, cx);
                }
            }
            FileDropEvent::Exited => {
                self.drop_active = false;
                self.drop_paths.clear();
                cx.notify();
            }
        }
    }

    /// Confirm a pre-planned drop import (user clicked Confirm in the dialog).
    pub fn confirm_drop_import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.execute_drop_import(window, cx);
        self.modal = None;
        cx.notify();
    }

    /// Cancel a pre-planned drop import (user clicked Cancel in the dialog).
    pub fn cancel_drop_import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.pending_drop_files.clear();
        self.pending_drop_skip_existing = 0;
        self.pending_drop_skip_non_md = 0;
        self.modal = None;
        cx.notify();
        let _ = window;
    }

    /// Confirm a drag-and-drop move (user clicked Confirm in the dialog).
    pub fn confirm_drag_move(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.execute_drag_move(window, cx);
        self.modal = None;
        cx.notify();
    }

    /// Cancel a drag-and-drop move (user clicked Cancel in the dialog).
    pub fn cancel_drag_move(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.pending_drag_source = None;
        self.pending_drag_target = None;
        self.modal = None;
        cx.notify();
        let _ = window;
    }

    /// Execute a pre-planned drag move (called after user confirms).
    fn execute_drag_move(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let source = match self.pending_drag_source.take() {
            Some(s) => s,
            None => return,
        };
        let target = match self.pending_drag_target.take() {
            Some(t) => t,
            None => return,
        };

        let Some(runtime) = &mut self.runtime else {
            return;
        };

        let root = runtime.workspace.root().to_path_buf();
        let result = move_entry(&root, &source, &target);

        match result {
            Ok(new_relative) => {
                // Refresh workspace index after the move.
                if let Ok(ws) = runtime.workspace.refresh() {
                    runtime.workspace = ws;
                }
                self.refresh_workspace_sync(cx);
                self.push_toast(
                    ToastKind::Success,
                    format!("Moved {} to {}", source.display(), target.display()),
                    cx,
                );
                // Re-select the moved item at its new path.
                self.selected_entry = Some(new_relative);
            }
            Err(error) => {
                self.push_toast(ToastKind::Error, format!("Could not move: {error}"), cx);
            }
        }

        let _ = window;
    }

    /// Collect markdown files from dropped paths and plan the import.
    fn plan_drop_import(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        let Some(runtime) = &self.runtime else {
            self.push_toast(
                ToastKind::Info,
                "Open a workspace first before dropping files",
                cx,
            );
            return;
        };

        let root = runtime.workspace.root().to_path_buf();
        let mut files_to_import: Vec<(PathBuf, PathBuf, NoteId)> = Vec::new();
        let mut skip_existing = 0usize;
        let mut skip_non_md = 0usize;

        for path in &paths {
            if path.is_dir() {
                self.collect_markdown_files_recursive(
                    path,
                    path,
                    &root,
                    &mut files_to_import,
                    &mut skip_existing,
                );
            } else {
                let is_markdown = matches!(
                    path.extension().and_then(|e| e.to_str()),
                    Some("md" | "markdown" | "mdown" | "mkd")
                );
                if !is_markdown {
                    skip_non_md += 1;
                    continue;
                }
                let Ok(relative) = path.strip_prefix(&root) else {
                    skip_non_md += 1;
                    continue;
                };
                let note_id = match NoteId::parse(relative.to_string_lossy().as_ref()) {
                    Some(id) => id,
                    None => {
                        skip_non_md += 1;
                        continue;
                    }
                };
                let target_path = root.join(relative);
                if target_path.exists() {
                    skip_existing += 1;
                    continue;
                }
                files_to_import.push((path.clone(), relative.to_path_buf(), note_id));
            }
        }

        self.pending_drop_files = files_to_import;
        self.pending_drop_skip_existing = skip_existing;
        self.pending_drop_skip_non_md = skip_non_md;

        if self.pending_drop_files.is_empty() {
            if skip_existing > 0 || skip_non_md > 0 {
                self.push_toast(
                    ToastKind::Info,
                    format!(
                        "No new notes to import ({skip_existing} already existed, {skip_non_md} non-Markdown skipped)",
                    ),
                    cx,
                );
            } else {
                self.push_toast(
                    ToastKind::Info,
                    "No Markdown notes found in the dropped items",
                    cx,
                );
            }
            return;
        }

        self.modal = Some(ModalKind::ConfirmDropImport {
            to_import: self.pending_drop_files.len(),
            skip_existing,
            skip_non_md,
        });
        cx.notify();
    }

    /// Recursively collect markdown files from a directory.
    /// Files get target paths relative to the dropped folder root (folder name is not preserved).
    fn collect_markdown_files_recursive(
        &self,
        dir: &Path,
        folder_root: &Path,
        workspace_root: &Path,
        files_to_import: &mut Vec<(PathBuf, PathBuf, NoteId)>,
        skip_existing: &mut usize,
    ) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let entry_path = entry.path();
            if entry_path.is_dir() {
                self.collect_markdown_files_recursive(
                    &entry_path,
                    folder_root,
                    workspace_root,
                    files_to_import,
                    skip_existing,
                );
            } else {
                let is_markdown = matches!(
                    entry_path.extension().and_then(|e| e.to_str()),
                    Some("md" | "markdown" | "mdown" | "mkd")
                );
                if !is_markdown {
                    continue;
                }
                let Ok(relative) = entry_path
                    .strip_prefix(folder_root)
                    .map(|r| r.to_path_buf())
                else {
                    continue;
                };
                let note_id = match NoteId::parse(&relative) {
                    Some(id) => id,
                    None => continue,
                };
                let target_path = workspace_root.join(&relative);
                if target_path.exists() {
                    *skip_existing += 1;
                    continue;
                }
                files_to_import.push((entry_path, relative, note_id));
            }
        }
    }

    /// Execute a pre-planned drop import (called after user confirms).
    fn execute_drop_import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let files = std::mem::take(&mut self.pending_drop_files);
        let skip_existing = self.pending_drop_skip_existing;
        let skip_non_md = self.pending_drop_skip_non_md;
        self.pending_drop_skip_existing = 0;
        self.pending_drop_skip_non_md = 0;

        let root = match &self.runtime {
            Some(runtime) => runtime.workspace.root().to_path_buf(),
            None => return,
        };
        let mut imported = 0usize;
        let mut failed = 0usize;

        if let Some(runtime) = &mut self.runtime {
            for (source, target_relative, note_id) in files {
                let contents = match std::fs::read_to_string(&source) {
                    Ok(c) => c,
                    Err(_) => {
                        failed += 1;
                        continue;
                    }
                };

                if create_note_with_contents(
                    &root,
                    target_relative.parent().unwrap_or(Path::new("")),
                    target_relative
                        .file_name()
                        .unwrap()
                        .to_string_lossy()
                        .as_ref(),
                    &contents,
                )
                .is_err()
                {
                    failed += 1;
                    continue;
                }

                runtime.index.add(note_id.clone(), &contents);
                imported += 1;
            }
        }

        self.refresh_workspace_sync(cx);

        if imported > 0 {
            self.push_toast(
                ToastKind::Success,
                format!(
                    "Imported {imported} note{}",
                    if imported == 1 { "" } else { "s" }
                ),
                cx,
            );
        }
        if failed > 0 {
            self.push_toast(
                ToastKind::Error,
                format!(
                    "Failed to import {failed} file{}",
                    if failed == 1 { "" } else { "s" }
                ),
                cx,
            );
        }
        if skip_existing > 0 {
            self.push_toast(
                ToastKind::Info,
                format!(
                    "Skipped {skip_existing} note{} already in workspace",
                    if skip_existing == 1 { "" } else { "s" }
                ),
                cx,
            );
        }
        if skip_non_md > 0 {
            self.push_toast(
                ToastKind::Info,
                format!(
                    "Skipped {skip_non_md} non-Markdown file{}",
                    if skip_non_md == 1 { "" } else { "s" }
                ),
                cx,
            );
        }

        let _ = window;
    }

    /// Render a semi-transparent overlay shown while files are being dragged over the window.
    fn render_drop_overlay(&self, _cx: &mut Context<Self>) -> impl IntoElement {
        let hint = if self.drop_paths.is_empty() {
            "Drop files here".to_string()
        } else {
            let md_count = self
                .drop_paths
                .iter()
                .filter(|p| {
                    matches!(
                        p.extension().and_then(|e| e.to_str()),
                        Some("md" | "markdown" | "mdown" | "mkd")
                    )
                })
                .count();
            format!(
                "Drop {} note{} to import",
                md_count,
                if md_count == 1 { "" } else { "s" }
            )
        };

        div()
            .size_full()
            .bg(self.theme.backdrop)
            .flex()
            .items_center()
            .justify_center()
            .absolute()
            .inset_0()
            .child(
                div()
                    .bg(self.theme.surface)
                    .border_1()
                    .border_color(self.theme.border_strong)
                    .rounded(px(12.0))
                    .p(px(24.0))
                    .text_center()
                    .child(
                        div()
                            .text_base()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(self.theme.fg)
                            .child(hint),
                    )
                    .when(!self.drop_paths.is_empty(), |el| {
                        el.child(
                            div()
                                .mt(px(8.0))
                                .text_sm()
                                .text_color(self.theme.muted)
                                .child(
                                    self.drop_paths
                                        .iter()
                                        .map(|p| {
                                            p.file_name()
                                                .unwrap_or_default()
                                                .to_string_lossy()
                                                .to_string()
                                        })
                                        .collect::<Vec<_>>()
                                        .join(", "),
                                ),
                        )
                    }),
            )
            .into_any_element()
    }

    pub fn toggle_reading(
        &mut self,
        _: &ToggleReading,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(tab) = self.active_tab_item_mut()
            && let Some(note_tab) = tab.note_mut()
        {
            note_tab.reading = !note_tab.reading;
            self.save_session_state();
            self.focus_active_editor(window, cx);
            cx.notify();
        }
    }

    pub fn open_daily_note(&mut self, _: &DailyNote, window: &mut Window, cx: &mut Context<Self>) {
        let Some(runtime) = &self.runtime else {
            return;
        };
        let root = runtime.workspace.root().to_path_buf();
        let date = local_date_string();
        let note =
            NoteId::parse(format!("Daily/{date}.md")).expect("generated daily note path is valid");
        if !note.to_absolute(&root).exists() {
            if !root.join("Daily").is_dir() {
                if let Err(error) = create_folder(&root, Path::new(""), "Daily") {
                    self.push_toast(
                        ToastKind::Error,
                        format!("Could not create Daily folder: {error}"),
                        cx,
                    );
                    return;
                }
            }
            if let Err(error) = create_note_with_contents(&root, Path::new("Daily"), &date, "") {
                self.push_toast(
                    ToastKind::Error,
                    format!("Could not create daily note: {error}"),
                    cx,
                );
                return;
            }
            self.refresh_workspace_sync(cx);
        }
        self.open_note(note, true, window, cx);
    }

    pub fn show_command_palette(
        &mut self,
        _: &CommandPalette,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.modal = Some(ModalKind::CommandPalette);
        self.modal_field = None;
        cx.notify();
    }

    pub fn open_quick_capture(
        &mut self,
        _: &QuickCapture,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.runtime.is_none() {
            self.push_toast(
                ToastKind::Info,
                "Open a workspace before capturing notes",
                cx,
            );
            return;
        }
        self.open_text_modal(
            ModalKind::QuickCapture,
            "Capture a thought or link...",
            "",
            false,
            window,
            cx,
        );
    }

    pub fn open_developer_workspace(
        &mut self,
        _: &OpenDeveloperWorkspace,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(root) = self
            .runtime
            .as_ref()
            .map(|runtime| runtime.workspace.root().to_path_buf())
        else {
            self.push_toast(ToastKind::Info, "Open a workspace first", cx);
            return;
        };
        let expected_root = root.clone();
        self.modal = Some(ModalKind::DeveloperWorkspace);
        cx.notify();
        cx.spawn(async move |weak, cx| {
            let repository = cx
                .background_executor()
                .spawn(async move { RepositoryState::inspect(&root) })
                .await;
            let _ = weak.update(cx, |this, cx| {
                if let Some(runtime) = &mut this.runtime
                    && runtime.workspace.root() == expected_root
                {
                    runtime.developer.repository = repository;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn open_code_capture(
        &mut self,
        _: &CaptureCodeRange,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(runtime) = &self.runtime else {
            self.push_toast(
                ToastKind::Info,
                "Open a Git workspace before capturing code",
                cx,
            );
            return;
        };
        if !matches!(runtime.developer.repository, RepositoryState::Ready(_)) {
            self.push_toast(
                ToastKind::Info,
                "Developer Workspace needs a Git repository",
                cx,
            );
            return;
        }
        self.open_text_modal(
            ModalKind::CodeCapture,
            "src/module.rs#L12-L28",
            "",
            false,
            window,
            cx,
        );
    }

    fn capture_code_range(&mut self, value: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(location) = CodeLocation::parse(value) else {
            self.push_toast(
                ToastKind::Error,
                "Use a repository path such as src/main.rs#L12-L28",
                cx,
            );
            return;
        };
        let Some((root, repository)) =
            self.runtime
                .as_ref()
                .and_then(|runtime| match &runtime.developer.repository {
                    RepositoryState::Ready(repository) => {
                        Some((runtime.workspace.root().to_path_buf(), repository.clone()))
                    }
                    _ => None,
                })
        else {
            self.push_toast(
                ToastKind::Error,
                "Developer Workspace needs a Git repository",
                cx,
            );
            return;
        };
        let snippet = match read_code_location(&repository, &location) {
            Ok(snippet) => snippet,
            Err(error) => {
                self.push_toast(
                    ToastKind::Error,
                    format!("Could not capture code: {error}"),
                    cx,
                );
                return;
            }
        };
        let folder = root.join("Code Captures");
        let language = code_fence_language(location.path.as_str());
        let contents = format!(
            "# Code capture\n\n{}\n\n```{language}\n{snippet}\n```\n",
            location.wikilink(),
        );
        let result = std::fs::create_dir_all(&folder)
            .map_err(anyhow::Error::from)
            .and_then(|_| {
                create_note_with_contents(
                    &root,
                    Path::new("Code Captures"),
                    "Code Capture",
                    &contents,
                )
            });
        match result {
            Ok(note) => {
                if let Some(runtime) = &mut self.runtime {
                    runtime.index.add(note.clone(), &contents);
                    runtime.developer.update_note(note.clone(), &contents);
                    if let Ok(workspace) = runtime.workspace.refresh() {
                        runtime.workspace = workspace;
                    }
                }
                self.dismiss_modal(window, cx);
                self.open_note(note, true, window, cx);
                self.push_toast(ToastKind::Success, format!("Captured {location}"), cx);
            }
            Err(error) => self.push_toast(
                ToastKind::Error,
                format!("Could not create code capture: {error}"),
                cx,
            ),
        }
    }

    pub fn open_vault_health(
        &mut self,
        _: &OpenVaultHealth,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(runtime) = &self.runtime else {
            return;
        };
        let workspace = runtime.workspace.clone();
        let links = runtime.index.links().clone();
        let root = workspace.root().to_path_buf();
        let expected_root = root.clone();
        self.vault_health_report = None;
        self.modal = Some(ModalKind::VaultHealth);
        cx.notify();
        cx.spawn(async move |weak, cx| {
            let report = cx
                .background_executor()
                .spawn(async move {
                    let (notes, _) = workspace.read_all_notes();
                    analyze_vault(&root, &notes, &links)
                })
                .await;
            let _ = weak.update(cx, |this, cx| {
                if this
                    .runtime
                    .as_ref()
                    .is_some_and(|runtime| runtime.workspace.root() == expected_root)
                {
                    this.vault_health_report = Some(report);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn open_project_board(
        &mut self,
        _: &OpenProjectBoard,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(runtime) = &self.runtime else {
            return;
        };
        let workspace = runtime.workspace.clone();
        let root = workspace.root().to_path_buf();
        let view = self.project_view.clone();
        self.project_board = None;
        self.modal = Some(ModalKind::ProjectBoard);
        cx.notify();
        cx.spawn(async move |weak, cx| {
            let board = cx
                .background_executor()
                .spawn(async move {
                    let (notes, _) = workspace.read_all_notes();
                    build_board(&notes, &view)
                })
                .await;
            let _ = weak.update(cx, |this, cx| {
                if this
                    .runtime
                    .as_ref()
                    .is_some_and(|runtime| runtime.workspace.root() == root)
                {
                    this.project_board = Some(board);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn open_note_history(
        &mut self,
        _: &OpenHistory,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(note) = self.active_note().cloned() else {
            return;
        };
        let Some(runtime) = &self.runtime else {
            return;
        };
        match runtime.history.list(&note) {
            Ok(snapshots) => {
                self.modal = Some(ModalKind::History { note, snapshots });
                cx.notify();
            }
            Err(error) => self.push_toast(
                ToastKind::Error,
                format!("Could not read note history: {error}"),
                cx,
            ),
        }
    }

    fn preview_snapshot(&mut self, note: NoteId, snapshot: SnapshotInfo, cx: &mut Context<Self>) {
        let Some(runtime) = &self.runtime else {
            return;
        };
        let path = runtime.workspace.note_path(&note);
        let expected_current = match read_note(&path) {
            Ok(contents) => contents,
            Err(error) => {
                self.push_toast(
                    ToastKind::Error,
                    format!("Could not read current note: {error}"),
                    cx,
                );
                return;
            }
        };
        match runtime.history.read(&snapshot) {
            Ok(contents) => {
                self.modal = Some(ModalKind::HistoryPreview {
                    note,
                    snapshot,
                    contents,
                    expected_current,
                });
                cx.notify();
            }
            Err(error) => self.push_toast(
                ToastKind::Error,
                format!("Could not read snapshot: {error}"),
                cx,
            ),
        }
    }

    fn restore_snapshot(
        &mut self,
        note: NoteId,
        snapshot: SnapshotInfo,
        contents: String,
        expected_current: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(runtime) = &self.runtime else {
            return;
        };
        let path = runtime.workspace.note_path(&note);
        let current = match read_note(&path) {
            Ok(current) => current,
            Err(error) => {
                self.push_toast(
                    ToastKind::Error,
                    format!("Could not read current note: {error}"),
                    cx,
                );
                return;
            }
        };
        if current != expected_current {
            self.push_toast(
                ToastKind::Error,
                "The note changed after this version was opened. Review it again before restoring.",
                cx,
            );
            return;
        }
        let result = runtime
            .history
            .capture_before_write(&note, &current)
            .and_then(|_| atomic_write(&path, &contents));
        if let Err(error) = result {
            self.push_toast(
                ToastKind::Error,
                format!("Could not restore version: {error}"),
                cx,
            );
            return;
        }
        if let Some(runtime) = &mut self.runtime {
            runtime.index.update(note.clone(), &contents);
            runtime.developer.update_note(note.clone(), &contents);
        }
        if let Some(TabItem::Note(tab)) = self
            .open_tabs
            .iter_mut()
            .find(|tab| matches!(tab, TabItem::Note(open) if open.note == note))
        {
            if let Some(editor) = &tab.editor {
                editor.update(cx, |editor, _| {
                    editor.reload(contents);
                    editor.mark_saved();
                });
            }
            tab.disk_mtime = modified_time(&path);
            tab.conflict = None;
        }
        self.dismiss_modal(window, cx);
        self.push_toast(
            ToastKind::Success,
            format!("Restored {} from history", snapshot.note.title()),
            cx,
        );
        cx.notify();
    }

    pub fn open_template_picker(
        &mut self,
        _: &OpenTemplatePicker,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.modal = Some(ModalKind::TemplatePicker);
        cx.notify();
    }

    fn create_from_template(
        &mut self,
        template: LoadedTemplate,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let parent = self.selected_parent_folder();
        let Some(runtime) = &mut self.runtime else {
            return;
        };
        let root = runtime.workspace.root().to_path_buf();
        match create_note_with_contents(&root, &parent, &template.name, &template.contents) {
            Ok(note) => {
                runtime.index.add(note.clone(), &template.contents);
                runtime
                    .developer
                    .update_note(note.clone(), &template.contents);
                if let Ok(workspace) = runtime.workspace.refresh() {
                    runtime.workspace = workspace;
                }
                self.dismiss_modal(window, cx);
                self.open_note(note, true, window, cx);
                self.push_toast(
                    ToastKind::Success,
                    format!("Created from {}", template.name),
                    cx,
                );
            }
            Err(error) => self.push_toast(
                ToastKind::Error,
                format!("Could not create note from template: {error}"),
                cx,
            ),
        }
    }

    pub fn show_shortcuts(
        &mut self,
        _: &ShowShortcuts,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.modal = Some(ModalKind::ShortcutsHelp);
        self.modal_field = None;
        cx.notify();
    }

    pub fn dismiss_overlay_action(
        &mut self,
        _: &DismissOverlay,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.modal.is_some() {
            self.dismiss_modal(window, cx);
        }
    }

    /// Split the editor area vertically.
    pub fn split_vertical_action(
        &mut self,
        _: &crate::app::actions::SplitVertical,
        _window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(active) = self.active_tab.clone() {
            self.split_active = true;
            self.split_vertical = true;
            self.split_primary = Some(active);
            self.split_secondary = None;
            cx.notify();
        }
    }

    /// Split the editor area horizontally.
    pub fn split_horizontal_action(
        &mut self,
        _: &crate::app::actions::SplitHorizontal,
        _window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(active) = self.active_tab.clone() {
            self.split_active = true;
            self.split_vertical = false;
            self.split_primary = Some(active);
            self.split_secondary = None;
            cx.notify();
        }
    }

    /// Remove the split.
    pub fn unsplit_action(
        &mut self,
        _: &crate::app::actions::Unsplit,
        _window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        self.split_active = false;
        self.split_secondary = None;
        cx.notify();
    }

    /// Focus the primary pane.
    pub fn focus_primary_action(
        &mut self,
        _: &crate::app::actions::FocusPrimary,
        _window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(key) = &self.split_primary {
            self.active_tab = Some(key.clone());
            cx.notify();
        }
    }

    /// Focus the secondary pane.
    pub fn focus_secondary_action(
        &mut self,
        _: &crate::app::actions::FocusSecondary,
        _window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(key) = &self.split_secondary {
            self.active_tab = Some(key.clone());
            cx.notify();
        }
    }
}

impl Render for NodusRoot {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.graph_window_active = window.is_window_active();
        if self.focus_editor_requested {
            self.focus_editor_requested = false;
            self.focus_active_editor(window, cx);
        }
        div()
            .size_full()
            .bg(self.theme.bg)
            .text_color(self.theme.fg)
            .key_context("NodusRoot")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::open_workspace_action))
            .on_action(cx.listener(Self::create_workspace_action))
            .on_action(cx.listener(Self::refresh_workspace))
            .on_action(cx.listener(Self::open_new_note_modal))
            .on_action(cx.listener(Self::open_quick_switcher))
            .on_action(cx.listener(Self::open_search_panel))
            .on_action(cx.listener(Self::open_quick_capture))
            .on_action(cx.listener(Self::open_vault_health))
            .on_action(cx.listener(Self::open_project_board))
            .on_action(cx.listener(Self::open_note_history))
            .on_action(cx.listener(Self::open_template_picker))
            .on_action(cx.listener(Self::open_developer_workspace))
            .on_action(cx.listener(Self::open_code_capture))
            .on_action(cx.listener(Self::open_daily_note))
            .on_action(cx.listener(Self::show_command_palette))
            .on_action(cx.listener(Self::split_vertical_action))
            .on_action(cx.listener(Self::split_horizontal_action))
            .on_action(cx.listener(Self::unsplit_action))
            .on_action(cx.listener(Self::focus_primary_action))
            .on_action(cx.listener(Self::focus_secondary_action))
            .on_action(cx.listener(Self::open_new_folder_modal))
            .on_action(cx.listener(Self::open_rename_selected_modal))
            .on_action(cx.listener(Self::open_delete_selected_modal))
            .on_action(cx.listener(Self::close_active_tab))
            .on_action(cx.listener(Self::next_tab))
            .on_action(cx.listener(Self::prev_tab))
            .on_action(cx.listener(Self::navigate_back))
            .on_action(cx.listener(Self::navigate_forward))
            .on_action(cx.listener(Self::toggle_sidebar))
            .on_action(cx.listener(Self::toggle_backlinks))
            .on_action(cx.listener(Self::toggle_graph))
            .on_action(cx.listener(Self::set_theme))
            .on_action(cx.listener(Self::toggle_reading))
            .on_action(cx.listener(Self::save_active_note))
            .on_action(cx.listener(Self::sync_vault))
            .on_action(cx.listener(Self::show_shortcuts))
            .on_action(cx.listener(Self::dismiss_overlay_action))
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, cx| {
                if this.resizing_sidebar {
                    this.sidebar_width = f32::from(ev.position.x).clamp(180.0, 480.0);
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _: &MouseUpEvent, _, _| {
                    if this.resizing_sidebar {
                        this.resizing_sidebar = false;
                        this.save_session_state();
                    }
                }),
            )
            .on_drop(cx.listener(Self::handle_file_drop))
            .relative()
            .flex()
            .flex_col()
            .child(self.render_header(cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .child(render_sidebar(self, window, cx))
                    .child(self.render_main_area(cx)),
            )
            .child(self.render_status_bar(cx))
            .when_some(self.modal.clone(), |el, modal| {
                el.child(self.render_modal(modal, cx))
            })
            .when(!self.toasts.is_empty(), |el| el.child(self.render_toasts()))
            .when(self.drop_active, |el| {
                el.child(self.render_drop_overlay(cx))
            })
    }
}

impl NodusRoot {
    fn render_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let ws_name: SharedString = self
            .runtime
            .as_ref()
            .map(|r| r.workspace.name().to_string())
            .unwrap_or_else(|| "Open Workspace".to_string())
            .into();

        let active_title: SharedString = self
            .active_tab_item()
            .map(|t| match t {
                TabItem::Note(nt) => nt.note.to_string(),
                TabItem::Image(im) => im.relative.display().to_string(),
            })
            .unwrap_or_default()
            .into();

        let is_reading = self
            .active_tab_item()
            .and_then(|t| t.note())
            .is_some_and(|n| n.reading);
        let editor_mode = self
            .active_tab_item()
            .and_then(|t| t.note())
            .map(|note| note.editor_mode)
            .unwrap_or_default();
        let mode_button = |id: &'static str, label: &'static str, mode: EditorMode| {
            let active = editor_mode == mode && !is_reading;
            div()
                .id(id)
                .px(px(8.0))
                .py(px(5.0))
                .rounded(px(5.0))
                .bg(if active {
                    self.theme.accent_soft
                } else {
                    self.theme.surface_2
                })
                .border_1()
                .border_color(if active {
                    self.theme.accent_dim
                } else {
                    self.theme.border
                })
                .text_xs()
                .text_color(if active {
                    self.theme.accent
                } else {
                    self.theme.muted
                })
                .cursor_pointer()
                .hover(|s| s.bg(self.theme.surface_hover))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.set_editor_mode(mode, window, cx);
                }))
                .child(label)
        };

        div()
            .h(px(theme::HEADER_HEIGHT))
            .px(px(10.0))
            .bg(self.theme.surface)
            .border_b_1()
            .border_color(self.theme.border)
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        icon_button("hdr-sidebar", "sidebar", self.sidebar_open, self.theme)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.toggle_sidebar(&ToggleSidebar, window, cx);
                            })),
                    )
                    .child(
                        div()
                            .id("hdr-workspace-switcher")
                            .px(px(8.0))
                            .py(px(4.0))
                            .rounded(px(5.0))
                            .bg(self.theme.surface_2)
                            .border_1()
                            .border_color(self.theme.border)
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .cursor_pointer()
                            .hover(|s| s.bg(self.theme.surface_hover))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.modal = Some(ModalKind::WorkspaceSwitcher);
                                this.modal_field = None;
                                cx.notify();
                            }))
                            .child(icon("workspace", 13.0, self.theme.accent))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(self.theme.fg)
                                    .child(ws_name),
                            ),
                    )
                    .child(
                        icon_button(
                            "hdr-back",
                            "arrow-left",
                            self.history.can_back(),
                            self.theme,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.navigate_back(&NavigateBack, window, cx);
                        })),
                    )
                    .child(
                        icon_button(
                            "hdr-forward",
                            "arrow-right",
                            self.history.can_forward(),
                            self.theme,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.navigate_forward(&NavigateForward, window, cx);
                        })),
                    ),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(self.theme.muted)
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .child(active_title),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .when(self.active_note().is_some(), |el| {
                        el.child(mode_button(
                            "hdr-live-preview",
                            "Live Preview",
                            EditorMode::LivePreview,
                        ))
                        .child(mode_button("hdr-source", "Source", EditorMode::Source))
                        .child(
                            div()
                                .id("hdr-reading-toggle")
                                .px(px(8.0))
                                .py(px(5.0))
                                .rounded(px(5.0))
                                .bg(if is_reading {
                                    self.theme.accent_soft
                                } else {
                                    self.theme.surface_2
                                })
                                .border_1()
                                .border_color(if is_reading {
                                    self.theme.accent_dim
                                } else {
                                    self.theme.border
                                })
                                .flex()
                                .items_center()
                                .gap(px(5.0))
                                .text_xs()
                                .text_color(if is_reading {
                                    self.theme.accent
                                } else {
                                    self.theme.muted
                                })
                                .cursor_pointer()
                                .hover(|s| s.bg(self.theme.surface_hover))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.toggle_reading(&ToggleReading, window, cx);
                                }))
                                .child(icon(
                                    "book-open",
                                    13.0,
                                    if is_reading {
                                        self.theme.accent
                                    } else {
                                        self.theme.muted
                                    },
                                ))
                                .child("Reading"),
                        )
                    })
                    .child(
                        icon_button("hdr-backlinks", "link", self.backlinks_open, self.theme)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.toggle_backlinks(&ToggleBacklinks, window, cx);
                            })),
                    )
                    .child(
                        icon_button("hdr-graph", "network", self.graph_open, self.theme).on_click(
                            cx.listener(|this, _, window, cx| {
                                this.toggle_graph(&ToggleGraph, window, cx);
                            }),
                        ),
                    )
                    .child(
                        icon_button("hdr-theme", "palette", false, self.theme).on_click(
                            cx.listener(|this, _, window, cx| {
                                this.set_theme(&SetTheme, window, cx);
                            }),
                        ),
                    )
                    .child(
                        div()
                            .id("hdr-update")
                            .w(px(26.0))
                            .h(px(26.0))
                            .rounded(px(5.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(self.update_available.is_some(), |el| {
                                el.bg(self.theme.accent_soft)
                            })
                            .cursor_pointer()
                            .hover(|s| s.bg(self.theme.surface_hover))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.open_update(cx);
                            }))
                            .child(icon(
                                if self.checking_update {
                                    "refresh"
                                } else {
                                    "update"
                                },
                                14.0,
                                if self.update_available.is_some() {
                                    self.theme.accent
                                } else {
                                    self.theme.muted
                                },
                            )),
                    )
                    .child(icon_button("hdr-help", "help", false, self.theme).on_click(
                        cx.listener(|this, _, window, cx| {
                            this.show_shortcuts(&ShowShortcuts, window, cx);
                        }),
                    )),
            )
    }

    fn render_main_area(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .bg(self.theme.bg)
            .when(!self.open_tabs.is_empty(), |el| {
                el.child(self.render_tab_bar(cx))
            })
            .child(self.render_active_content(cx))
    }

    fn render_tab_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let active_key = self.active_tab.clone();
        div()
            .h(px(theme::TAB_BAR_HEIGHT))
            .w_full()
            .bg(theme::SURFACE)
            .border_b_1()
            .border_color(theme::BORDER)
            .flex()
            .items_center()
            .overflow_hidden()
            .children(self.open_tabs.iter().enumerate().map(|(idx, tab)| {
                let key = tab.key();
                let is_active = active_key.as_ref() == Some(&key);
                let is_dirty = tab.is_dirty(cx);
                let title: SharedString = tab.title().into();
                let close_key = key.clone();
                let select_key = key.clone();
                div()
                    .id(("tab-item", idx))
                    .h_full()
                    .px(px(12.0))
                    .border_r_1()
                    .border_color(theme::BORDER)
                    .bg(if is_active { theme::BG } else { theme::SURFACE })
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .cursor_pointer()
                    .hover(|s| if is_active { s } else { s.bg(theme::SURFACE_2) })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.active_tab = Some(select_key.clone());
                        if let Some(note) = select_key.note() {
                            this.selected_entry = Some(note.as_path().to_path_buf());
                            this.history.visit(note.clone());
                        }
                        this.save_session_state();
                        cx.notify();
                    }))
                    .when(is_dirty, |el| {
                        el.child(
                            div()
                                .w(px(6.0))
                                .h(px(6.0))
                                .rounded(px(3.0))
                                .bg(theme::ACCENT),
                        )
                    })
                    .child(
                        div()
                            .text_xs()
                            .text_color(if is_active { theme::FG } else { theme::MUTED })
                            .child(title),
                    )
                    .child(
                        div()
                            .id(("tab-close", idx))
                            .w(px(16.0))
                            .h(px(16.0))
                            .rounded(px(3.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .hover(|s| s.bg(theme::SURFACE_HOVER))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.close_tab_by_key(&close_key, cx);
                            }))
                            .child(icon("x", 11.0, theme::DIM)),
                    )
            }))
    }

    fn render_active_content(&mut self, cx: &mut Context<Self>) -> AnyElement {
        if self.runtime.is_none() {
            return self.render_welcome_screen(cx).into_any_element();
        }
        if self.graph_open {
            return self.render_graph_view(cx).into_any_element();
        }
        match self.active_tab_item() {
            Some(TabItem::Image(image_tab)) => div()
                .flex_1()
                .min_h_0()
                .p(px(24.0))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(12.0))
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::MUTED)
                        .child(image_tab.name.clone()),
                )
                .child(
                    img(image_tab.absolute.clone())
                        .max_w_full()
                        .max_h(px(620.0))
                        .rounded(px(6.0)),
                )
                .into_any_element(),
            Some(_) if self.split_active => self.render_split_content(cx),
            Some(TabItem::Note(note_tab)) => {
                let Some(editor) = note_tab.editor.as_ref() else {
                    return div().into_any_element();
                };
                let content = if note_tab.reading {
                    let editor = editor.read(cx);
                    // Reading renders at most 500 lines, so only copy the portion
                    // that can be displayed while building owned GPUI elements.
                    let text = editor
                        .text()
                        .lines()
                        .take(501)
                        .collect::<Vec<_>>()
                        .join("\n");
                    let root = self
                        .runtime
                        .as_ref()
                        .unwrap()
                        .workspace
                        .root()
                        .to_path_buf();
                    render_markdown_preview(&note_tab.note, &text, &root, cx).into_any_element()
                } else {
                    editor.clone().into_any_element()
                };
                let backlinks = self
                    .runtime
                    .as_ref()
                    .and_then(|rt| {
                        rt.index
                            .links()
                            .backlinks(&note_tab.note)
                            .first()
                            .map(|_| rt.index.links().backlinks(&note_tab.note).to_vec())
                    })
                    .unwrap_or_default();
                let show_backlinks = self.backlinks_open && !backlinks.is_empty();
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(content)
                    .when(show_backlinks, |el| {
                        el.child(render_backlinks_panel(&backlinks))
                    })
                    .into_any_element()
            }
            None => empty_state(
                "file-text",
                "Select or create a note",
                "Pick a note from the file explorer or press Ctrl+N to create a new Markdown note.",
                vec![
                    primary_button("empty-new-note", "New Note", self.theme)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open_new_note_modal(&NewNote, window, cx);
                        }))
                        .into_any_element(),
                ],
                self.theme,
            )
            .into_any_element(),
        }
    }

    fn render_graph_view(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let runtime = self.runtime.as_ref().expect("graph requires a workspace");
        let rev = runtime.index.links_revision();
        let active = self.active_note().cloned();
        let needs_rebuild = self.graph_cache.is_none()
            || self.graph_cache_revision != rev
            || self.graph_cache_local != self.graph_local
            || self.graph_cache_active != active;
        if needs_rebuild {
            let mut graph = Graph::build(runtime.index.links());
            if self.graph_local {
                if let Some(note) = &active {
                    graph = graph.local(note, self.graph_depth.clamp(1, 3));
                }
            }
            if graph.nodes.len() > 500 {
                graph.nodes.truncate(500);
                let visible: HashSet<_> =
                    graph.nodes.iter().map(|node| node.note.clone()).collect();
                graph.edges.retain(|edge| {
                    visible.contains(&edge.source) && visible.contains(&edge.target)
                });
            }
            let layout = crate::graph::layout(&graph, 620.0, 100);
            self.graph_cache = Some(graph);
            self.graph_cache_layout = Some(layout);
            self.graph_cache_revision = rev;
            self.graph_cache_local = self.graph_local;
            self.graph_cache_active = active.clone();
        }
        let graph = self.graph_cache.as_ref().unwrap();
        let positions = self.graph_cache_layout.as_ref().unwrap().positions.clone();
        if graph.nodes.is_empty() {
            return div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_sm()
                .text_color(theme::MUTED)
                .child("No linked notes yet. Add [[WikiLinks]] to see them in the graph.");
        }

        const GRAPH_SIZE: f32 = 620.0;
        let scale = self.graph_zoom.clamp(0.3, 4.0);
        let (pan_x, pan_y) = self.graph_pan;
        let hovered = self.graph_hovered.clone();
        let graph_time = self.graph_time;
        let motion = self.graph_motion;
        let mut animated_positions = HashMap::with_capacity(graph.nodes.len());
        for (idx, node) in graph.nodes.iter().enumerate() {
            let Some(pos) = positions.get(&node.note) else {
                continue;
            };
            let phase = idx as f32 * 1.37;
            let drift_x = if motion {
                (graph_time * 0.34 + phase).sin() * 3.2
            } else {
                0.0
            };
            let drift_y = if motion {
                (graph_time * 0.29 + phase * 1.7).cos() * 3.6
            } else {
                0.0
            };
            animated_positions.insert(node.note.clone(), (pos.x + drift_x, pos.y + drift_y));
        }
        let neighbor_set: HashSet<NoteId> = hovered
            .as_ref()
            .map(|h| graph.neighbors(h).into_iter().cloned().collect())
            .unwrap_or_default();

        let edges: Vec<(f32, f32, f32, f32, bool, usize)> = graph
            .edges
            .iter()
            .enumerate()
            .filter_map(|(index, edge)| {
                let (ax, ay) = animated_positions.get(&edge.source)?;
                let (bx, by) = animated_positions.get(&edge.target)?;
                let hot = hovered
                    .as_ref()
                    .is_some_and(|h| h == &edge.source || h == &edge.target)
                    || active
                        .as_ref()
                        .is_some_and(|note| note == &edge.source || note == &edge.target);
                Some((*ax, *ay, *bx, *by, hot, index))
            })
            .collect();
        let keyboard_nodes: Vec<(NoteId, f32)> = graph
            .nodes
            .iter()
            .filter_map(|node| {
                let (x, _) = animated_positions.get(&node.note)?;
                Some((node.note.clone(), *x))
            })
            .collect();
        let keyboard_nodes_for_events = keyboard_nodes.clone();

        let mut node_elements: Vec<AnyElement> = Vec::new();
        for (idx, node) in graph.nodes.iter().enumerate() {
            let Some((x, y)) = animated_positions.get(&node.note).copied() else {
                continue;
            };
            let sx = x * scale + pan_x;
            let sy = y * scale + pan_y;
            let is_active = active.as_ref() == Some(&node.note);
            let is_hovered = hovered.as_ref() == Some(&node.note);
            let is_neighbor = neighbor_set.contains(&node.note);
            let dimmed = hovered.is_some() && !is_hovered && !is_neighbor && !is_active;
            let base_radius = (4.0 + (node.degree as f32).sqrt() * 1.6).clamp(4.0, 14.0);
            let pulse = if motion && (is_active || is_hovered) {
                ((graph_time * 1.6 + idx as f32).sin() + 1.0) * 0.8
            } else {
                0.0
            };
            let radius = (base_radius + pulse) * scale.max(0.6);
            let color = if is_active || is_hovered || is_neighbor {
                self.theme.accent
            } else {
                self.theme.muted
            };
            let note = node.note.clone();
            let note_for_hover = note.clone();
            let note_for_click = note.clone();
            let title = node.title.clone();
            let degree = node.degree;
            if is_active || is_hovered {
                let halo = div()
                    .absolute()
                    .left(px(sx - radius - 5.0))
                    .top(px(sy - radius - 5.0))
                    .w(px(radius * 2.0 + 10.0))
                    .h(px(radius * 2.0 + 10.0))
                    .rounded_full()
                    .border_1()
                    .border_color(color.opacity(if motion { 0.25 + pulse * 0.12 } else { 0.35 }))
                    .into_any_element();
                node_elements.push(halo);
            }
            let node_el = div()
                .id(("graph-node", idx))
                .absolute()
                .left(px(sx - radius))
                .top(px(sy - radius))
                .w(px(radius * 2.0))
                .h(px(radius * 2.0))
                .rounded_full()
                .bg(color)
                .when(is_active, |el| {
                    el.border_2().border_color(self.theme.accent)
                })
                .when(dimmed, |el| el.opacity(0.2))
                .cursor_pointer()
                .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                    if *hovered {
                        this.graph_hovered = Some(note_for_hover.clone());
                        this.trace_graph_note(&note_for_hover, x);
                    } else if this.graph_hovered.as_ref() == Some(&note) {
                        this.graph_hovered = None;
                    }
                    cx.notify();
                }))
                .on_click(cx.listener(move |this, _, window, cx| {
                    if let Some(sound) = &this.graph_sound {
                        sound.open_tone();
                    }
                    this.graph_open = false;
                    this.open_note(note_for_click.clone(), true, window, cx)
                }))
                .into_any_element();
            node_elements.push(node_el);
            if graph.nodes.len() <= 80 || is_active || is_hovered || is_neighbor {
                let label_width = (title.chars().count().min(24) as f32
                    + if is_hovered { 12.0 } else { 0.0 })
                    * 6.0
                    + 12.0;
                let label_x = if sx + radius + label_width > GRAPH_SIZE {
                    sx - radius - label_width - 4.0
                } else {
                    sx + radius + 4.0
                };
                let label_el = div()
                    .absolute()
                    .left(px(label_x))
                    .top(px(sy - 8.0))
                    .px(px(6.0))
                    .py(px(3.0))
                    .rounded(px(4.0))
                    .bg(theme::SURFACE_2)
                    .border_1()
                    .border_color(theme::BORDER)
                    .text_xs()
                    .text_color(theme::FG)
                    .child(if is_hovered {
                        format!("{} · {} links", title, degree)
                    } else {
                        title
                    })
                    .into_any_element();
                node_elements.push(label_el);
            }
        }

        let local = self.graph_local;
        let graph_motion_enabled = self.graph_motion;
        let graph_sound_enabled = self.graph_sound_enabled;
        let accent = self.theme.accent;
        let border = self.theme.border;
        let header = div()
            .min_h(px(76.0))
            .px(px(14.0))
            .py(px(8.0))
            .border_b_1()
            .border_color(theme::BORDER)
            .flex()
            .flex_col()
            .items_start()
            .justify_center()
            .gap(px(8.0))
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(icon("network", 15.0, self.theme.accent))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme::FG)
                                    .child(if local { "Local graph" } else { "Graph view" }),
                            )
                            .child(div().text_xs().text_color(theme::DIM).child(format!(
                                "{} notes · {} links · {:.0}%",
                                graph.nodes.len(),
                                graph.edges.len(),
                                self.graph_zoom * 100.0
                            ))),
                    )
                    .child(icon_button("graph-close", "x", false, self.theme).on_click(
                        cx.listener(|this, _, window, cx| {
                            this.toggle_graph(&ToggleGraph, window, cx)
                        }),
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(6.0))
                    .child(secondary_button("graph-depth-1", "1", self.theme).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.graph_depth = 1;
                            this.graph_cache = None;
                            cx.notify();
                        }),
                    ))
                    .child(secondary_button("graph-depth-2", "2", self.theme).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.graph_depth = 2;
                            this.graph_cache = None;
                            cx.notify();
                        }),
                    ))
                    .child(secondary_button("graph-depth-3", "3", self.theme).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.graph_depth = 3;
                            this.graph_cache = None;
                            cx.notify();
                        }),
                    ))
                    .child(
                        secondary_button("graph-local", "Local", self.theme).on_click(cx.listener(
                            |this, _, _, cx| {
                                this.graph_local = true;
                                this.graph_cache = None;
                                cx.notify();
                            },
                        )),
                    )
                    .child(
                        secondary_button("graph-global", "Global", self.theme).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.graph_local = false;
                                this.graph_cache = None;
                                cx.notify();
                            }),
                        ),
                    )
                    .child(
                        secondary_button("graph-reset", "Reset", self.theme).on_click(cx.listener(
                            |this, _, _, cx| {
                                this.graph_pan = (0.0, 0.0);
                                this.graph_zoom = 1.0;
                                cx.notify();
                            },
                        )),
                    )
                    .child(
                        secondary_button(
                            "graph-motion",
                            if graph_motion_enabled {
                                "Motion on"
                            } else {
                                "Motion off"
                            },
                            self.theme,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_graph_motion(cx))),
                    )
                    .child(
                        secondary_button(
                            "graph-sound",
                            if graph_sound_enabled {
                                "Sound on"
                            } else {
                                "Sound off"
                            },
                            self.theme,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_graph_sound(cx))),
                    ),
            );

        let container = div()
            .id("graph-canvas")
            .tab_index(0)
            .on_key_down(
                cx.listener(move |this, event: &gpui::KeyDownEvent, window, cx| {
                    let key = event.keystroke.key.as_str();
                    if keyboard_nodes_for_events.is_empty() {
                        return;
                    }
                    let current_note = this.graph_hovered.as_ref().or_else(|| this.active_note());
                    let current_index = current_note
                        .and_then(|note| {
                            keyboard_nodes_for_events
                                .iter()
                                .position(|(n, _)| n == note)
                        })
                        .unwrap_or(0);
                    let next_index = match key {
                        "left" | "arrowleft" | "up" | "arrowup" => Some(
                            (current_index + keyboard_nodes_for_events.len() - 1)
                                % keyboard_nodes_for_events.len(),
                        ),
                        "right" | "arrowright" | "down" | "arrowdown" => {
                            Some((current_index + 1) % keyboard_nodes_for_events.len())
                        }
                        "enter" => {
                            if let Some(note) = this
                                .graph_hovered
                                .clone()
                                .or_else(|| this.active_note().cloned())
                            {
                                if let Some(sound) = &this.graph_sound {
                                    sound.open_tone();
                                }
                                this.graph_open = false;
                                this.open_note(note, true, window, cx);
                            }
                            cx.stop_propagation();
                            return;
                        }
                        "escape" => {
                            this.graph_hovered = None;
                            cx.notify();
                            cx.stop_propagation();
                            return;
                        }
                        _ => return,
                    };
                    if let Some(index) = next_index
                        && let Some((note, x)) = keyboard_nodes_for_events.get(index)
                    {
                        this.graph_hovered = Some(note.clone());
                        this.trace_graph_note(note, *x);
                        cx.notify();
                    }
                    cx.stop_propagation();
                }),
            )
            .flex_1()
            .min_h_0()
            .relative()
            .overflow_hidden()
            .bg(theme::BG)
            .focus(|style| style.border_1().border_color(accent.opacity(0.55)))
            .cursor(if self.graph_dragging {
                gpui::CursorStyle::ClosedHand
            } else {
                gpui::CursorStyle::OpenHand
            })
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(|this, ev: &gpui::MouseDownEvent, _, cx| {
                    this.graph_dragging = true;
                    this.graph_drag_last =
                        Some((f32::from(ev.position.x), f32::from(ev.position.y)));
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(|this, ev: &gpui::MouseMoveEvent, _, cx| {
                if this.graph_dragging {
                    if let Some((lx, ly)) = this.graph_drag_last {
                        let dx = f32::from(ev.position.x) - lx;
                        let dy = f32::from(ev.position.y) - ly;
                        this.graph_pan.0 += dx;
                        this.graph_pan.1 += dy;
                        this.graph_drag_last =
                            Some((f32::from(ev.position.x), f32::from(ev.position.y)));
                        cx.notify();
                    }
                }
            }))
            .on_mouse_up(
                gpui::MouseButton::Left,
                cx.listener(|this, _: &gpui::MouseUpEvent, _, cx| {
                    this.graph_dragging = false;
                    this.graph_drag_last = None;
                    cx.notify();
                }),
            )
            .on_scroll_wheel(cx.listener(|this, ev: &gpui::ScrollWheelEvent, _, cx| {
                let delta_y = match ev.delta {
                    gpui::ScrollDelta::Lines(p) => p.y * 24.0,
                    gpui::ScrollDelta::Pixels(p) => f32::from(p.y),
                };
                let factor = if delta_y < 0.0 { 1.12 } else { 0.89 };
                let old = this.graph_zoom;
                let new = (old * factor).clamp(0.3, 4.0);
                if (new - old).abs() > f32::EPSILON {
                    let c = GRAPH_SIZE * 0.5;
                    this.graph_pan.0 = c - (c - this.graph_pan.0) * (new / old);
                    this.graph_pan.1 = c - (c - this.graph_pan.1) * (new / old);
                    this.graph_zoom = new;
                    cx.notify();
                }
            }))
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, _| {
                        if local && edges.len() < 180 {
                            for index in 0..22 {
                                let fx = ((index * 37 + 13) % 97) as f32 / 97.0;
                                let fy = ((index * 61 + 29) % 89) as f32 / 89.0;
                                let shimmer = (graph_time * 0.8 + index as f32).sin() * 0.5 + 0.5;
                                let x = bounds.origin.x + px(fx * f32::from(bounds.size.width));
                                let y = bounds.origin.y + px(fy * f32::from(bounds.size.height));
                                let color = accent.opacity(0.025 + shimmer * 0.025);
                                window.paint_quad(fill(
                                    gpui::bounds(point(x, y), size(px(1.5), px(1.5))),
                                    color,
                                ));
                            }
                        }
                        for (x1, y1, x2, y2, hot, index) in &edges {
                            let x1 = bounds.origin.x + px(*x1 * scale + pan_x);
                            let y1 = bounds.origin.y + px(*y1 * scale + pan_y);
                            let x2 = bounds.origin.x + px(*x2 * scale + pan_x);
                            let y2 = bounds.origin.y + px(*y2 * scale + pan_y);
                            let dx = f32::from(x2 - x1);
                            let dy = f32::from(y2 - y1);
                            let length = (dx * dx + dy * dy).sqrt().max(1.0);
                            let bend = ((*index % 5) as f32 - 2.0) * 5.0
                                + if graph_motion_enabled {
                                    (graph_time * 0.7 + *index as f32 * 0.4).sin() * 2.5
                                } else {
                                    0.0
                                };
                            let control = point(
                                px((f32::from(x1) + f32::from(x2)) * 0.5 - dy / length * bend),
                                px((f32::from(y1) + f32::from(y2)) * 0.5 + dx / length * bend),
                            );
                            let mut path =
                                PathBuilder::stroke(if *hot { px(1.6) } else { px(1.0) });
                            path.move_to(point(x1, y1));
                            path.curve_to(point(x2, y2), control);
                            let color = if *hot {
                                accent.opacity(0.78)
                            } else {
                                border.opacity(0.42)
                            };
                            if let Ok(path) = path.build() {
                                window.paint_path(path, color);
                            }
                        }
                    },
                )
                .absolute()
                .size_full(),
            )
            .children(node_elements);

        let readout = hovered
            .as_ref()
            .or(active.as_ref())
            .and_then(|note| {
                graph
                    .node(note)
                    .map(|node| (node.title.clone(), note.clone(), node.degree))
            })
            .map(|(title, note, degree)| {
                div()
                    .h(px(48.0))
                    .px(px(14.0))
                    .border_t_1()
                    .border_color(self.theme.border)
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(div().text_sm().text_color(self.theme.fg).child(title))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(self.theme.dim)
                                    .child(note.as_path().display().to_string()),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(self.theme.muted)
                            .child(format!("{degree} links · arrows to trace · Enter to open")),
                    )
                    .into_any_element()
            });

        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(header)
            .child(container)
            .when_some(readout, |el, readout| el.child(readout))
    }

    fn render_split_content(&self, _cx: &mut Context<Self>) -> AnyElement {
        let primary_editor = self
            .split_primary
            .as_ref()
            .and_then(|key| self.editor_for_tab_key(key));
        let secondary_editor = self
            .split_secondary
            .as_ref()
            .and_then(|key| self.editor_for_tab_key(key));

        let primary =
            primary_editor.map(|e| div().flex_1().min_h_0().child(e.clone()).into_any_element());
        let secondary =
            secondary_editor.map(|e| div().flex_1().min_h_0().child(e.clone()).into_any_element());

        match (primary, secondary) {
            (Some(p), Some(s)) => {
                if self.split_vertical {
                    div()
                        .flex_1()
                        .min_h_0()
                        .flex()
                        .child(p)
                        .child(s)
                        .into_any_element()
                } else {
                    div()
                        .flex_1()
                        .min_h_0()
                        .flex()
                        .flex_col()
                        .child(p)
                        .child(s)
                        .into_any_element()
                }
            }
            (Some(p), None) => p,
            (None, Some(s)) => s,
            (None, None) => div().into_any_element(),
        }
    }

    fn editor_for_tab_key(&self, tab_key: &TabKey) -> Option<Entity<NoteEditor>> {
        self.open_tabs.iter().find_map(|tab| {
            if tab.key() == *tab_key {
                match tab {
                    TabItem::Note(nt) => nt.editor.clone(),
                    TabItem::Image(_) => None,
                }
            } else {
                None
            }
        })
    }

    fn render_welcome_screen(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let recents = self.persisted.lock().unwrap().recent_workspaces.clone();
        let setup_content = match &self.workspace_setup {
            WorkspaceSetup::Welcome => None,
            WorkspaceSetup::Scanning { path, intent, .. } => Some((
                "Checking workspace".to_string(),
                format!(
                    "{}\n{}…",
                    path.display(),
                    if *intent == WorkspaceIntent::Create {
                        "Creating workspace"
                    } else {
                        "Scanning Markdown notes"
                    }
                ),
                true,
            )),
            WorkspaceSetup::Preview {
                path,
                name,
                note_count,
                intent: _,
            } => Some((
                name.clone(),
                format!(
                    "{}\n{}",
                    path.display(),
                    if *note_count == 1 {
                        "1 Markdown note".to_string()
                    } else {
                        format!("{note_count} Markdown notes")
                    }
                ),
                false,
            )),
            WorkspaceSetup::Error { message } => {
                Some(("Workspace setup".into(), message.clone(), false))
            }
        };
        let can_cancel_scan = matches!(
            &self.workspace_setup,
            WorkspaceSetup::Scanning {
                intent: WorkspaceIntent::Open,
                ..
            }
        );
        div()
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(20.0))
            .p(px(32.0))
            .child(if let Some((title, detail, scanning)) = setup_content {
                let intent = match &self.workspace_setup {
                    WorkspaceSetup::Preview { intent, .. } => Some(intent.clone()),
                    _ => None,
                };
                let panel = div()
                    .w(px(460.0))
                    .p(px(20.0))
                    .rounded(px(10.0))
                    .bg(theme::SURFACE)
                    .border_1()
                    .border_color(theme::BORDER)
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(
                        div()
                            .text_lg()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme::FG)
                            .child(title),
                    )
                    .child(div().text_sm().text_color(theme::MUTED).child(detail));

                let panel = if scanning {
                    if can_cancel_scan {
                        panel.child(
                            secondary_button("setup-cancel-scan", "Cancel", self.theme).on_click(
                                cx.listener(|this, _, _, cx| {
                                    this.setup_request = this.setup_request.wrapping_add(1);
                                    this.workspace_setup = WorkspaceSetup::Welcome;
                                    cx.notify();
                                }),
                            ),
                        )
                    } else {
                        panel
                    }
                } else {
                    let primary = match intent.as_ref() {
                        Some(WorkspaceIntent::Create) => {
                            primary_button("setup-confirm-create", "Create Workspace", self.theme)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.confirm_setup(window, cx);
                                }))
                        }
                        Some(WorkspaceIntent::Open) => {
                            primary_button("setup-confirm-open", "Open Workspace", self.theme)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.confirm_setup(window, cx);
                                }))
                        }
                        None => primary_button(
                            "setup-retry-open",
                            "Choose a workspace folder",
                            self.theme,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.workspace_setup = WorkspaceSetup::Welcome;
                            this.prompt_open_workspace(window, cx);
                        })),
                    };
                    panel.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .child(primary)
                            .when(intent.is_none(), |el| {
                                el.child(
                                    secondary_button(
                                        "setup-retry-create",
                                        "Create a workspace",
                                        self.theme,
                                    )
                                    .on_click(cx.listener(
                                        |this, _, window, cx| {
                                            this.workspace_setup = WorkspaceSetup::Welcome;
                                            this.prompt_create_workspace(window, cx);
                                        },
                                    )),
                                )
                            })
                            .child(secondary_button("setup-back", "Back", self.theme).on_click(
                                cx.listener(|this, _, _, cx| {
                                    this.setup_request = this.setup_request.wrapping_add(1);
                                    this.workspace_setup = WorkspaceSetup::Welcome;
                                    cx.notify();
                                }),
                            )),
                    )
                };
                panel.into_any_element()
            } else {
                empty_state(
                    "nodus-mark",
                    "Welcome to Nodus",
                    "No account needed. Your notes stay in Markdown files on your device.",
                    vec![
                        primary_button("welcome-open", "Open Workspace", self.theme)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.prompt_open_workspace(window, cx);
                            }))
                            .into_any_element(),
                        secondary_button("welcome-create", "Create Workspace", self.theme)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.prompt_create_workspace(window, cx);
                            }))
                            .into_any_element(),
                    ],
                    self.theme,
                )
                .into_any_element()
            })
            .when(!recents.is_empty(), |el| {
                el.child(
                    div()
                        .w(px(420.0))
                        .p(px(12.0))
                        .rounded(px(8.0))
                        .bg(theme::SURFACE)
                        .border_1()
                        .border_color(theme::BORDER)
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme::MUTED)
                                .child("Recent Workspaces"),
                        )
                        .children(recents.into_iter().enumerate().map(|(idx, path)| {
                            let label: SharedString = path
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_else(|| path.display().to_string())
                                .into();
                            let full: SharedString = path.display().to_string().into();
                            div()
                                .id(("recent-ws", idx))
                                .px(px(8.0))
                                .py(px(6.0))
                                .rounded(px(5.0))
                                .flex()
                                .items_center()
                                .justify_between()
                                .cursor_pointer()
                                .hover(|s| s.bg(theme::SURFACE_HOVER))
                                .on_click(cx.listener(move |this, _, _window, cx| {
                                    this.begin_setup_scan(path.clone(), WorkspaceIntent::Open, cx);
                                }))
                                .child(div().text_sm().text_color(theme::FG).child(label))
                                .child(div().text_xs().text_color(theme::DIM).child(full))
                        })),
                )
            })
    }

    fn render_status_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let left_text: SharedString = if let Some(rt) = &self.runtime {
            format!(
                "{} notes · {} links",
                rt.index.note_count(),
                rt.index.link_count()
            )
            .into()
        } else {
            "No workspace".into()
        };

        let right_text: SharedString = match self.active_tab_item() {
            Some(TabItem::Note(nt)) => {
                let editor = nt.editor.as_ref().map(|e| e.read(cx));
                let (cursor, dirty) = editor
                    .as_ref()
                    .map(|e| (e.cursor(), e.is_dirty()))
                    .unwrap_or((0, false));
                let (line, col) = editor
                    .as_ref()
                    .map(|e| e.line_col(cursor))
                    .unwrap_or((0, 0));
                let words = editor.as_ref().map(|e| e.word_count()).unwrap_or(0);
                let status = if nt.conflict.is_some() {
                    "Conflict"
                } else if dirty {
                    "Unsaved"
                } else {
                    "Saved"
                };
                format!(
                    "Ln {}, Col {} · {} words · {}",
                    line + 1,
                    col + 1,
                    words,
                    status
                )
                .into()
            }
            _ => "F1 for shortcuts".into(),
        };

        div()
            .h(px(theme::STATUS_BAR_HEIGHT))
            .px(px(12.0))
            .bg(theme::SURFACE)
            .border_t_1()
            .border_color(theme::BORDER)
            .flex()
            .items_center()
            .justify_between()
            .text_xs()
            .text_color(theme::DIM)
            .child(left_text)
            .child(right_text)
    }

    fn render_modal(&self, modal: ModalKind, cx: &mut Context<Self>) -> impl IntoElement {
        let content: AnyElement =
            match modal {
                ModalKind::NewNote { parent } => self.render_prompt_dialog(
                    "New Note",
                    format!(
                        "Create in {}",
                        if parent.as_os_str().is_empty() {
                            "workspace root".to_string()
                        } else {
                            parent.display().to_string()
                        }
                    ),
                    "Create",
                    cx,
                ),
                ModalKind::NewFolder { parent } => self.render_prompt_dialog(
                    "New Folder",
                    format!(
                        "Create in {}",
                        if parent.as_os_str().is_empty() {
                            "workspace root".to_string()
                        } else {
                            parent.display().to_string()
                        }
                    ),
                    "Create",
                    cx,
                ),
                ModalKind::CreateWorkspaceName { parent } => self.render_prompt_dialog(
                    "Create Workspace",
                    format!("Choose a name inside {}", parent.display()),
                    "Continue",
                    cx,
                ),
                ModalKind::RenameEntry { current_name, .. } => self.render_prompt_dialog(
                    "Rename",
                    format!("Renaming '{current_name}'"),
                    "Rename",
                    cx,
                ),
                ModalKind::DeleteConfirm {
                    relative,
                    is_folder,
                } => div()
                    .w(px(400.0))
                    .p(px(18.0))
                    .rounded(px(8.0))
                    .bg(theme::OVERLAY)
                    .border_1()
                    .border_color(theme::BORDER_STRONG)
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(icon("alert-triangle", 16.0, theme::DANGER))
                            .child(
                                div()
                                    .text_base()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme::FG)
                                    .child("Move to Recycle Bin?"),
                            ),
                    )
                    .child(div().text_sm().text_color(theme::MUTED).child(format!(
                        "{} '{}' will be moved to the operating system trash.",
                        if is_folder { "Folder" } else { "File" },
                        relative.display()
                    )))
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap(px(8.0))
                            .child(
                                secondary_button("modal-cancel-del", "Cancel", self.theme)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.dismiss_modal(window, cx);
                                    })),
                            )
                            .child(
                                div()
                                    .id("modal-confirm-del")
                                    .px(px(12.0))
                                    .py(px(6.0))
                                    .rounded(px(6.0))
                                    .bg(theme::DANGER)
                                    .text_sm()
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(theme::BG)
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.confirm_delete_modal(window, cx);
                                    }))
                                    .child("Move to Trash"),
                            ),
                    )
                    .into_any_element(),
                ModalKind::WorkspaceSwitcher => self.render_workspace_switcher(cx),
                ModalKind::QuickSwitcher => render_quick_switcher(self),
                ModalKind::SearchPanel => render_search_panel(self),
                ModalKind::CommandPalette => self.render_command_palette(cx),
                ModalKind::ShortcutsHelp => self.render_shortcuts_modal(cx),
                ModalKind::QuickCapture => self.render_prompt_dialog(
                    "Quick Capture",
                    "Saved as a Markdown note in Inbox".into(),
                    "Capture",
                    cx,
                ),
                ModalKind::VaultHealth => self.render_vault_health(cx),
                ModalKind::ProjectBoard => self.render_project_board(cx),
                ModalKind::History { note, snapshots } => self.render_history(note, snapshots, cx),
                ModalKind::HistoryPreview {
                    note,
                    snapshot,
                    contents,
                    expected_current,
                } => self.render_history_preview(note, snapshot, contents, expected_current, cx),
                ModalKind::TemplatePicker => self.render_template_picker(cx),
                ModalKind::DeveloperWorkspace => self.render_developer_workspace(cx),
                ModalKind::CodeCapture => self.render_prompt_dialog(
                    "Capture Code Range",
                    "Read a repository source range into a note under Code Captures.".into(),
                    "Capture",
                    cx,
                ),
                ModalKind::ConfirmDropImport {
                    to_import,
                    skip_existing,
                    skip_non_md,
                } => div()
                    .w(px(400.0))
                    .p(px(18.0))
                    .rounded(px(8.0))
                    .bg(theme::OVERLAY)
                    .border_1()
                    .border_color(theme::BORDER_STRONG)
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(icon("clipboard-copy", 16.0, theme::ACCENT))
                            .child(
                                div()
                                    .text_base()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme::FG)
                                    .child("Import dropped notes?"),
                            ),
                    )
                    .child(div().text_sm().text_color(theme::MUTED).child(format!(
                        "Import {to_import} note{}. {} already existed, {} non-Markdown skipped.",
                        if to_import == 1 { "" } else { "s" },
                        skip_existing,
                        skip_non_md,
                    )))
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap(px(8.0))
                            .child(
                                secondary_button("modal-cancel-drop", "Cancel", self.theme)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.cancel_drop_import(window, cx);
                                    })),
                            )
                            .child(
                                div()
                                    .id("modal-confirm-drop")
                                    .px(px(12.0))
                                    .py(px(6.0))
                                    .rounded(px(6.0))
                                    .bg(theme::ACCENT)
                                    .text_sm()
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(theme::ACCENT_FG)
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.confirm_drop_import(window, cx);
                                    }))
                                    .child("Import"),
                            ),
                    )
                    .into_any_element(),

                ModalKind::ConfirmDragMove => div()
                    .w(px(400.0))
                    .p(px(18.0))
                    .rounded(px(8.0))
                    .bg(theme::OVERLAY)
                    .border_1()
                    .border_color(theme::BORDER_STRONG)
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(icon("git-branch", 16.0, theme::ACCENT))
                            .child(
                                div()
                                    .text_base()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme::FG)
                                    .child("Move item?"),
                            ),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(theme::MUTED)
                            .child("Confirm moving this item into the new folder?"),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap(px(8.0))
                            .child(
                                secondary_button("modal-cancel-drag-move", "Cancel", self.theme)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.cancel_drag_move(window, cx);
                                    })),
                            )
                            .child(
                                div()
                                    .id("modal-confirm-drag-move")
                                    .px(px(12.0))
                                    .py(px(6.0))
                                    .rounded(px(6.0))
                                    .bg(theme::ACCENT)
                                    .text_sm()
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(theme::ACCENT_FG)
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.confirm_drag_move(window, cx);
                                    }))
                                    .child("Move"),
                            ),
                    )
                    .into_any_element(),

                ModalKind::ExternalConflict {
                    note,
                    disk_text,
                    local_text,
                } => self.render_external_conflict(note, disk_text, local_text, cx),
            };

        div()
            .id("modal-backdrop")
            .absolute()
            .inset_0()
            .bg(theme::BACKDROP)
            .flex()
            .items_center()
            .justify_center()
            .on_click(cx.listener(|this, _, window, cx| {
                this.dismiss_modal(window, cx);
            }))
            .child(
                div()
                    .id("modal-card-wrapper")
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .child(content),
            )
    }

    fn render_prompt_dialog(
        &self,
        title: &'static str,
        subtitle: String,
        confirm_label: &'static str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .w(px(400.0))
            .p(px(18.0))
            .rounded(px(8.0))
            .bg(theme::OVERLAY)
            .border_1()
            .border_color(theme::BORDER_STRONG)
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                div()
                    .text_base()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(theme::FG)
                    .child(title),
            )
            .child(div().text_xs().text_color(theme::MUTED).child(subtitle))
            .when_some(self.modal_field.clone(), |el, field| el.child(field))
            .child(
                div()
                    .mt(px(4.0))
                    .flex()
                    .justify_end()
                    .gap(px(8.0))
                    .child(
                        secondary_button("modal-cancel", "Cancel", self.theme).on_click(
                            cx.listener(|this, _, window, cx| {
                                this.dismiss_modal(window, cx);
                            }),
                        ),
                    )
                    .child(
                        primary_button("modal-confirm", confirm_label, self.theme).on_click(
                            cx.listener(|this, _, window, cx| {
                                if let Some(field) = &this.modal_field {
                                    let val = field.read(cx).text().to_string();
                                    this.handle_modal_submit(val, window, cx);
                                }
                            }),
                        ),
                    ),
            )
            .into_any_element()
    }

    fn render_vault_health(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(report) = &self.vault_health_report else {
            return self.render_info_panel(
                "Workspace Health",
                "Checking notes and local attachments…",
                cx,
            );
        };
        let count =
            report.orphans.len() + report.unresolved_links.len() + report.missing_attachments.len();
        let mut panel = self.panel_shell("Workspace Health", format!("{count} findings",), cx);
        panel = panel.child(
            div()
                .text_xs()
                .text_color(self.theme.muted)
                .child("Orphan notes have no resolved incoming or outgoing links."),
        );
        for (index, note) in report.orphans.iter().enumerate() {
            let target = note.clone();
            panel = panel.child(
                secondary_button(
                    gpui::ElementId::named_usize("orphan", index),
                    format!("Orphan · {}", note.title()),
                    self.theme,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.dismiss_modal(window, cx);
                    this.open_note(target.clone(), true, window, cx);
                })),
            );
        }
        for (index, link) in report.unresolved_links.iter().enumerate() {
            let target = link.source.clone();
            panel = panel.child(
                secondary_button(
                    gpui::ElementId::named_usize("missing-link", index),
                    format!(
                        "Missing link · {} → {} · line {}",
                        link.source.title(),
                        link.target,
                        link.line + 1
                    ),
                    self.theme,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.dismiss_modal(window, cx);
                    this.open_note(target.clone(), true, window, cx);
                })),
            );
        }
        for (index, attachment) in report.missing_attachments.iter().enumerate() {
            let target = attachment.source.clone();
            panel = panel.child(
                secondary_button(
                    gpui::ElementId::named_usize("missing-file", index),
                    format!(
                        "Missing file · {} → {} · line {}",
                        attachment.source.title(),
                        attachment.target,
                        attachment.line + 1
                    ),
                    self.theme,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.dismiss_modal(window, cx);
                    this.open_note(target.clone(), true, window, cx);
                })),
            );
        }
        if count == 0 {
            panel = panel.child(
                div()
                    .py(px(18.0))
                    .text_sm()
                    .text_color(self.theme.muted)
                    .child("Everything is connected. No missing local attachments."),
            );
        }
        panel.into_any_element()
    }

    fn render_project_board(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(board) = &self.project_board else {
            return self.render_info_panel("Project Board", "Reading note properties…", cx);
        };
        let mut panel = self.panel_shell(
            "Project Board",
            "Grouped by the `status` frontmatter property".into(),
            cx,
        );
        let mut row_id = 0;
        if board.columns.is_empty() {
            panel = panel.child(
                div()
                    .py(px(18.0))
                    .text_sm()
                    .text_color(self.theme.muted)
                    .child("No notes match this view."),
            );
        }
        for (column, rows) in &board.columns {
            let mut column_view = div()
                .min_w(px(180.0))
                .flex()
                .flex_col()
                .gap(px(6.0))
                .p(px(8.0))
                .rounded(px(7.0))
                .bg(self.theme.surface_2)
                .child(
                    div()
                        .text_sm()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(self.theme.fg)
                        .child(format!("{column} · {}", rows.len())),
                );
            for row in rows {
                let note = row.note.clone();
                column_view = column_view.child(
                    secondary_button(
                        gpui::ElementId::named_usize("board-note", row_id),
                        note.title(),
                        self.theme,
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.dismiss_modal(window, cx);
                        this.open_note(note.clone(), true, window, cx);
                    })),
                );
                row_id += 1;
            }
            panel = panel.child(column_view);
        }
        panel.into_any_element()
    }

    fn render_history(
        &self,
        note: NoteId,
        snapshots: Vec<SnapshotInfo>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut panel = self.panel_shell("Version History", note.title(), cx);
        if snapshots.is_empty() {
            panel = panel.child(div().py(px(16.0)).text_sm().text_color(self.theme.muted).child("No saved versions yet. Nodus keeps the previous version when a note is saved."));
        }
        for (index, snapshot) in snapshots.into_iter().enumerate() {
            let note_id = note.clone();
            let snapshot_info = snapshot.clone();
            let stamp = snapshot
                .captured_at
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            panel = panel.child(
                secondary_button(
                    gpui::ElementId::named_usize("snapshot", index),
                    format!("{stamp} · {} bytes", snapshot.bytes),
                    self.theme,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.preview_snapshot(note_id.clone(), snapshot_info.clone(), cx);
                })),
            );
        }
        panel.into_any_element()
    }

    fn render_history_preview(
        &self,
        note: NoteId,
        snapshot: SnapshotInfo,
        contents: String,
        expected_current: String,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut panel = self.panel_shell(
            "Restore Version",
            format!("Preview of {}", note.title()),
            cx,
        );
        panel = panel.child(
            div()
                .id("history-preview-text")
                .max_h(px(360.0))
                .overflow_scroll()
                .p(px(10.0))
                .rounded(px(6.0))
                .bg(self.theme.bg)
                .text_sm()
                .text_color(self.theme.fg)
                .child(contents.clone()),
        );
        let back_note = note.clone();
        panel = panel.child(
            div()
                .flex()
                .gap(px(8.0))
                .child(
                    secondary_button("history-back", "Back to versions", self.theme).on_click(
                        cx.listener(move |this, _, _, cx| {
                            if let Some(runtime) = &this.runtime
                                && let Ok(snapshots) = runtime.history.list(&back_note)
                            {
                                this.modal = Some(ModalKind::History {
                                    note: back_note.clone(),
                                    snapshots,
                                });
                                cx.notify();
                            }
                        }),
                    ),
                )
                .child(
                    primary_button("history-restore", "Restore this version", self.theme).on_click(
                        cx.listener(move |this, _, window, cx| {
                            this.restore_snapshot(
                                note.clone(),
                                snapshot.clone(),
                                contents.clone(),
                                expected_current.clone(),
                                window,
                                cx,
                            );
                        }),
                    ),
                ),
        );
        panel.into_any_element()
    }

    fn render_external_conflict(
        &self,
        note: NoteId,
        disk_text: String,
        local_text: String,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut panel = self.panel_shell(
            "External Change",
            format!("{} has a different version on disk", note.title()),
            cx,
        );
        let reload_note = note.clone();
        let reload_disk_text = disk_text.clone();
        let reload_local_text = local_text.clone();
        panel = panel.child(
            div()
                .max_h(px(320.0))
                .flex()
                .gap(px(8.0))
                .child(
                    div()
                        .id("conflict-local-preview")
                        .flex_1()
                        .min_w_0()
                        .overflow_y_scroll()
                        .p(px(8.0))
                        .rounded(px(5.0))
                        .bg(self.theme.bg)
                        .text_xs()
                        .text_color(self.theme.fg)
                        .child(local_text.clone()),
                )
                .child(
                    div()
                        .id("conflict-disk-preview")
                        .flex_1()
                        .min_w_0()
                        .overflow_y_scroll()
                        .p(px(8.0))
                        .rounded(px(5.0))
                        .bg(self.theme.bg)
                        .text_xs()
                        .text_color(self.theme.fg)
                        .child(disk_text.clone()),
                ),
        );
        panel = panel.child(
            div()
                .flex()
                .gap(px(8.0))
                .child(
                    secondary_button("conflict-reload", "Use version on disk", self.theme)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.resolve_external_conflict(
                                reload_note.clone(),
                                reload_disk_text.clone(),
                                reload_local_text.clone(),
                                false,
                                window,
                                cx,
                            );
                        })),
                )
                .child(
                    primary_button("conflict-keep", "Keep my version", self.theme).on_click(
                        cx.listener(move |this, _, window, cx| {
                            this.resolve_external_conflict(
                                note.clone(),
                                disk_text.clone(),
                                local_text.clone(),
                                true,
                                window,
                                cx,
                            );
                        }),
                    ),
                ),
        );
        panel.into_any_element()
    }

    fn render_template_picker(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut panel = self.panel_shell(
            "Templates",
            "Markdown templates from the local extension folder".into(),
            cx,
        );
        if self.extensions.templates.is_empty() {
            panel = panel.child(div().py(px(16.0)).text_sm().text_color(self.theme.muted).child("No templates installed. Add a manifest and .md file under Nodus/extensions."));
        }
        for (index, template) in self.extensions.templates.iter().enumerate() {
            let template = template.clone();
            panel = panel.child(
                secondary_button(
                    gpui::ElementId::named_usize("template", index),
                    template.name.clone(),
                    self.theme,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.create_from_template(template.clone(), window, cx);
                })),
            );
        }
        panel.into_any_element()
    }

    fn render_developer_workspace(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(runtime) = &self.runtime else {
            return self.render_info_panel("Developer Workspace", "Open a workspace first.", cx);
        };
        let RepositoryState::Ready(repository) = &runtime.developer.repository else {
            let message = match &runtime.developer.repository {
                RepositoryState::NotRepository => "This workspace is not inside a Git repository.",
                RepositoryState::Unavailable => {
                    "Git is unavailable or the repository could not be read."
                }
                RepositoryState::Ready(_) => unreachable!(),
            };
            return self.render_info_panel("Developer Workspace", message, cx);
        };
        let revision = repository.head.as_deref().unwrap_or("No commits yet");
        let mut panel = self.panel_shell(
            "Developer Workspace",
            format!("{} · {revision}", repository.branch),
            cx,
        );
        panel = panel.child(
            primary_button("developer-capture", "Capture Code Range", self.theme).on_click(
                cx.listener(|this, _, window, cx| {
                    this.open_code_capture(&CaptureCodeRange, window, cx);
                }),
            ),
        );
        if repository.changes.is_empty() {
            panel = panel.child(
                div()
                    .py(px(6.0))
                    .text_sm()
                    .text_color(self.theme.muted)
                    .child("Working tree is clean."),
            );
        } else {
            panel = panel.child(
                div()
                    .text_sm()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(self.theme.fg)
                    .child(format!("Changed files · {}", repository.changes.len())),
            );
            for (index, change) in repository.changes.iter().enumerate() {
                let notes = runtime.developer.referenced_notes_for(&change.path);
                let mut change_view = div()
                    .id(gpui::ElementId::named_usize("developer-change", index))
                    .p(px(8.0))
                    .rounded(px(6.0))
                    .bg(self.theme.surface_2)
                    .flex()
                    .flex_col()
                    .gap(px(5.0))
                    .child(div().text_sm().text_color(self.theme.fg).child(format!(
                        "{} · {}",
                        change.kind.label(),
                        change.path
                    )));
                if notes.is_empty() {
                    change_view = change_view.child(
                        div()
                            .text_xs()
                            .text_color(self.theme.muted)
                            .child("No notes link to this file."),
                    );
                } else {
                    for (note_index, note) in notes.into_iter().enumerate() {
                        change_view = change_view.child(
                            secondary_button(
                                gpui::ElementId::named_usize(
                                    format!("developer-change-note-{index}"),
                                    note_index,
                                ),
                                format!("Open {}", note.title()),
                                self.theme,
                            )
                            .on_click(cx.listener(
                                move |this, _, window, cx| {
                                    this.dismiss_modal(window, cx);
                                    this.open_note(note.clone(), true, window, cx);
                                },
                            )),
                        );
                    }
                }
                panel = panel.child(change_view);
            }
        }

        let referenced_paths: Vec<_> = runtime.developer.referenced_paths().cloned().collect();
        panel = panel.child(
            div()
                .mt(px(6.0))
                .text_sm()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(self.theme.fg)
                .child("Linked source files"),
        );
        if referenced_paths.is_empty() {
            panel = panel.child(
                div()
                    .text_xs()
                    .text_color(self.theme.muted)
                    .child("Add [[code:src/module.rs#L12-L28]] to connect a note to source."),
            );
        } else {
            for (index, path) in referenced_paths.into_iter().enumerate() {
                let notes = runtime.developer.referenced_notes_for(&path);
                let mut source_view = div()
                    .id(gpui::ElementId::named_usize("developer-source", index))
                    .p(px(8.0))
                    .rounded(px(6.0))
                    .bg(self.theme.surface_2)
                    .flex()
                    .flex_col()
                    .gap(px(5.0))
                    .child(
                        div()
                            .text_sm()
                            .text_color(self.theme.fg)
                            .child(path.to_string()),
                    );
                for (note_index, note) in notes.into_iter().enumerate() {
                    source_view = source_view.child(
                        secondary_button(
                            gpui::ElementId::named_usize(
                                format!("developer-source-note-{index}"),
                                note_index,
                            ),
                            format!("Open {}", note.title()),
                            self.theme,
                        )
                        .on_click(cx.listener(
                            move |this, _, window, cx| {
                                this.dismiss_modal(window, cx);
                                this.open_note(note.clone(), true, window, cx);
                            },
                        )),
                    );
                }
                panel = panel.child(source_view);
            }
        }
        panel.into_any_element()
    }

    fn render_info_panel(
        &self,
        title: &'static str,
        message: &'static str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.panel_shell(title, message.into(), cx)
            .into_any_element()
    }

    fn panel_shell(
        &self,
        title: &'static str,
        subtitle: String,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        div()
            .id("feature-panel")
            .w(px(620.0))
            .max_h(px(600.0))
            .p(px(18.0))
            .rounded(px(9.0))
            .bg(self.theme.overlay)
            .border_1()
            .border_color(self.theme.border_strong)
            .flex()
            .flex_col()
            .gap(px(9.0))
            .overflow_y_scroll()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(3.0))
                            .child(
                                div()
                                    .text_base()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(self.theme.fg)
                                    .child(title),
                            )
                            .child(div().text_xs().text_color(self.theme.muted).child(subtitle)),
                    )
                    .child(icon_button("panel-close", "x", false, self.theme).on_click(
                        cx.listener(|this, _, window, cx| this.dismiss_modal(window, cx)),
                    )),
            )
    }

    fn render_command_palette(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .w(px(420.0))
            .p(px(14.0))
            .rounded(px(9.0))
            .bg(self.theme.overlay)
            .border_1()
            .border_color(self.theme.border_strong)
            .flex()
            .flex_col()
            .gap(px(7.0))
            .child(
                div()
                    .px(px(4.0))
                    .py(px(3.0))
                    .text_sm()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(self.theme.fg)
                    .child("Commands"),
            )
            .child(
                secondary_button("command-new-note", "Create a new note", self.theme).on_click(
                    cx.listener(|this, _, window, cx| {
                        this.dismiss_modal(window, cx);
                        this.open_new_note_modal(&NewNote, window, cx);
                    }),
                ),
            )
            .child(
                secondary_button("command-daily-note", "Open today's daily note", self.theme)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.modal = None;
                        this.open_daily_note(&DailyNote, window, cx);
                    })),
            )
            .child(
                secondary_button("command-search", "Search workspace", self.theme).on_click(
                    cx.listener(|this, _, window, cx| {
                        this.modal = None;
                        this.open_search_panel(&FindInWorkspace, window, cx);
                    }),
                ),
            )
            .child(
                secondary_button("command-health", "Check Workspace Health", self.theme).on_click(
                    cx.listener(|this, _, window, cx| {
                        this.open_vault_health(&OpenVaultHealth, window, cx);
                    }),
                ),
            )
            .child(
                secondary_button("command-project-board", "Open Project Board", self.theme)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_project_board(&OpenProjectBoard, window, cx);
                    })),
            )
            .child(
                secondary_button("command-capture", "Quick Capture", self.theme).on_click(
                    cx.listener(|this, _, window, cx| {
                        this.open_quick_capture(&QuickCapture, window, cx);
                    }),
                ),
            )
            .child(
                secondary_button("command-history", "Version History", self.theme).on_click(
                    cx.listener(|this, _, window, cx| {
                        this.open_note_history(&OpenHistory, window, cx);
                    }),
                ),
            )
            .child(
                secondary_button("command-template", "Create from Template", self.theme).on_click(
                    cx.listener(|this, _, window, cx| {
                        this.open_template_picker(&OpenTemplatePicker, window, cx);
                    }),
                ),
            )
            .child(
                secondary_button(
                    "command-developer-workspace",
                    "Open Developer Workspace",
                    self.theme,
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.open_developer_workspace(&OpenDeveloperWorkspace, window, cx);
                })),
            )
            .child(
                secondary_button("command-capture-code", "Capture Code Range", self.theme)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_code_capture(&CaptureCodeRange, window, cx);
                    })),
            )
            .child(
                secondary_button("command-save", "Save Note", self.theme).on_click(cx.listener(
                    |this, _, window, cx| {
                        this.save_active_note(&Save, window, cx);
                    },
                )),
            )
            .child(
                secondary_button(
                    "command-sync",
                    if self.syncing {
                        "Syncing…"
                    } else {
                        "Sync Git Workspace"
                    },
                    self.theme,
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.sync_vault(&SyncVault, window, cx);
                })),
            )
            .child(
                secondary_button("command-graph", "Toggle graph view", self.theme).on_click(
                    cx.listener(|this, _, window, cx| {
                        this.modal = None;
                        this.toggle_graph(&ToggleGraph, window, cx);
                    }),
                ),
            )
            .child(
                secondary_button("command-reading", "Toggle reading mode", self.theme).on_click(
                    cx.listener(|this, _, window, cx| {
                        this.modal = None;
                        this.toggle_reading(&ToggleReading, window, cx);
                    }),
                ),
            )
            .into_any_element()
    }

    fn render_workspace_switcher(&self, cx: &mut Context<Self>) -> AnyElement {
        let recents = self.persisted.lock().unwrap().recent_workspaces.clone();
        let current = self
            .runtime
            .as_ref()
            .map(|r| r.workspace.root().to_path_buf());
        div()
            .w(px(440.0))
            .p(px(16.0))
            .rounded(px(8.0))
            .bg(theme::OVERLAY)
            .border_1()
            .border_color(theme::BORDER_STRONG)
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_base()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child("Switch Workspace"),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(6.0))
                            .child(
                                secondary_button("ws-modal-create", "New", self.theme).on_click(
                                    cx.listener(|this, _, window, cx| {
                                        this.prompt_create_workspace(window, cx);
                                    }),
                                ),
                            )
                            .child(
                                primary_button("ws-modal-open", "Browse...", self.theme).on_click(
                                    cx.listener(|this, _, window, cx| {
                                        this.prompt_open_workspace(window, cx);
                                    }),
                                ),
                            ),
                    ),
            )
            .child(div().flex().flex_col().gap(px(4.0)).children(
                recents.into_iter().enumerate().map(|(idx, path)| {
                    let is_current = current.as_ref() == Some(&path);
                    let name: SharedString = path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| path.display().to_string())
                        .into();
                    let full: SharedString = path.display().to_string().into();
                    div()
                        .id(("ws-switch-item", idx))
                        .px(px(10.0))
                        .py(px(7.0))
                        .rounded(px(5.0))
                        .bg(if is_current {
                            theme::ACCENT_SOFT
                        } else {
                            theme::SURFACE_2
                        })
                        .flex()
                        .items_center()
                        .justify_between()
                        .cursor_pointer()
                        .hover(|s| s.bg(theme::SURFACE_HOVER))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.load_workspace_async(path.clone(), false, window, cx);
                        }))
                        .child(div().text_sm().text_color(theme::FG).child(name))
                        .child(div().text_xs().text_color(theme::DIM).child(full))
                }),
            ))
            .into_any_element()
    }

    fn render_shortcuts_modal(&self, cx: &mut Context<Self>) -> AnyElement {
        let rows = [
            ("Ctrl/Cmd + O", "Open Workspace"),
            ("Ctrl/Cmd + N", "New Note"),
            ("Ctrl/Cmd + Shift + N", "New Folder"),
            ("Ctrl/Cmd + P", "Quick Switcher"),
            ("Ctrl/Cmd + Shift + P", "Command Palette"),
            ("Ctrl/Cmd + Shift + F", "Search in Workspace"),
            ("Ctrl/Cmd + Shift + C", "Quick Capture"),
            ("Ctrl/Cmd + S", "Save Note"),
            (
                "Command Palette",
                "Workspace Health, Project Board, History, Templates",
            ),
            ("Ctrl/Cmd + F / H", "Find / Replace in Note"),
            ("Ctrl/Cmd + E", "Toggle Reading / return to editor"),
            ("Ctrl/Cmd + B", "Toggle Sidebar"),
            ("Ctrl/Cmd + G", "Toggle Graph View"),
            ("Alt + Left / Right", "Back / Forward"),
            ("Ctrl/Cmd + W", "Close Active Tab"),
            ("F2", "Rename Selected Entry"),
        ];
        div()
            .w(px(460.0))
            .p(px(18.0))
            .rounded(px(8.0))
            .bg(theme::OVERLAY)
            .border_1()
            .border_color(theme::BORDER_STRONG)
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_base()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child("Keyboard Shortcuts"),
                    )
                    .child(
                        icon_button("close-shortcuts", "x", false, self.theme).on_click(
                            cx.listener(|this, _, window, cx| {
                                this.dismiss_modal(window, cx);
                            }),
                        ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .children(rows.into_iter().map(|(keys, desc)| {
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .text_sm()
                            .child(div().text_color(theme::MUTED).child(desc))
                            .child(
                                div()
                                    .px(px(6.0))
                                    .py(px(2.0))
                                    .rounded(px(4.0))
                                    .bg(theme::SURFACE_2)
                                    .border_1()
                                    .border_color(theme::BORDER)
                                    .text_xs()
                                    .text_color(theme::ACCENT)
                                    .child(keys),
                            )
                    })),
            )
            .into_any_element()
    }

    fn render_toasts(&self) -> impl IntoElement {
        div()
            .absolute()
            .right(px(16.0))
            .bottom(px(34.0))
            .flex()
            .flex_col()
            .gap(px(6.0))
            .children(self.toasts.iter().map(|toast| {
                let (border, fg) = match toast.kind {
                    ToastKind::Info => (theme::BORDER_STRONG, theme::FG),
                    ToastKind::Success => (theme::SUCCESS, theme::SUCCESS),
                    ToastKind::Error => (theme::DANGER, theme::DANGER),
                };
                div()
                    .max_w(px(360.0))
                    .px(px(12.0))
                    .py(px(8.0))
                    .rounded(px(6.0))
                    .bg(theme::OVERLAY)
                    .border_1()
                    .border_color(border)
                    .text_xs()
                    .text_color(fg)
                    .child(toast.message.clone())
            }))
    }
}

/// Boot the application: load persisted state, register keybindings, and open the main window.
pub fn run() {
    let persisted = PersistedState::load();

    let app = gpui::Application::new().with_assets(NodusAssets);
    app.run(move |cx: &mut App| {
        bind_default_keys(cx);
        let initial_bounds = bounds(point(px(80.0), px(60.0)), size(px(1280.0), px(820.0)));
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(initial_bounds)),
                ..Default::default()
            },
            move |window, cx| cx.new(|cx| NodusRoot::new(persisted, window, cx)),
        )
        .unwrap();
        cx.activate(true);
    });
}

fn bind_default_keys(cx: &mut App) {
    use gpui::KeyBinding;

    cx.bind_keys([
        KeyBinding::new("secondary-o", OpenWorkspace, None),
        KeyBinding::new("secondary-n", NewNote, None),
        KeyBinding::new("secondary-shift-n", NewFolder, None),
        KeyBinding::new("secondary-s", Save, None),
        KeyBinding::new("secondary-shift-c", QuickCapture, None),
        KeyBinding::new("secondary-e", ToggleReading, None),
        KeyBinding::new("secondary-b", ToggleSidebar, None),
        KeyBinding::new("secondary-shift-b", ToggleBacklinks, None),
        KeyBinding::new("secondary-g", ToggleGraph, None),
        KeyBinding::new("secondary-t", SetTheme, None),
        KeyBinding::new("secondary-p", QuickSwitcher, None),
        KeyBinding::new("secondary-shift-p", CommandPalette, None),
        KeyBinding::new("secondary-shift-f", FindInWorkspace, None),
        KeyBinding::new("secondary-f", FindInNote, None),
        KeyBinding::new("secondary-h", ReplaceInNote, None),
        KeyBinding::new("secondary-w", CloseTab, None),
        KeyBinding::new("ctrl-tab", NextTab, None),
        KeyBinding::new("ctrl-shift-tab", PrevTab, None),
        KeyBinding::new("alt-left", NavigateBack, None),
        KeyBinding::new("alt-right", NavigateForward, None),
        KeyBinding::new("secondary-d", DailyNote, None),
        KeyBinding::new("f2", RenameSelected, None),
        KeyBinding::new("f1", ShowShortcuts, None),
        KeyBinding::new("escape", DismissOverlay, None),
        KeyBinding::new("secondary-\\", SplitVertical, None),
        KeyBinding::new("secondary--", SplitHorizontal, None),
        KeyBinding::new("secondary-shift-u", Unsplit, None),
        KeyBinding::new("ctrl-1", FocusPrimary, None),
        KeyBinding::new("ctrl-2", FocusSecondary, None),
        // Source editor bindings (active when the editor has focus).
        KeyBinding::new("secondary-z", EditorUndo, Some("NodusEditor")),
        KeyBinding::new("secondary-shift-z", EditorRedo, Some("NodusEditor")),
        KeyBinding::new("secondary-y", EditorRedo, Some("NodusEditor")),
        KeyBinding::new("enter", EditorInsertNewline, Some("NodusEditor")),
        KeyBinding::new("secondary-]", EditorIndent, Some("NodusEditor")),
        KeyBinding::new("secondary-[", EditorOutdent, Some("NodusEditor")),
        KeyBinding::new("secondary-b", EditorToggleBold, Some("NodusEditor")),
        KeyBinding::new("secondary-i", EditorToggleItalic, Some("NodusEditor")),
        KeyBinding::new("secondary-backtick", EditorToggleCode, Some("NodusEditor")),
        KeyBinding::new("left", EditorMoveLeft, Some("NodusEditor")),
        KeyBinding::new("right", EditorMoveRight, Some("NodusEditor")),
        KeyBinding::new("up", EditorMoveUp, Some("NodusEditor")),
        KeyBinding::new("down", EditorMoveDown, Some("NodusEditor")),
        KeyBinding::new("secondary-left", EditorMoveWordLeft, Some("NodusEditor")),
        KeyBinding::new("secondary-right", EditorMoveWordRight, Some("NodusEditor")),
        KeyBinding::new("home", EditorMoveHome, Some("NodusEditor")),
        KeyBinding::new("end", EditorMoveEnd, Some("NodusEditor")),
        KeyBinding::new("secondary-a", EditorSelectAll, Some("NodusEditor")),
        KeyBinding::new("backspace", EditorBackspace, Some("NodusEditor")),
        KeyBinding::new("delete", EditorDelete, Some("NodusEditor")),
        KeyBinding::new("secondary-c", EditorCopy, Some("NodusEditor")),
        KeyBinding::new("secondary-v", EditorPaste, Some("NodusEditor")),
        KeyBinding::new("secondary-x", EditorCut, Some("NodusEditor")),
        // Single-line TextField bindings
        KeyBinding::new("backspace", FieldBackspace, Some("NodusTextField")),
        KeyBinding::new("delete", FieldDelete, Some("NodusTextField")),
        KeyBinding::new("left", FieldLeft, Some("NodusTextField")),
        KeyBinding::new("right", FieldRight, Some("NodusTextField")),
        KeyBinding::new("shift-left", FieldSelectLeft, Some("NodusTextField")),
        KeyBinding::new("shift-right", FieldSelectRight, Some("NodusTextField")),
        KeyBinding::new("secondary-a", FieldSelectAll, Some("NodusTextField")),
        KeyBinding::new("home", FieldHome, Some("NodusTextField")),
        KeyBinding::new("end", FieldEnd, Some("NodusTextField")),
        KeyBinding::new("secondary-v", FieldPaste, Some("NodusTextField")),
        KeyBinding::new("secondary-c", FieldCopy, Some("NodusTextField")),
        KeyBinding::new("secondary-x", FieldCut, Some("NodusTextField")),
        KeyBinding::new("enter", FieldSubmit, Some("NodusTextField")),
        KeyBinding::new("escape", FieldCancel, Some("NodusTextField")),
    ]);
}

fn render_backlinks_panel(backlinks: &[crate::backlinks::Backlink]) -> AnyElement {
    div()
        .mt(px(12.0))
        .pt(px(8.0))
        .border_t_1()
        .border_color(theme::BORDER)
        .flex()
        .flex_col()
        .gap(px(4.0))
        .child(
            div()
                .text_xs()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(theme::MUTED)
                .child("Backlinks"),
        )
        .children(backlinks.iter().map(render_backlink_row))
        .into_any_element()
}

#[cfg(windows)]
fn local_date_string() -> String {
    let mut local: windows_sys::Win32::Foundation::SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe { windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut local) };
    format!("{:04}-{:02}-{:02}", local.wYear, local.wMonth, local.wDay)
}

#[cfg(unix)]
fn local_date_string() -> String {
    let timestamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as libc::time_t;
    let mut local = std::mem::MaybeUninit::<libc::tm>::uninit();
    unsafe { libc::localtime_r(&timestamp, local.as_mut_ptr()) };
    let local = unsafe { local.assume_init() };
    format!(
        "{:04}-{:02}-{:02}",
        local.tm_year + 1900,
        local.tm_mon + 1,
        local.tm_mday
    )
}

#[cfg(not(any(windows, unix)))]
fn local_date_string() -> String {
    let days = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
        / 86_400;
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let mut year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    year += i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

fn code_fence_language(path: &str) -> &'static str {
    match path
        .rsplit('.')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "rs" => "rust",
        "ts" | "tsx" => "typescript",
        "js" | "jsx" => "javascript",
        "py" => "python",
        "go" => "go",
        "java" => "java",
        "kt" | "kts" => "kotlin",
        "c" | "h" => "c",
        "cc" | "cpp" | "cxx" | "hpp" => "cpp",
        "cs" => "csharp",
        "json" => "json",
        "toml" => "toml",
        "yaml" | "yml" => "yaml",
        "sh" | "bash" | "zsh" => "bash",
        "html" => "html",
        "css" => "css",
        "sql" => "sql",
        _ => "text",
    }
}

fn render_markdown_preview(
    note: &NoteId,
    markdown: &str,
    root: &Path,
    cx: &mut Context<NodusRoot>,
) -> impl IntoElement {
    let parent = note.as_path().parent().unwrap_or_else(|| Path::new(""));
    let mut blocks = Vec::new();
    let mut code_block: Option<(String, Vec<String>)> = None;
    // Cap the rendered preview so a very long note cannot build an unbounded
    // element tree on every frame. The source editor remains the full surface.
    const MAX_PREVIEW_LINES: usize = 500;
    for (index, line) in markdown.lines().enumerate() {
        if index >= MAX_PREVIEW_LINES {
            code_block = None;
            blocks.push(
                div()
                    .py(px(8.0))
                    .text_xs()
                    .text_color(theme::MUTED)
                    .child(format!(
                        "… showing first {MAX_PREVIEW_LINES} lines; open Source mode to read the rest."
                    ))
                    .into_any_element(),
            );
            break;
        }
        let trimmed = line.trim();
        if let Some((_, lines)) = &mut code_block {
            if trimmed.starts_with("```") {
                let (language, lines) = code_block.take().expect("code block is open");
                blocks.push(render_code_block(&language, &lines));
            } else {
                lines.push(line.to_string());
            }
            continue;
        }
        if let Some(language) = trimmed.strip_prefix("```") {
            code_block = Some((language.trim().to_string(), Vec::new()));
            continue;
        }
        if trimmed.is_empty() {
            blocks.push(div().h(px(8.0)).into_any_element());
            continue;
        }
        if let Some(target) = wiki_image_target(trimmed) {
            if let Some(path) = crate::workspace::safe_join(root, &parent.join(target))
                .ok()
                .filter(|path| path.is_file())
            {
                blocks.push(
                    div()
                        .py(px(8.0))
                        .child(img(path).max_w(px(760.0)).max_h(px(520.0)).rounded(px(6.0)))
                        .into_any_element(),
                );
                continue;
            }
        }
        if let Some((alt, target)) = markdown_image_target(trimmed) {
            if let Some(path) = crate::workspace::safe_join(root, &parent.join(target))
                .ok()
                .filter(|path| path.is_file())
            {
                blocks.push(
                    div()
                        .py(px(8.0))
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(img(path).max_w(px(760.0)).max_h(px(520.0)).rounded(px(6.0)))
                        .when(!alt.is_empty(), |el| {
                            el.child(div().text_xs().text_color(theme::DIM).child(alt))
                        })
                        .into_any_element(),
                );
                continue;
            }
        }
        let heading_level = trimmed.chars().take_while(|ch| *ch == '#').count().min(6);
        let content = trimmed.trim_start_matches('#').trim();
        let mut line_el = div()
            .w_full()
            .py(px(if heading_level > 0 { 10.0 } else { 5.0 }))
            .text_color(theme::FG);
        if heading_level > 0 {
            let size = match heading_level {
                1 => 32.0,
                2 => 25.0,
                3 => 21.0,
                4 => 18.0,
                _ => 16.0,
            };
            line_el = line_el
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_size(px(size));
        } else if trimmed.starts_with("- ") || trimmed.starts_with("* ") {
            line_el = line_el.child(
                div()
                    .flex()
                    .child("•  ")
                    .child(render_preview_text(&trimmed[2..], cx)),
            );
            blocks.push(line_el.into_any_element());
            continue;
        } else {
            line_el = line_el.text_base().line_height(px(27.0));
        }
        blocks.push(
            div()
                .id(("preview-line", index))
                .child(line_el.child(render_preview_text(&simplify_preview_line(content), cx)))
                .into_any_element(),
        );
    }
    if let Some((language, lines)) = code_block {
        blocks.push(render_code_block(&language, &lines));
    }
    div()
        .id("markdown-preview-scroll")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .items_center()
        .p(px(32.0))
        .child(
            div()
                .w_full()
                .max_w(px(780.0))
                .flex()
                .flex_col()
                .children(blocks),
        )
}

fn render_preview_text(text: &str, cx: &mut Context<NodusRoot>) -> AnyElement {
    let mut parts = Vec::new();
    let mut cursor = 0;
    while let Some(open_relative) = text[cursor..].find("[[") {
        let open = cursor + open_relative;
        let Some(close_relative) = text[open + 2..].find("]]") else {
            break;
        };
        let close = open + 2 + close_relative;
        if open > cursor {
            parts.push(
                div()
                    .child(text[cursor..open].to_owned())
                    .into_any_element(),
            );
        }
        let raw_target = &text[open + 2..close];
        let label = raw_target
            .split_once('|')
            .map(|(_, label)| label)
            .unwrap_or(raw_target)
            .to_owned();
        let target = raw_target
            .split(['|', '#'])
            .next()
            .unwrap_or(raw_target)
            .to_owned();
        parts.push(
            div()
                .id(("preview-wikilink", parts.len()))
                .text_color(theme::WIKILINK)
                .cursor_pointer()
                .hover(|s| s.underline())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.follow_wikilink(&target, cx);
                }))
                .child(label)
                .into_any_element(),
        );
        cursor = close + 2;
    }
    if cursor < text.len() {
        parts.push(div().child(text[cursor..].to_owned()).into_any_element());
    }
    if parts.is_empty() {
        div().child(text.to_owned()).into_any_element()
    } else {
        div().flex().flex_wrap().children(parts).into_any_element()
    }
}

fn render_code_block(language: &str, lines: &[String]) -> AnyElement {
    div()
        .w_full()
        .my(px(10.0))
        .rounded(px(7.0))
        .bg(theme::CODE_BG)
        .border_1()
        .border_color(theme::BORDER)
        .overflow_hidden()
        .child(
            div()
                .h(px(30.0))
                .px(px(14.0))
                .flex()
                .items_center()
                .border_b_1()
                .border_color(theme::BORDER)
                .text_xs()
                .text_color(theme::DIM)
                .child(if language.is_empty() {
                    "CODE".to_string()
                } else {
                    language.to_string()
                }),
        )
        .child(
            div()
                .px(px(15.0))
                .py(px(12.0))
                .flex()
                .flex_col()
                .children(lines.iter().map(|line| {
                    div()
                        .min_h(px(22.0))
                        .font_family(theme::MONO_FONT)
                        .text_sm()
                        .text_color(theme::FG)
                        .child(if line.is_empty() {
                            " ".to_string()
                        } else {
                            line.clone()
                        })
                        .into_any_element()
                })),
        )
        .into_any_element()
}

fn wiki_image_target(line: &str) -> Option<&str> {
    let inner = line
        .strip_prefix("![[")?
        .strip_suffix("]] ")
        .or_else(|| line.strip_prefix("![[")?.strip_suffix("]]"))?;
    Some(inner.split(['|', '#']).next().unwrap_or(inner).trim())
}

fn markdown_image_target(line: &str) -> Option<(String, &str)> {
    let rest = line.strip_prefix("![")?;
    let close_alt = rest.find("](")?;
    let end = rest[close_alt + 2..].find(')')? + close_alt + 2;
    Some((
        rest[..close_alt].to_string(),
        rest[close_alt + 2..end].trim(),
    ))
}

fn simplify_preview_line(line: &str) -> String {
    line.replace("**", "")
        .replace("__", "")
        .replace("~~", "")
        .replace('`', "")
}

fn load_extensions() -> TemplateCatalog {
    let Some(config) = dirs::config_dir() else {
        return TemplateCatalog::default();
    };
    let directory = config.join("Nodus").join("extensions");
    if let Err(error) = std::fs::create_dir_all(&directory) {
        eprintln!(
            "could not create extension directory {}: {error}",
            directory.display()
        );
        return TemplateCatalog::default();
    }
    match crate::extensions::load_from(&directory) {
        Ok(catalog) => catalog,
        Err(error) => {
            eprintln!("could not load extension templates: {error}");
            TemplateCatalog::default()
        }
    }
}

fn render_backlink_row(bl: &crate::backlinks::Backlink) -> AnyElement {
    div()
        .px(px(8.0))
        .py(px(4.0))
        .rounded(px(4.0))
        .bg(theme::SURFACE_2)
        .border_1()
        .border_color(theme::BORDER)
        .flex()
        .flex_col()
        .gap(px(2.0))
        .cursor_pointer()
        .hover(|s| s.bg(theme::SURFACE_HOVER))
        .child(
            div()
                .text_sm()
                .text_color(theme::FG)
                .child(bl.source.title()),
        )
        .child(
            div()
                .text_xs()
                .text_color(theme::MUTED)
                .child(bl.snippet.clone()),
        )
        .into_any_element()
}
