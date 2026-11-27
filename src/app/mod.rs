//! Application shell: window root, workspace lifecycle, tabs, navigation, modals, and toasts.

pub mod actions;
pub mod assets;
pub mod components;
pub mod editor;
pub mod sidebar;
pub mod state;
pub mod text_field;
pub mod theme;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Context, Entity, FocusHandle, Focusable, MouseButton, MouseMoveEvent,
    MouseUpEvent, PathBuilder, PathPromptOptions, Render, SharedString, Subscription, Window,
    WindowBounds, WindowOptions, bounds, canvas, div, img, point, prelude::*, px, size,
};

use crate::app::actions::*;
use crate::app::assets::{NodusAssets, icon};
use crate::app::components::{empty_state, icon_button, primary_button, secondary_button};
use crate::app::editor::NoteEditor;
use crate::app::sidebar::render_sidebar;
use crate::app::state::{
    ImageTab, ModalKind, NavigationHistory, NoteTab, SidebarMode, TabItem, TabKey, Toast,
    ToastKind, TreeRow, WorkspaceIntent, WorkspaceRuntime, WorkspaceSetup, ancestor_folders,
    flatten_tree,
};
use crate::app::text_field::{TextField, TextFieldEvent};
use crate::graph::{Graph, layout as graph_layout};
use crate::index::NoteIndex;
use crate::notes::NoteId;
use crate::persistence::{AppState as PersistedState, SessionState, reconcile_session};
use crate::workspace::{
    FileKind, Workspace, create_folder, create_note, create_note_with_contents, delete_entry,
    modified_time, open_external, read_note, rename_entry,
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
    pub selected_entry: Option<PathBuf>,
    pub sidebar_mode: SidebarMode,
    pub selected_tag: Option<String>,
    pub search_query: String,
    pub search_field: Entity<TextField>,
    pub search_subscription: Option<Subscription>,
    pub sidebar_open: bool,
    pub sidebar_width: f32,
    pub resizing_sidebar: bool,
    pub backlinks_open: bool,
    pub graph_open: bool,
    pub graph_local: bool,
    pub modal: Option<ModalKind>,
    pub modal_field: Option<Entity<TextField>>,
    pub modal_subscription: Option<Subscription>,
    pub toasts: Vec<Toast>,
    pub next_toast_id: u64,
    pub focus_handle: FocusHandle,
}

impl Focusable for NodusRoot {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl NodusRoot {
    pub fn new(persisted: PersistedState, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let initial_workspace = persisted
            .last_workspace
            .clone()
            .filter(|path| path.is_dir());

        let search_field = cx.new(|cx| TextField::new("Search notes...", cx));
        let search_subscription = cx.subscribe_in(
            &search_field,
            window,
            |this, _, event: &TextFieldEvent, _, cx| {
                if let TextFieldEvent::Changed(value) = event {
                    this.search_query = value.clone();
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
            selected_entry: None,
            sidebar_mode: SidebarMode::Files,
            selected_tag: None,
            search_query: String::new(),
            search_field,
            search_subscription: Some(search_subscription),
            sidebar_open: true,
            sidebar_width: 268.0,
            resizing_sidebar: false,
            backlinks_open: true,
            graph_open: false,
            graph_local: false,
            modal: None,
            modal_field: None,
            modal_subscription: None,
            toasts: Vec::new(),
            next_toast_id: 1,
            focus_handle: cx.focus_handle(),
        };

        window.set_window_title("Nodus");
        if let Some(path) = initial_workspace {
            root.load_workspace_async(path, false, window, cx);
        }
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

    pub fn load_workspace_async(
        &mut self,
        path: PathBuf,
        create_if_missing: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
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
                    let index = NoteIndex::build(notes);
                    Ok::<WorkspaceRuntime, anyhow::Error>(WorkspaceRuntime {
                        workspace,
                        index,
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
                        Ok(Some((
                            WorkspaceRuntime {
                                index: NoteIndex::build(notes),
                                workspace,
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
                            Ok::<WorkspaceRuntime, anyhow::Error>(WorkspaceRuntime {
                                index: NoteIndex::build(notes),
                                workspace,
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
        self.search_query.clear();
        self.search_field
            .update(cx, |field, cx| field.set_text("", false, cx));
        self.sidebar_width = session.sidebar_width;
        self.backlinks_open = session.backlinks_open;
        self.graph_open = session.graph_open;
        self.runtime = Some(runtime);
        self.rebuild_tree_rows();

        let tabs_to_open = std::mem::take(&mut session.tabs);
        let active_to_restore = session.active.take();
        let reading_mode = session.reading;

        for note in tabs_to_open {
            self.open_note_internal(note, reading_mode, false, cx);
        }
        if let Some(active) = active_to_restore {
            self.open_note_internal(active, reading_mode, true, cx);
        }
        if unreadable_count > 0 {
            self.push_toast(
                ToastKind::Info,
                format!("{unreadable_count} non-UTF-8 Markdown file(s) skipped from index"),
                cx,
            );
        }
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

        let session = SessionState {
            tabs,
            active,
            reading,
            sidebar_width: self.sidebar_width,
            backlinks_open: self.backlinks_open,
            graph_open: self.graph_open,
        };
        let mut persisted = self.persisted.lock().unwrap();
        persisted.set_session(root_path, session);
        let _ = persisted.save();
    }

    pub fn open_note(
        &mut self,
        note: NoteId,
        record_history: bool,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let default_reading = self
            .active_tab_item()
            .and_then(|t| t.note())
            .is_some_and(|n| n.reading);
        self.open_note_internal(note, default_reading, record_history, cx);
        self.save_session_state();
        cx.notify();
    }

    fn open_note_internal(
        &mut self,
        note: NoteId,
        default_reading: bool,
        record_history: bool,
        cx: &mut Context<Self>,
    ) {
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
        let abs = runtime.workspace.note_path(&note);
        match read_note(&abs) {
            Ok(text) => {
                let mtime = modified_time(&abs);
                let editor = cx.new(|cx| NoteEditor::new(text, cx));
                let mut note_tab = NoteTab {
                    note: note.clone(),
                    editor: Some(editor),
                    disk_mtime: mtime,
                    reading: default_reading,
                    conflict: None,
                    pending_scroll_line: None,
                    last_edit_at: None,
                };
                self.open_tabs.push(TabItem::Note(note_tab));
                self.active_tab = Some(key);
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
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.sidebar_mode = mode;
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
                TextFieldEvent::Changed(_) => {
                    if matches!(&this.modal, Some(ModalKind::QuickSwitcher)) {
                        cx.notify();
                    }
                }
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
        if matches!(&modal, ModalKind::QuickSwitcher) {
            let result = self.runtime.as_ref().and_then(|rt| {
                rt.index
                    .search(&value, 1)
                    .into_iter()
                    .next()
                    .map(|hit| hit.note)
            });
            if let Some(note) = result {
                self.dismiss_modal(window, cx);
                self.open_note(note, true, window, cx);
            } else if !value.trim().is_empty() {
                self.dismiss_modal(window, cx);
                self.open_text_modal(
                    ModalKind::NewNote {
                        parent: PathBuf::new(),
                    },
                    "Note title",
                    value.trim(),
                    true,
                    window,
                    cx,
                );
            } else {
                self.dismiss_modal(window, cx);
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
                runtime.index = NoteIndex::build(notes);
                runtime.unreadable = unreadable;
                runtime.workspace = ws;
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
        self.save_session_state();
        cx.notify();
    }

    pub fn toggle_reading(
        &mut self,
        _: &ToggleReading,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(tab) = self.active_tab_item_mut()
            && let Some(note_tab) = tab.note_mut()
        {
            note_tab.reading = !note_tab.reading;
            self.save_session_state();
            cx.notify();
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

    pub fn open_quick_switcher(
        &mut self,
        _: &QuickSwitcher,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_text_modal(
            ModalKind::QuickSwitcher,
            "Search or create a note...",
            "",
            false,
            window,
            cx,
        );
    }

    pub fn open_daily_note(&mut self, _: &DailyNote, window: &mut Window, cx: &mut Context<Self>) {
        let Some(runtime) = &self.runtime else {
            return;
        };
        let date = local_date_string();
        let target = format!("Daily/{date}.md");
        let root = runtime.workspace.root().to_path_buf();
        let note = crate::notes::NoteId::parse(&target).expect("generated date path is valid");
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

    pub fn find_in_workspace(
        &mut self,
        _: &FindInWorkspace,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.sidebar_open = true;
        self.sidebar_mode = SidebarMode::Search;
        self.search_field.read(cx).focus(window);
        cx.notify();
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
}

impl Render for NodusRoot {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .bg(theme::BG)
            .text_color(theme::FG)
            .key_context("NodusRoot")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::open_workspace_action))
            .on_action(cx.listener(Self::create_workspace_action))
            .on_action(cx.listener(Self::refresh_workspace))
            .on_action(cx.listener(Self::open_new_note_modal))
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
            .on_action(cx.listener(Self::toggle_reading))
            .on_action(cx.listener(Self::open_quick_switcher))
            .on_action(cx.listener(Self::open_daily_note))
            .on_action(cx.listener(Self::find_in_workspace))
            .on_action(cx.listener(Self::show_command_palette))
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
            .relative()
            .flex()
            .flex_col()
            .child(self.render_header(cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .when(self.sidebar_open, |el| {
                        el.child(render_sidebar(self, window, cx))
                    })
                    .child(self.render_main_area(cx)),
            )
            .child(self.render_status_bar(cx))
            .when_some(self.modal.clone(), |el, modal| {
                el.child(self.render_modal(modal, cx))
            })
            .when(!self.toasts.is_empty(), |el| el.child(self.render_toasts()))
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

        div()
            .h(px(theme::HEADER_HEIGHT))
            .px(px(10.0))
            .bg(theme::SURFACE)
            .border_b_1()
            .border_color(theme::BORDER)
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        icon_button("hdr-sidebar", "sidebar", self.sidebar_open).on_click(
                            cx.listener(|this, _, window, cx| {
                                this.toggle_sidebar(&ToggleSidebar, window, cx);
                            }),
                        ),
                    )
                    .child(
                        div()
                            .id("hdr-workspace-switcher")
                            .px(px(8.0))
                            .py(px(4.0))
                            .rounded(px(5.0))
                            .bg(theme::SURFACE_2)
                            .border_1()
                            .border_color(theme::BORDER)
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .cursor_pointer()
                            .hover(|s| s.bg(theme::SURFACE_HOVER))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.modal = Some(ModalKind::WorkspaceSwitcher);
                                this.modal_field = None;
                                cx.notify();
                            }))
                            .child(icon("workspace", 13.0, theme::ACCENT))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme::FG)
                                    .child(ws_name),
                            ),
                    )
                    .child(
                        icon_button("hdr-back", "arrow-left", self.history.can_back()).on_click(
                            cx.listener(|this, _, window, cx| {
                                this.navigate_back(&NavigateBack, window, cx);
                            }),
                        ),
                    )
                    .child(
                        icon_button("hdr-forward", "arrow-right", self.history.can_forward())
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.navigate_forward(&NavigateForward, window, cx);
                            })),
                    ),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(theme::MUTED)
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
                        el.child(
                            div()
                                .id("hdr-reading-toggle")
                                .px(px(8.0))
                                .py(px(4.0))
                                .rounded(px(5.0))
                                .bg(if is_reading {
                                    theme::ACCENT_SOFT
                                } else {
                                    theme::SURFACE_2
                                })
                                .border_1()
                                .border_color(if is_reading {
                                    theme::ACCENT_DIM
                                } else {
                                    theme::BORDER
                                })
                                .flex()
                                .items_center()
                                .gap(px(5.0))
                                .text_xs()
                                .text_color(if is_reading {
                                    theme::ACCENT
                                } else {
                                    theme::MUTED
                                })
                                .cursor_pointer()
                                .hover(|s| s.bg(theme::SURFACE_HOVER))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.toggle_reading(&ToggleReading, window, cx);
                                }))
                                .child(icon(
                                    if is_reading { "edit" } else { "book-open" },
                                    13.0,
                                    if is_reading {
                                        theme::ACCENT
                                    } else {
                                        theme::MUTED
                                    },
                                ))
                                .child(if is_reading { "Source" } else { "Reading" }),
                        )
                    })
                    .child(
                        icon_button("hdr-backlinks", "link", self.backlinks_open).on_click(
                            cx.listener(|this, _, window, cx| {
                                this.toggle_backlinks(&ToggleBacklinks, window, cx);
                            }),
                        ),
                    )
                    .child(
                        icon_button("hdr-graph", "network", self.graph_open).on_click(cx.listener(
                            |this, _, window, cx| {
                                this.toggle_graph(&ToggleGraph, window, cx);
                            },
                        )),
                    )
                    .child(icon_button("hdr-help", "help", false).on_click(cx.listener(
                        |this, _, window, cx| {
                            this.show_shortcuts(&ShowShortcuts, window, cx);
                        },
                    ))),
            )
    }

    fn render_main_area(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .bg(theme::BG)
            .when(!self.open_tabs.is_empty(), |el| {
                el.child(self.render_tab_bar(cx))
            })
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .child(self.render_active_content(cx))
                    .when(
                        self.backlinks_open && !self.graph_open && self.active_note().is_some(),
                        |el| el.child(self.render_backlinks(cx)),
                    ),
            )
    }

    fn render_backlinks(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(note) = self.active_note() else {
            return div().into_any_element();
        };
        let Some(runtime) = &self.runtime else {
            return div().into_any_element();
        };
        let backlinks = runtime.index.backlinks(note).to_vec();
        let outgoing = runtime.index.outgoing(note).to_vec();
        div()
            .w(px(270.0))
            .h_full()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .overflow_hidden()
            .border_l_1()
            .border_color(theme::BORDER)
            .bg(theme::SURFACE)
            .child(
                div()
                    .h(px(38.0))
                    .px(px(12.0))
                    .border_b_1()
                    .border_color(theme::BORDER)
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme::FG)
                            .child("Links"),
                    )
                    .child(div().text_xs().text_color(theme::DIM).child(format!(
                        "{} in · {} out",
                        backlinks.len(),
                        outgoing.len()
                    ))),
            )
            .child(
                div()
                    .id("backlinks-list")
                    .flex_1()
                    .overflow_y_scroll()
                    .p(px(8.0))
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        div()
                            .px(px(4.0))
                            .py(px(4.0))
                            .text_xs()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme::MUTED)
                            .child("Linked mentions"),
                    )
                    .when(backlinks.is_empty(), |el| {
                        el.child(
                            div()
                                .px(px(5.0))
                                .py(px(4.0))
                                .text_xs()
                                .text_color(theme::DIM)
                                .child("No notes link here yet."),
                        )
                    })
                    .children(backlinks.into_iter().enumerate().map(|(idx, backlink)| {
                        let source = backlink.source.clone();
                        div()
                            .id(("backlink", idx))
                            .px(px(7.0))
                            .py(px(6.0))
                            .rounded(px(4.0))
                            .flex()
                            .flex_col()
                            .gap(px(3.0))
                            .cursor_pointer()
                            .hover(|s| s.bg(theme::SURFACE_HOVER))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.open_note(source.clone(), true, window, cx)
                            }))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme::LINK)
                                    .child(backlink.source.title()),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme::DIM)
                                    .child(backlink.snippet),
                            )
                    }))
                    .child(
                        div()
                            .px(px(4.0))
                            .py(px(6.0))
                            .text_xs()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme::MUTED)
                            .child("Outgoing links"),
                    )
                    .children(outgoing.into_iter().enumerate().filter_map(|(idx, link)| {
                        let target = link.resolution.note()?.clone();
                        let target_title = target.title();
                        Some(
                            div()
                                .id(("outgoing", idx))
                                .px(px(7.0))
                                .py(px(5.0))
                                .rounded(px(4.0))
                                .text_xs()
                                .text_color(theme::LINK)
                                .cursor_pointer()
                                .hover(|s| s.bg(theme::SURFACE_HOVER))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.open_note(target.clone(), true, window, cx)
                                }))
                                .child(target_title),
                        )
                    })),
            )
            .into_any_element()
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

    fn render_active_content(&self, cx: &mut Context<Self>) -> AnyElement {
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
            Some(TabItem::Note(note_tab)) => {
                let Some(editor) = note_tab.editor.as_ref() else {
                    return div().into_any_element();
                };
                if note_tab.reading {
                    let text = editor.read(cx).text().to_string();
                    let root = self
                        .runtime
                        .as_ref()
                        .unwrap()
                        .workspace
                        .root()
                        .to_path_buf();
                    return render_markdown_preview(&note_tab.note, &text, &root)
                        .into_any_element();
                }
                div()
                    .flex_1()
                    .min_h_0()
                    .child(editor.clone())
                    .into_any_element()
            }
            None => empty_state(
                "file-text",
                "Select or create a note",
                "Pick a note from the file explorer or press Ctrl+N to create a new Markdown note.",
                vec![
                    primary_button("empty-new-note", "New Note")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open_new_note_modal(&NewNote, window, cx);
                        }))
                        .into_any_element(),
                ],
            )
            .into_any_element(),
        }
    }

    fn render_graph_view(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let runtime = self.runtime.as_ref().expect("graph requires a workspace");
        let mut graph = Graph::build(runtime.index.links());
        if self.graph_local {
            if let Some(note) = self.active_note() {
                graph = graph.local(note, 2);
            }
        }
        if graph.nodes.len() > 220 {
            graph.nodes.truncate(220);
            let visible: HashSet<_> = graph.nodes.iter().map(|node| node.note.clone()).collect();
            graph
                .edges
                .retain(|edge| visible.contains(&edge.source) && visible.contains(&edge.target));
        }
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
        let layout = graph_layout(&graph, GRAPH_SIZE, 100);
        let positions = layout.positions.clone();
        let edge_positions = graph
            .edges
            .iter()
            .filter_map(|edge| Some((positions.get(&edge.source)?, positions.get(&edge.target)?)))
            .map(|(a, b)| (a.x, a.y, b.x, b.y))
            .collect::<Vec<_>>();
        let nodes = graph
            .nodes
            .iter()
            .map(|node| {
                (
                    node.note.clone(),
                    node.title.clone(),
                    node.degree,
                    positions.get(&node.note).copied(),
                )
            })
            .collect::<Vec<_>>();
        let local = self.graph_local;
        let graph_title = if local { "Local graph" } else { "Graph view" };
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(
                div()
                    .h(px(42.0))
                    .px(px(14.0))
                    .border_b_1()
                    .border_color(theme::BORDER)
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(icon("network", 15.0, theme::ACCENT))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme::FG)
                                    .child(graph_title),
                            )
                            .child(div().text_xs().text_color(theme::DIM).child(format!(
                                "{} notes · {} links",
                                graph.nodes.len(),
                                graph.edges.len()
                            ))),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(6.0))
                            .child(
                                secondary_button("graph-local", "Local").on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.graph_local = true;
                                        cx.notify();
                                    },
                                )),
                            )
                            .child(secondary_button("graph-global", "Global").on_click(
                                cx.listener(|this, _, _, cx| {
                                    this.graph_local = false;
                                    cx.notify();
                                }),
                            ))
                            .child(icon_button("graph-close", "x", false).on_click(cx.listener(
                                |this, _, window, cx| this.toggle_graph(&ToggleGraph, window, cx),
                            ))),
                    ),
            )
            .child(
                div()
                    .id("graph-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_scroll()
                    .p(px(20.0))
                    .child(
                        div()
                            .relative()
                            .w(px(GRAPH_SIZE))
                            .h(px(GRAPH_SIZE))
                            .mx_auto()
                            .rounded(px(10.0))
                            .bg(theme::BG)
                            .child(
                                canvas(
                                    |_, _, _| (),
                                    move |bounds, _, window, _| {
                                        for (x1, y1, x2, y2) in &edge_positions {
                                            let mut path = PathBuilder::stroke(px(1.2));
                                            path.move_to(point(
                                                bounds.origin.x + px(*x1),
                                                bounds.origin.y + px(*y1),
                                            ));
                                            path.line_to(point(
                                                bounds.origin.x + px(*x2),
                                                bounds.origin.y + px(*y2),
                                            ));
                                            if let Ok(path) = path.build() {
                                                window.paint_path(path, theme::BORDER_STRONG);
                                            }
                                        }
                                    },
                                )
                                .size_full(),
                            )
                            .children(nodes.into_iter().enumerate().filter_map(
                                |(idx, (note, title, degree, pos))| {
                                    let pos = pos?;
                                    let left = (pos.x - 54.0).clamp(0.0, GRAPH_SIZE - 112.0);
                                    let top = (pos.y - 15.0).clamp(0.0, GRAPH_SIZE - 34.0);
                                    Some(
                                        div()
                                            .id(("graph-node", idx))
                                            .absolute()
                                            .left(px(left))
                                            .top(px(top))
                                            .max_w(px(140.0))
                                            .px(px(8.0))
                                            .py(px(5.0))
                                            .rounded(px(6.0))
                                            .bg(theme::SURFACE_2)
                                            .border_1()
                                            .border_color(if self.active_note() == Some(&note) {
                                                theme::ACCENT
                                            } else {
                                                theme::BORDER
                                            })
                                            .cursor_pointer()
                                            .hover(|s| s.bg(theme::SURFACE_HOVER))
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.open_note(note.clone(), true, window, cx)
                                            }))
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(theme::FG)
                                                    .overflow_hidden()
                                                    .whitespace_nowrap()
                                                    .child(title),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(theme::DIM)
                                                    .child(format!("{degree} links")),
                                            ),
                                    )
                                },
                            )),
                    ),
            )
    }

    fn render_welcome_screen(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let recents = self.persisted.lock().unwrap().recent_workspaces.clone();
        let setup_content = match &self.workspace_setup {
            WorkspaceSetup::Welcome => None,
            WorkspaceSetup::Scanning { path, intent, .. } => Some((
                "Checking workspace".to_string(),
                format!(
                    "{} · {}…",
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
                    "{} · {}",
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
                        panel.child(secondary_button("setup-cancel-scan", "Cancel").on_click(
                            cx.listener(|this, _, _, cx| {
                                this.setup_request = this.setup_request.wrapping_add(1);
                                this.workspace_setup = WorkspaceSetup::Welcome;
                                cx.notify();
                            }),
                        ))
                    } else {
                        panel
                    }
                } else {
                    let primary = match intent.as_ref() {
                        Some(WorkspaceIntent::Create) => {
                            primary_button("setup-confirm-create", "Create Workspace").on_click(
                                cx.listener(|this, _, window, cx| {
                                    this.confirm_setup(window, cx);
                                }),
                            )
                        }
                        Some(WorkspaceIntent::Open) => {
                            primary_button("setup-confirm-open", "Open Workspace").on_click(
                                cx.listener(|this, _, window, cx| {
                                    this.confirm_setup(window, cx);
                                }),
                            )
                        }
                        None => primary_button("setup-retry-open", "Choose a workspace folder")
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
                                    secondary_button("setup-retry-create", "Create a workspace")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.workspace_setup = WorkspaceSetup::Welcome;
                                            this.prompt_create_workspace(window, cx);
                                        })),
                                )
                            })
                            .child(secondary_button("setup-back", "Back").on_click(cx.listener(
                                |this, _, _, cx| {
                                    this.setup_request = this.setup_request.wrapping_add(1);
                                    this.workspace_setup = WorkspaceSetup::Welcome;
                                    cx.notify();
                                },
                            ))),
                    )
                };
                panel.into_any_element()
            } else {
                empty_state(
                    "nodus-mark",
                    "Welcome to Nodus",
                    "No account needed. Your notes stay in Markdown files on your device.",
                    vec![
                        primary_button("welcome-open", "Open Workspace")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.prompt_open_workspace(window, cx);
                            }))
                            .into_any_element(),
                        secondary_button("welcome-create", "Create Workspace")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.prompt_create_workspace(window, cx);
                            }))
                            .into_any_element(),
                    ],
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
        let content: AnyElement = match modal {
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
                        .child(secondary_button("modal-cancel-del", "Cancel").on_click(
                            cx.listener(|this, _, window, cx| {
                                this.dismiss_modal(window, cx);
                            }),
                        ))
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
            ModalKind::QuickSwitcher => self.render_quick_switcher(cx),
            ModalKind::CommandPalette => self.render_command_palette(cx),
            ModalKind::ShortcutsHelp => self.render_shortcuts_modal(cx),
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
                        secondary_button("modal-cancel", "Cancel").on_click(cx.listener(
                            |this, _, window, cx| {
                                this.dismiss_modal(window, cx);
                            },
                        )),
                    )
                    .child(
                        primary_button("modal-confirm", confirm_label).on_click(cx.listener(
                            |this, _, window, cx| {
                                if let Some(field) = &this.modal_field {
                                    let val = field.read(cx).text().to_string();
                                    this.handle_modal_submit(val, window, cx);
                                }
                            },
                        )),
                    ),
            )
            .into_any_element()
    }

    fn render_command_palette(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .w(px(420.0))
            .p(px(14.0))
            .rounded(px(9.0))
            .bg(theme::OVERLAY)
            .border_1()
            .border_color(theme::BORDER_STRONG)
            .flex()
            .flex_col()
            .gap(px(7.0))
            .child(
                div()
                    .px(px(4.0))
                    .py(px(3.0))
                    .text_sm()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(theme::FG)
                    .child("Commands"),
            )
            .child(
                secondary_button("command-new-note", "Create a new note").on_click(cx.listener(
                    |this, _, window, cx| {
                        this.dismiss_modal(window, cx);
                        this.open_new_note_modal(&NewNote, window, cx);
                    },
                )),
            )
            .child(
                secondary_button("command-daily-note", "Open today's daily note").on_click(
                    cx.listener(|this, _, window, cx| {
                        this.modal = None;
                        this.open_daily_note(&DailyNote, window, cx);
                    }),
                ),
            )
            .child(
                secondary_button("command-search", "Search workspace").on_click(cx.listener(
                    |this, _, window, cx| {
                        this.modal = None;
                        this.find_in_workspace(&FindInWorkspace, window, cx);
                    },
                )),
            )
            .child(
                secondary_button("command-graph", "Toggle graph view").on_click(cx.listener(
                    |this, _, window, cx| {
                        this.modal = None;
                        this.toggle_graph(&ToggleGraph, window, cx);
                    },
                )),
            )
            .child(
                secondary_button("command-reading", "Toggle reading mode").on_click(cx.listener(
                    |this, _, window, cx| {
                        this.modal = None;
                        this.toggle_reading(&ToggleReading, window, cx);
                    },
                )),
            )
            .into_any_element()
    }

    fn render_quick_switcher(&self, cx: &mut Context<Self>) -> AnyElement {
        let query = self
            .modal_field
            .as_ref()
            .map(|field| field.read(cx).text().to_string())
            .unwrap_or_default();
        let results = self
            .runtime
            .as_ref()
            .map(|rt| {
                if query.trim().is_empty() {
                    rt.workspace
                        .notes()
                        .iter()
                        .take(16)
                        .map(|note| (note.clone(), note.title()))
                        .collect::<Vec<_>>()
                } else {
                    rt.index
                        .search(&query, 30)
                        .into_iter()
                        .map(|hit| (hit.note, hit.title))
                        .collect()
                }
            })
            .unwrap_or_default();
        let empty = results.is_empty() && !query.trim().is_empty();
        div()
            .w(px(520.0))
            .max_h(px(560.0))
            .p(px(12.0))
            .rounded(px(9.0))
            .bg(theme::OVERLAY)
            .border_1()
            .border_color(theme::BORDER_STRONG)
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .px(px(4.0))
                    .text_sm()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(theme::FG)
                    .child("Quick switcher"),
            )
            .when_some(self.modal_field.clone(), |el, field| {
                el.child(field.into_any_element())
            })
            .child(
                div()
                    .id("quick-switcher-results")
                    .max_h(px(390.0))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .children(results.into_iter().enumerate().map(|(idx, (note, title))| {
                        let selected = note.clone();
                        div()
                            .id(("quick-note", idx))
                            .px(px(9.0))
                            .py(px(7.0))
                            .rounded(px(5.0))
                            .flex()
                            .items_center()
                            .justify_between()
                            .cursor_pointer()
                            .hover(|s| s.bg(theme::SURFACE_HOVER))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.dismiss_modal(window, cx);
                                this.open_note(selected.clone(), true, window, cx);
                            }))
                            .child(div().text_sm().text_color(theme::FG).child(title))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme::DIM)
                                    .child(note.as_path().display().to_string()),
                            )
                    })),
            )
            .when(empty, |el| {
                el.child(
                    div()
                        .p(px(8.0))
                        .text_sm()
                        .text_color(theme::MUTED)
                        .child("Press Enter to create a note with this title."),
                )
            })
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
                            .child(secondary_button("ws-modal-create", "New").on_click(
                                cx.listener(|this, _, window, cx| {
                                    this.prompt_create_workspace(window, cx);
                                }),
                            ))
                            .child(primary_button("ws-modal-open", "Browse...").on_click(
                                cx.listener(|this, _, window, cx| {
                                    this.prompt_open_workspace(window, cx);
                                }),
                            )),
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
            ("Ctrl/Cmd + F / H", "Find / Replace in Note"),
            ("Ctrl/Cmd + E", "Toggle Reading / Source Mode"),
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
                        icon_button("close-shortcuts", "x", false).on_click(cx.listener(
                            |this, _, window, cx| {
                                this.dismiss_modal(window, cx);
                            },
                        )),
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
        KeyBinding::new("secondary-e", ToggleReading, None),
        KeyBinding::new("secondary-b", ToggleSidebar, None),
        KeyBinding::new("secondary-shift-b", ToggleBacklinks, None),
        KeyBinding::new("secondary-g", ToggleGraph, None),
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

fn render_markdown_preview(note: &NoteId, markdown: &str, root: &Path) -> impl IntoElement {
    let parent = note.as_path().parent().unwrap_or_else(|| Path::new(""));
    let mut blocks = Vec::new();
    for (index, line) in markdown.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            blocks.push(div().h(px(8.0)).into_any_element());
            continue;
        }
        if let Some(target) = wiki_image_target(trimmed) {
            let path = crate::workspace::safe_join(root, &parent.join(target)).ok();
            if let Some(path) = path.filter(|path| path.is_file()) {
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
            let path = crate::workspace::safe_join(root, &parent.join(target)).ok();
            if let Some(path) = path.filter(|path| path.is_file()) {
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
            .py(px(if heading_level > 0 { 8.0 } else { 2.0 }))
            .text_color(if heading_level > 0 {
                theme::FG
            } else {
                theme::MUTED
            });
        if heading_level > 0 {
            line_el = line_el
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_size(px((25.0 - heading_level as f32 * 2.0).max(14.0)));
        } else if trimmed.starts_with("- ") || trimmed.starts_with("* ") {
            line_el = line_el.child(format!("•  {}", &trimmed[2..]));
            blocks.push(line_el.into_any_element());
            continue;
        } else {
            line_el = line_el.text_sm();
        }
        let content = simplify_preview_line(content);
        line_el = line_el.child(content);
        blocks.push(
            div()
                .id(("preview-line", index))
                .child(line_el)
                .into_any_element(),
        );
    }
    div()
        .id("markdown-preview-scroll")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .flex()
        .justify_center()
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
    let target_end = rest[close_alt + 2..].find(')')? + close_alt + 2;
    Some((
        rest[..close_alt].to_string(),
        rest[close_alt + 2..target_end].trim(),
    ))
}

fn simplify_preview_line(line: &str) -> String {
    line.replace("**", "")
        .replace("__", "")
        .replace("~~", "")
        .replace('`', "")
}
