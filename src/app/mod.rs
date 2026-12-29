//! Application shell: window root, workspace lifecycle, tabs, navigation, modals, and toasts.

pub mod actions;
pub mod assets;
mod attachments;
mod backup_view;
mod bookmarks_view;
#[cfg(windows)]
mod clipboard;
mod command_palette;
pub mod components;
mod context_panel;
mod daily_view;
pub mod editor;
mod empty_workspace;
mod find_view;
mod graph_view;
mod hover_preview;
mod journal;
mod link_discovery;
pub mod math;
mod menus;
mod motion;
mod opening;
mod outline;
mod plugins;
mod properties_view;
pub mod quick_switcher;
pub mod reading;
pub mod reading_scroll;
mod recovery_view;
mod refresh;
mod rename_view;
mod resume_view;
mod saving;
pub mod search_panel;
mod settings_view;
pub mod sidebar;
pub mod state;
pub mod tags;
pub mod text_field;
pub mod theme;
mod theme_picker;
mod typography;
mod writing;

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Context, Entity, ExternalPaths, FocusHandle, Focusable, MouseButton,
    MouseMoveEvent, MouseUpEvent, PathBuilder, PathPromptOptions, Render, SharedString,
    Subscription, Window, WindowAppearance, WindowBounds, WindowOptions, bounds, canvas, div, img,
    point, prelude::*, px, size,
};

use crate::app::actions::*;
use crate::app::assets::{NodusAssets, icon};
use crate::app::components::{
    danger_button, empty_state, icon_button, icon_button_with_optional_tooltip,
    icon_button_with_tooltip, primary_button, secondary_button,
};
use crate::app::editor::{EditorEvent, NoteEditor};
use crate::app::quick_switcher::render_quick_switcher;
use crate::app::search_panel::render_search_panel;
use crate::app::sidebar::render_sidebar;
use crate::app::state::{
    ConflictState, ImageTab, ModalKind, NavigationHistory, NoteTab, PaneTabs, SidebarMode,
    SplitPane, TabItem, TabKey, Toast, ToastKind, TreeRow, WorkspaceIntent, WorkspaceRuntime,
    WorkspaceSetup, ancestor_folders, clamp_split_ratio, flatten_tree, split_ratio_for_pointer,
};
use crate::app::text_field::{TextField, TextFieldEvent};
use crate::app::theme::Theme;
use crate::developer_workspace::{
    CodeLocation, DeveloperWorkspace, RepositoryState, read_code_location,
};
use crate::extensions::{LoadedTemplate, TemplateCatalog};
use crate::graph::Graph;
use crate::history::SnapshotInfo;
use crate::index::NoteIndex;
use crate::notes::NoteId;
use crate::persistence::{AppState as PersistedState, EditorMode, SessionState, reconcile_session};
use crate::project_views::{ProjectBoard, ProjectView, build_board};
use crate::search::SearchHit;
use crate::update;
use crate::vault_health::{VaultHealthReport, analyze_vault};
use crate::workspace::{
    FileKind, Workspace, WorkspaceLease, content_revision, create_folder, create_note,
    create_note_with_contents, modified_time, move_entry, open_external, read_note, rename_entry,
    write_note_if_unchanged,
};
use menus::{MenuTarget, PopupMenu};

/// Vertical gap between stacked toasts, in pixels.
const TOAST_GAP: f32 = 6.0;

/// Bottom-up stack positions, in pixels above the anchor. The newest toast is
/// the last entry and sits at zero, so the stack grows upward.
fn toast_offsets(heights: &[f32]) -> Vec<f32> {
    let mut offsets = vec![0.0; heights.len()];
    let mut running = 0.0;
    for index in (0..heights.len()).rev() {
        offsets[index] = running;
        running += heights[index] + TOAST_GAP;
    }
    offsets
}

enum UpdateDownload {
    Idle,
    Downloading(u8),
    Ready(std::sync::Arc<update::StagedUpdate>),
    Installing,
}

enum UpdateDownloadEvent {
    Progress(u8),
    Finished(anyhow::Result<update::StagedUpdate>),
}

pub struct NodusRoot {
    plugins: plugins::State,
    pub persisted: Mutex<PersistedState>,
    pub preferences: crate::preferences::Preferences,
    pub settings_font_field: Entity<TextField>,
    pub settings_font_subscription: Option<Subscription>,
    pub find_field: Entity<TextField>,
    pub replace_field: Entity<TextField>,
    _find_field_subscription: Option<Subscription>,
    _replace_field_subscription: Option<Subscription>,
    pub backup_busy: bool,
    pub property_generation: u64,
    pub rename_busy: bool,
    pub rename_generation: u64,
    pub property_note: Option<NoteId>,
    pub property_source: String,
    pub property_key_field: Entity<TextField>,
    pub property_value_field: Entity<TextField>,
    pub property_busy: bool,
    recovery_journal: journal::Journal,
    pub link_mentions: Vec<crate::backlinks::UnlinkedMention>,
    pub link_mentions_pending: bool,
    pub link_mentions_generation: u64,
    pub daily_loading: bool,
    pub daily_generation: u64,
    pub daily_date: String,
    pub daily_preferences: crate::daily_notes::DailyPreferences,
    pub daily_tasks: Vec<crate::daily_notes::DailyTask>,
    pub daily_calendar_year: i32,
    pub daily_calendar_month: u32,
    pub daily_folder_field: Entity<TextField>,
    pub daily_template_field: Entity<TextField>,
    pub runtime: Option<WorkspaceRuntime>,
    backup_status: String,
    backup_result: Option<PathBuf>,
    pub scanning: bool,
    load_request: u64,
    note_open_request: u64,
    prepared_note: Option<(NoteId, opening::LoadedNote)>,
    refresh_request: u64,
    repository_request: u64,
    refresh_in_flight: bool,
    refresh_spin_started: Option<Instant>,
    refresh_spin_until: Option<Instant>,
    /// The status bar fades while the active note is being typed in, then
    /// returns without changing its reserved height.
    status_quiet_until: Option<Instant>,
    status_quiet_timer: bool,
    pub workspace_setup: WorkspaceSetup,
    pub setup_request: u64,
    pub previous_session: SessionState,
    pub resume_request: u64,
    pub open_tabs: Vec<TabItem>,
    pub pane_tabs: PaneTabs,
    pub history: NavigationHistory,
    closed_tabs: Vec<writing::ClosedTab>,
    writing_job: Option<u64>,
    writing_barriers: Vec<async_channel::Receiver<()>>,
    pub reading_callouts: HashMap<(NoteId, u64, usize, usize), bool>,
    pub reading_find_active: Option<usize>,
    pub live_preview: bool,
    pub wiki_link_selected: usize,
    pub wiki_link_scroll: gpui::ScrollHandle,
    pub expanded_folders: HashSet<PathBuf>,
    pub tree_rows: Vec<TreeRow>,
    pub file_filter: String,
    pub file_filter_open: bool,
    popup_menu: Option<PopupMenu>,
    popup_focus: FocusHandle,
    modal_focus: FocusHandle,
    path_focus: FocusHandle,
    pub file_filter_field: Entity<TextField>,
    pub file_filter_subscription: Option<Subscription>,
    pub selected_entry: Option<PathBuf>,
    pub sidebar_mode: SidebarMode,
    pub selected_tag: Option<String>,
    pub sidebar_search_query: String,
    sidebar_search_request: u64,
    sidebar_search_revision: Option<crate::index::IndexRevision>,
    pub sidebar_search_field: Entity<TextField>,
    pub sidebar_search_results: Vec<crate::search::SearchHit>,
    pub sidebar_search_has_more: bool,
    pub sidebar_search_pending: bool,
    pub sidebar_search_subscription: Option<Subscription>,
    pub sidebar_open: bool,
    /// Focus mode hides chrome without changing the docked layout it will
    /// restore. It is deliberately not persisted across launches.
    pub focus_mode: bool,
    /// The sidebar may be summoned temporarily while focus mode is active.
    pub focus_sidebar_open: bool,
    /// The docked/overlaid layout to restore when focus mode ends.
    focus_previous_sidebar_overlay: Option<bool>,
    /// A narrow window overlays the sidebar without altering the docked preference.
    sidebar_overlay: Option<bool>,
    pub sidebar_width: f32,
    pub resizing_sidebar: bool,
    pub backlinks_open: bool,
    pub graph_open: bool,
    pub graph_local: bool,
    pub graph_cache: Option<crate::graph::Graph>,
    graph_simulation: crate::graph::simulation::GraphSimulation,
    graph_gesture: graph_view::GraphGesture,
    graph_selected: Option<NoteId>,
    graph_suppress_click: bool,
    graph_viewport: std::rc::Rc<std::cell::Cell<gpui::Bounds<gpui::Pixels>>>,
    graph_focus: FocusHandle,
    graph_last_tick: Instant,
    graph_camera_zoom: f32,
    graph_camera_pan: (f32, f32),
    graph_total_nodes: usize,
    graph_cache_key: Option<graph_view::GraphRequest>,
    graph_generation: u64,
    graph_building: bool,
    pub graph_pan: (f32, f32),
    pub graph_zoom: f32,
    pub graph_hovered: Option<NoteId>,
    pub graph_depth: usize,
    graph_motion: bool,
    graph_motion_override: Option<bool>,
    system_reduced_motion: Option<bool>,
    graph_sound_enabled: bool,
    graph_sound: Option<crate::audio::GraphSound>,
    graph_sound_at: Option<Instant>,
    graph_drift_driver: bool,
    graph_window_active: bool,
    graph_time: f32,
    graph_label_slots: HashMap<NoteId, usize>,
    graph_heat: HashMap<NoteId, f32>,
    pub theme: Theme,
    pub system_is_light: bool,
    appearance_subscription: Option<Subscription>,
    pub split_vertical: bool,
    pub split_ratio: f32,
    pub resizing_split: bool,
    split_focus: FocusHandle,
    split_bounds: Rc<Cell<gpui::Bounds<gpui::Pixels>>>,
    pub modal: Option<ModalKind>,
    pub modal_field: Option<Entity<TextField>>,
    pub modal_subscription: Option<Subscription>,
    pub quick_switcher_filter: String,
    quick_switcher_cache: RefCell<crate::navigation::switcher::SwitcherCache>,
    recent_notes: Vec<NoteId>,
    pub quick_switcher_selected: usize,
    pub quick_switcher_scroll: gpui::ScrollHandle,
    pub command_filter: String,
    pub command_selected: usize,
    pub command_scroll: gpui::ScrollHandle,
    pub search_query: String,
    pub search_results: Vec<SearchHit>,
    pub search_request_id: u64,
    search_revision: Option<crate::index::IndexRevision>,
    pub search_selected: usize,
    pub search_pending: bool,
    pub search_has_more: bool,
    pub outline_query: String,
    pub outline_selected: usize,
    outline_current: Option<String>,
    outline_request: u64,
    outline_scroll: gpui::ScrollHandle,
    settings_scroll: gpui::ScrollHandle,
    pub search_scroll: gpui::ScrollHandle,
    pub toasts: Vec<Toast>,
    pub next_toast_id: u64,
    toast_last_tick: Instant,
    toast_heights: Rc<RefCell<HashMap<u64, f32>>>,
    pub autosave_pending: HashSet<NoteId>,
    pending_save: Option<saving::PendingSave>,
    save_generation: u64,
    refresh_after_save: bool,
    pub syncing: bool,
    pub vault_health_report: Option<VaultHealthReport>,
    pub project_board: Option<ProjectBoard>,
    pub project_view: ProjectView,
    pub extensions: TemplateCatalog,
    pub focus_handle: FocusHandle,
    drop_paths: Vec<PathBuf>,
    pending_drop: Option<crate::workspace::import::ImportPlan>,
    drop_request: u64,
    pub drag_source: Option<PathBuf>,
    pub drag_target: Option<PathBuf>,
    pub pending_drag_source: Option<PathBuf>,
    pub pending_drag_target: Option<PathBuf>,
    pub update_available: Option<update::UpdateInfo>,
    pub checking_update: bool,
    update_download: UpdateDownload,
}

impl Focusable for NodusRoot {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

fn pane_index(pane: SplitPane) -> usize {
    match pane {
        SplitPane::Primary => 0,
        SplitPane::Secondary => 1,
    }
}

impl NodusRoot {
    pub fn new(persisted: PersistedState, window: &mut Window, cx: &mut Context<Self>) -> Self {
        typography::install(window, cx);
        window.on_next_frame(|_, _| {
            crate::diagnostics::record_timing(
                "first_frame",
                crate::diagnostics::startup_elapsed(),
                None,
            );
        });
        let initial_workspace = persisted
            .last_workspace
            .clone()
            .filter(|path| path.is_dir());

        let sidebar_search_field = cx.new(|cx| TextField::new("Search notes...", cx));
        let sidebar_search_subscription = cx.subscribe_in(
            &sidebar_search_field,
            window,
            |this, _, event: &TextFieldEvent, window, cx| match event {
                TextFieldEvent::Changed(value) => {
                    this.schedule_sidebar_search(value.clone(), cx);
                    cx.notify();
                }
                TextFieldEvent::Submit(_) => {
                    this.open_sidebar_search_result(0, this.sidebar_search_request, window, cx);
                }
                TextFieldEvent::Cancel => {
                    this.focus_active_editor(window, cx);
                }
            },
        );

        let file_filter_field = cx.new(|cx| TextField::new("Filter files...", cx));
        let file_filter_subscription = cx.subscribe_in(
            &file_filter_field,
            window,
            |this, _, event: &TextFieldEvent, window, cx| match event {
                TextFieldEvent::Changed(value) => {
                    this.file_filter = value.clone();
                    cx.notify();
                }
                TextFieldEvent::Cancel => this.close_file_filter(window, cx),
                TextFieldEvent::Submit(_) => {}
            },
        );
        let graph_motion_override = persisted.graph_motion;
        // Keep the initial frame static until the worker reads the preference.
        let graph_motion = graph_motion_override.unwrap_or(false);
        let graph_sound_enabled = persisted.graph_sound;
        let daily_preferences = persisted.daily_preferences.clone();
        let daily_folder_field = cx.new(|cx| TextField::new("Daily note folder", cx));
        let daily_template_field = cx.new(|cx| TextField::new("Daily template", cx));
        let preferences = persisted.preferences.clone().normalized();
        let settings_font_field = cx.new(|cx| TextField::new("px", cx));
        let settings_font_subscription = cx.subscribe_in(
            &settings_font_field,
            window,
            |this, _, event: &TextFieldEvent, window, cx| match event {
                TextFieldEvent::Submit(_) => this.save_settings_font(cx),
                TextFieldEvent::Cancel => this.dismiss_modal(window, cx),
                TextFieldEvent::Changed(_) => {}
            },
        );
        let property_key_field = cx.new(|cx| TextField::new("Property name", cx));
        let property_value_field = cx.new(|cx| TextField::new("Property value", cx));
        let find_field = cx.new(|cx| TextField::new("Find in note", cx));
        let find_field_subscription = cx.subscribe_in(
            &find_field,
            window,
            |this, _, event: &TextFieldEvent, window, cx| match event {
                TextFieldEvent::Changed(value) => this.find_field_changed(value.clone(), cx),
                TextFieldEvent::Submit(_) => this.find_next_action(true, cx),
                TextFieldEvent::Cancel => this.dismiss_modal(window, cx),
            },
        );
        let replace_field = cx.new(|cx| TextField::new("Replace with", cx));
        let replace_field_subscription = cx.subscribe_in(
            &replace_field,
            window,
            |this, _, event: &TextFieldEvent, window, cx| match event {
                TextFieldEvent::Changed(_) => {}
                TextFieldEvent::Submit(_) => this.replace_current_action(cx),
                TextFieldEvent::Cancel => this.dismiss_modal(window, cx),
            },
        );
        let system_is_light = matches!(
            window.appearance(),
            WindowAppearance::Light | WindowAppearance::VibrantLight
        );
        let initial_theme = theme::resolve(&preferences.theme_id, &preferences, system_is_light);
        theme::set_active(initial_theme);
        let (recovery_journal, errors) = journal::Journal::start();
        cx.spawn(async move |weak, cx| {
            while let Ok(message) = errors.recv().await {
                if weak
                    .update(cx, |root, cx| {
                        root.push_toast(ToastKind::Error, message, cx)
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        let mut root = Self {
            plugins: plugins::State::new(persisted.plugins.clone(), window, cx),
            preferences,
            settings_font_field,
            settings_font_subscription: Some(settings_font_subscription),
            find_field,
            replace_field,
            _find_field_subscription: Some(find_field_subscription),
            _replace_field_subscription: Some(replace_field_subscription),
            backup_busy: false,
            property_generation: 0,
            rename_busy: false,
            rename_generation: 0,
            property_note: None,
            property_source: String::new(),
            property_key_field,
            property_value_field,
            property_busy: false,
            recovery_journal,
            link_mentions: Vec::new(),
            link_mentions_pending: false,
            link_mentions_generation: 0,
            daily_loading: false,
            daily_generation: 0,
            daily_date: local_date_string(),
            daily_preferences,
            daily_tasks: Vec::new(),
            daily_calendar_year: 0,
            daily_calendar_month: 0,
            daily_folder_field,
            daily_template_field,
            persisted: Mutex::new(persisted),
            runtime: None,
            backup_status: String::new(),
            backup_result: None,
            scanning: false,
            load_request: 0,
            note_open_request: 0,
            prepared_note: None,
            refresh_request: 0,
            repository_request: 0,
            refresh_in_flight: false,
            refresh_spin_started: None,
            refresh_spin_until: None,
            status_quiet_until: None,
            status_quiet_timer: false,
            workspace_setup: WorkspaceSetup::Welcome,
            setup_request: 0,
            previous_session: SessionState::default(),
            resume_request: 0,
            open_tabs: Vec::new(),
            pane_tabs: PaneTabs::new(),
            history: NavigationHistory::new(),
            closed_tabs: Vec::new(),
            writing_job: None,
            writing_barriers: Vec::new(),
            reading_callouts: HashMap::new(),
            reading_find_active: None,
            live_preview: false,
            wiki_link_selected: 0,
            wiki_link_scroll: gpui::ScrollHandle::new(),
            expanded_folders: HashSet::new(),
            tree_rows: Vec::new(),
            file_filter: String::new(),
            file_filter_open: false,
            popup_menu: None,
            popup_focus: cx.focus_handle(),
            modal_focus: cx.focus_handle(),
            path_focus: cx.focus_handle(),
            file_filter_field,
            file_filter_subscription: Some(file_filter_subscription),
            selected_entry: None,
            sidebar_mode: SidebarMode::Files,
            selected_tag: None,
            sidebar_search_query: String::new(),
            sidebar_search_request: 0,
            sidebar_search_revision: None,
            sidebar_search_field,
            sidebar_search_results: Vec::new(),
            sidebar_search_has_more: false,
            sidebar_search_pending: false,
            sidebar_search_subscription: Some(sidebar_search_subscription),
            sidebar_open: true,
            focus_mode: false,
            focus_sidebar_open: false,
            focus_previous_sidebar_overlay: None,
            sidebar_overlay: None,
            sidebar_width: SessionState::default().sidebar_width,
            resizing_sidebar: false,
            backlinks_open: false,
            graph_open: false,
            graph_local: false,
            graph_cache: None,
            graph_simulation: crate::graph::simulation::GraphSimulation::new(),
            graph_gesture: graph_view::GraphGesture::Idle,
            graph_selected: None,
            graph_suppress_click: false,
            graph_viewport: Default::default(),
            graph_focus: cx.focus_handle(),
            graph_last_tick: Instant::now(),
            graph_camera_zoom: 1.0,
            graph_camera_pan: (0.0, 0.0),
            graph_total_nodes: 0,
            graph_cache_key: None,
            graph_generation: 0,
            graph_building: false,
            graph_pan: (0.0, 0.0),
            graph_zoom: 1.0,
            graph_hovered: None,
            graph_depth: 2,
            graph_motion,
            graph_motion_override,
            system_reduced_motion: None,
            graph_sound_enabled,
            graph_sound: None,
            graph_sound_at: None,
            graph_drift_driver: false,
            graph_window_active: true,
            graph_time: 0.0,
            graph_label_slots: HashMap::new(),
            graph_heat: HashMap::new(),
            theme: initial_theme,
            system_is_light,
            appearance_subscription: None,
            split_vertical: true,
            split_ratio: 0.5,
            resizing_split: false,
            split_focus: cx.focus_handle(),
            split_bounds: Default::default(),
            modal: None,
            modal_field: None,
            modal_subscription: None,
            quick_switcher_filter: String::new(),
            quick_switcher_cache: Default::default(),
            recent_notes: Vec::new(),
            quick_switcher_selected: 0,
            quick_switcher_scroll: gpui::ScrollHandle::new(),
            command_filter: String::new(),
            command_selected: 0,
            command_scroll: gpui::ScrollHandle::new(),
            search_query: String::new(),
            search_results: Vec::new(),
            search_request_id: 0,
            search_revision: None,
            search_selected: 0,
            search_pending: false,
            search_has_more: false,
            outline_query: String::new(),
            outline_selected: 0,
            outline_current: None,
            outline_request: 0,
            outline_scroll: gpui::ScrollHandle::new(),
            settings_scroll: gpui::ScrollHandle::new(),
            search_scroll: gpui::ScrollHandle::new(),
            toasts: Vec::new(),
            next_toast_id: 1,
            toast_last_tick: Instant::now(),
            toast_heights: Rc::new(RefCell::new(HashMap::new())),
            autosave_pending: HashSet::new(),
            pending_save: None,
            save_generation: 0,
            refresh_after_save: false,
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
            drop_paths: Vec::new(),
            pending_drop: None,
            drop_request: 0,
            drag_source: None,
            drag_target: None,
            pending_drag_source: None,
            pending_drag_target: None,
            update_available: None,
            checking_update: false,
            update_download: UpdateDownload::Idle,
        };

        root.watch_motion_preference(cx);
        root.appearance_subscription =
            Some(cx.observe_window_appearance(window, |this, window, cx| {
                let system_is_light = matches!(
                    window.appearance(),
                    WindowAppearance::Light | WindowAppearance::VibrantLight
                );
                if this.system_is_light == system_is_light {
                    return;
                }
                this.system_is_light = system_is_light;
                cx.notify();
            }));

        let close_handle = cx.entity();
        window.on_window_should_close(cx, move |_, cx| {
            close_handle.update(cx, |this, cx| {
                if this
                    .writing_barriers
                    .iter()
                    .any(|barrier| !barrier.is_closed())
                {
                    this.push_toast(
                        ToastKind::Info,
                        "Finishing a file operation. Try closing again in a moment.",
                        cx,
                    );
                    return false;
                }
                if !this.save_all_for_backup(cx) {
                    return false;
                }
                if let Err(error) = this.try_save_session_state(cx) {
                    this.push_toast(
                        ToastKind::Error,
                        format!("Could not save workspace session: {error}"),
                        cx,
                    );
                    return false;
                }
                true
            })
        });
        cx.on_app_quit(|this, cx| {
            // GPUI gives quit futures only 100 ms. Drain already-posted disk
            // workers here so accepted captures finish before process exit.
            for barrier in this.writing_barriers.drain(..) {
                let _ = barrier.recv_blocking();
            }
            let notes: Vec<_> = this
                .open_tabs
                .iter()
                .filter_map(|tab| tab.note().map(|tab| tab.note.clone()))
                .collect();
            for note in notes {
                this.save_note(&note, cx);
            }
            if let Err(error) = this.try_save_session_state(cx) {
                this.push_toast(
                    ToastKind::Error,
                    format!("Could not save workspace session: {error}"),
                    cx,
                );
            }
            async {}
        })
        .detach();

        window.set_window_title("Nodus");
        if let Some(path) = initial_workspace {
            root.load_workspace_async(path, false, window, cx);
        }
        root.check_for_updates(cx, false);
        cx.spawn(async move |weak, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_secs(3600))
                    .await;
                if weak
                    .update(cx, |this, cx| this.check_for_updates(cx, false))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        root
    }

    pub fn active_tab_key(&self) -> Option<&TabKey> {
        self.pane_tabs.active_tab()
    }

    pub fn active_note(&self) -> Option<&NoteId> {
        self.active_tab_key().and_then(TabKey::note)
    }

    pub fn active_tab_item(&self) -> Option<&TabItem> {
        let key = self.active_tab_key()?;
        self.tab_item_by_key(key)
    }

    pub fn active_tab_item_mut(&mut self) -> Option<&mut TabItem> {
        let key = self.active_tab_key()?.clone();
        self.open_tabs.iter_mut().find(|tab| tab.key() == key)
    }

    fn tab_item_by_key(&self, key: &TabKey) -> Option<&TabItem> {
        self.open_tabs.iter().find(|tab| &tab.key() == key)
    }

    pub fn push_toast(
        &mut self,
        kind: ToastKind,
        message: impl Into<String>,
        cx: &mut Context<Self>,
    ) {
        let id = self.next_toast_id;
        self.next_toast_id += 1;
        self.toasts.push(Toast::visible(id, message.into(), kind));
        // A fifth toast asks the oldest one to leave instead of dropping it,
        // so the stack never visibly pops.
        while self.toasts.iter().filter(|toast| !toast.closing).count() > 4 {
            if let Some(oldest) = self.toasts.iter_mut().find(|toast| !toast.closing) {
                oldest.closing = true;
            } else {
                break;
            }
        }
        cx.spawn(async move |weak, cx| {
            cx.background_executor().timer(Duration::from_secs(4)).await;
            let _ = weak.update(cx, |this, cx| {
                if let Some(toast) = this.toasts.iter_mut().find(|toast| toast.id == id) {
                    toast.closing = true;
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub fn check_for_updates(&mut self, cx: &mut Context<Self>, notify: bool) {
        if self.checking_update || !matches!(self.update_download, UpdateDownload::Idle) {
            return;
        }
        self.checking_update = true;
        cx.notify();

        cx.spawn(async move |weak, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { update::check() })
                .await;

            let _ = weak.update(cx, |this, cx| {
                this.checking_update = false;
                let result = match result {
                    Ok(result) => result,
                    Err(error) => {
                        if notify {
                            this.push_toast(ToastKind::Error, format!("Could not check for updates: {error}. Try again or visit the download page."), cx);
                        }
                        cx.notify();
                        return;
                    }
                };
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

    fn save_for_update(&mut self, cx: &mut Context<Self>) -> bool {
        let dirty: Vec<_> = self
            .open_tabs
            .iter()
            .filter_map(|tab| match tab {
                TabItem::Note(tab)
                    if tab
                        .editor
                        .as_ref()
                        .is_some_and(|editor| editor.read(cx).is_dirty()) =>
                {
                    Some(tab.note.clone())
                }
                _ => None,
            })
            .collect();
        for note in dirty {
            if !self.save_note(&note, cx) {
                return false;
            }
        }
        let result = if self.runtime.is_some() {
            self.try_save_session_state(cx)
        } else {
            self.persisted.lock().unwrap().save()
        };
        if let Err(error) = result {
            self.push_toast(
                ToastKind::Error,
                format!("Could not save workspace before update: {error}"),
                cx,
            );
            return false;
        }
        true
    }

    pub fn open_update(&mut self, cx: &mut Context<Self>) {
        match &self.update_download {
            UpdateDownload::Downloading(_) | UpdateDownload::Installing => return,
            UpdateDownload::Ready(_) => {
                let UpdateDownload::Ready(staged) = &self.update_download else {
                    return;
                };
                let staged = staged.clone();
                if !self.save_for_update(cx) {
                    return;
                }
                self.update_download = UpdateDownload::Installing;
                cx.notify();
                cx.spawn(async move |weak, cx| {
                    let job = staged.clone();
                    let result = cx.background_executor().spawn(async move { update::launch_install(&job) }).await;
                    let _ = weak.update(cx, |this, cx| {
                        match result {
                            Ok(()) if this.save_for_update(cx) => cx.quit(),
                            Ok(()) => {
                                cx.spawn(async move |weak, cx| {
                                    let job = staged.clone();
                                    let result = cx.background_executor().spawn(async move { update::cancel_install(&job) }).await;
                                    let _ = weak.update(cx, |this, cx| {
                                        this.update_download = UpdateDownload::Ready(staged);
                                        if let Err(error) = result {
                                            this.push_toast(ToastKind::Error, format!("Could not cancel update helper: {error}. Keep Nodus open and retry after the helper exits."), cx);
                                        }
                                        cx.notify();
                                    });
                                }).detach();
                            }
                            Err(error) => {
                                this.update_download = UpdateDownload::Ready(staged);
                                this.push_toast(ToastKind::Error, format!("Could not start update: {error}"), cx);
                            }
                        }
                        cx.notify();
                    });
                }).detach();
                return;
            }
            UpdateDownload::Idle => {}
        }
        let Some(info) = self.update_available.clone() else {
            self.check_for_updates(cx, true);
            return;
        };
        if info.installer_url.is_none() || info.checksum_url.is_none() {
            // No in-app package exists for this platform/architecture
            // (for example Linux aarch64); use the release page instead.
            if let Err(error) = open::that(&info.release_url) {
                self.push_toast(
                    ToastKind::Error,
                    format!("Could not open release downloads: {error}"),
                    cx,
                );
            }
            return;
        }
        self.update_download = UpdateDownload::Downloading(0);
        cx.notify();
        cx.spawn(async move |weak, cx| {
            let (sender, receiver) = std::sync::mpsc::channel();
            cx.background_executor().spawn(async move {
                let progress = sender.clone();
                let result = update::download(&info, move |percent| {
                    let _ = progress.send(UpdateDownloadEvent::Progress(percent));
                });
                let _ = sender.send(UpdateDownloadEvent::Finished(result));
            }).detach();
            loop {
                match receiver.try_recv() {
                    Ok(UpdateDownloadEvent::Progress(percent)) => {
                        if weak.update(cx, |this, cx| {
                            this.update_download = UpdateDownload::Downloading(percent);
                            cx.notify();
                        }).is_err() { break; }
                    }
                    Ok(UpdateDownloadEvent::Finished(result)) => {
                        let _ = weak.update(cx, |this, cx| {
                            match result {
                                Ok(staged) => {
                                    this.push_toast(ToastKind::Success, format!("Nodus {} is ready. Click Restart to update.", staged.version()), cx);
                                    this.update_download = UpdateDownload::Ready(std::sync::Arc::new(staged));
                                }
                                Err(error) => {
                                    this.update_download = UpdateDownload::Idle;
                                    this.push_toast(ToastKind::Error, format!("Update download failed: {error}. Click the update button to retry."), cx);
                                }
                            }
                            cx.notify();
                        });
                        break;
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => {
                        cx.background_executor().timer(Duration::from_millis(100)).await;
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        let _ = weak.update(cx, |this, cx| {
                            this.update_download = UpdateDownload::Idle;
                            this.push_toast(ToastKind::Error, "Update download stopped. Please retry.", cx);
                            cx.notify();
                        });
                        break;
                    }
                }
            }
        }).detach();
    }

    pub fn load_workspace_async(
        &mut self,
        path: PathBuf,
        create_if_missing: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.popup_menu = None;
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
        self.save_session_state(cx);
        self.load_request = self.load_request.wrapping_add(1);
        let request = self.load_request;
        self.scanning = true;
        self.modal = None;
        self.modal_field = None;
        cx.notify();

        let existing_lease = self.runtime.as_ref().map(|runtime| {
            (
                runtime.workspace.root().to_path_buf(),
                runtime.lease.clone(),
            )
        });
        let window_handle = window.window_handle();
        cx.spawn(async move |weak, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let scan_started = Instant::now();
                    let workspace = if create_if_missing {
                        Workspace::create(&path)?
                    } else {
                        Workspace::open(&path)?
                    };
                    let lease = match existing_lease {
                        Some((existing, lease))
                            if std::fs::canonicalize(&existing)?
                                == std::fs::canonicalize(workspace.root())? =>
                        {
                            lease
                        }
                        _ => std::sync::Arc::new(WorkspaceLease::acquire(workspace.root())?),
                    };
                    let (notes, unreadable) = workspace.read_all_notes();
                    let (index, references) = NoteIndex::build_with_code_references(notes);
                    let developer = DeveloperWorkspace::from_references(references);
                    crate::diagnostics::record_timing(
                        "workspace_scan",
                        scan_started.elapsed(),
                        Some(index.note_count()),
                    );
                    let history = crate::history::HistoryStore::for_workspace(workspace.root())?;
                    Ok::<WorkspaceRuntime, anyhow::Error>(WorkspaceRuntime {
                        lease,
                        workspace,
                        index: index.into(),
                        developer,
                        history,
                        unreadable,
                    })
                })
                .await;

            let _ = weak.update(cx, |this, cx| {
                if this.load_request != request {
                    return;
                }
                this.scanning = false;
                match result {
                    Ok(runtime) => {
                        if !this.save_all_for_backup(cx) {
                            return;
                        }
                        this.save_session_state(cx);
                        this.apply_loaded_workspace(runtime, cx);
                        let _ = window_handle.update(cx, |_, window, cx| {
                            if let Some(rt) = &this.runtime {
                                window
                                    .set_window_title(&format!("{} — Nodus", rt.workspace.name()));
                            }
                            this.focus_active_editor(window, cx);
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
                        let lease = std::sync::Arc::new(WorkspaceLease::acquire(workspace.root())?);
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
                        let (index, references) = NoteIndex::build_with_code_references(notes);
                        let developer = DeveloperWorkspace::from_references(references);
                        let history = crate::history::HistoryStore::for_workspace(workspace.root())?;
                        Ok(Some((
                            WorkspaceRuntime {
                                lease,
                                index: index.into(),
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
                                }
                                this.workspace_setup = WorkspaceSetup::Welcome;
                                if !this.save_all_for_backup(cx) {
                                    return;
                                }
                                this.save_session_state(cx);
                                this.apply_loaded_workspace(runtime, cx);
                                let _ = window_handle.update(cx, |_, window, cx| {
                                    window.set_window_title("Welcome — Nodus");
                                    this.focus_active_editor(window, cx);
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
                            let lease =
                                std::sync::Arc::new(WorkspaceLease::acquire(workspace.root())?);
                            let (notes, unreadable) = workspace.read_all_notes();
                            let (index, references) = NoteIndex::build_with_code_references(notes);
                            let developer = DeveloperWorkspace::from_references(references);
                            let history =
                                crate::history::HistoryStore::for_workspace(workspace.root())?;
                            Ok::<WorkspaceRuntime, anyhow::Error>(WorkspaceRuntime {
                                lease,
                                index: index.into(),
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
                                if !this.save_all_for_backup(cx) {
                                    return;
                                }
                                this.save_session_state(cx);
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
                            let _ = window_handle.update(cx, |_, window, cx| {
                                window.set_window_title(&title);
                                this.focus_active_editor(window, cx);
                            });
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
        }
    }

    fn schedule_sidebar_search(&mut self, query: String, cx: &mut Context<Self>) {
        self.sidebar_search_revision = self
            .runtime
            .as_ref()
            .map(|runtime| runtime.index.revision_token());
        self.sidebar_search_query = query.clone();
        self.sidebar_search_results.clear();
        self.sidebar_search_has_more = false;
        self.sidebar_search_pending = !query.trim().is_empty();
        self.sidebar_search_request = self.sidebar_search_request.wrapping_add(1);
        let request = self.sidebar_search_request;
        if query.trim().is_empty() {
            return;
        }
        cx.spawn(async move |weak, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(120))
                .await;
            let snapshot = weak
                .update(cx, |this, _| {
                    if this.sidebar_search_request != request {
                        return None;
                    }
                    this.runtime.as_ref().map(|runtime| {
                        (
                            runtime.workspace.root().to_path_buf(),
                            runtime.index.revision_token(),
                            runtime.index.clone(),
                        )
                    })
                })
                .ok()
                .flatten();
            let Some((root, revision, index)) = snapshot else {
                return;
            };
            let hits = cx
                .background_executor()
                .spawn(async move { index.search_page(&query, 0, 101) })
                .await;
            let _ = weak.update(cx, |this, cx| {
                if this.sidebar_search_request != request {
                    return;
                }
                if this.runtime.as_ref().is_none_or(|runtime| {
                    runtime.workspace.root() != root || runtime.index.revision_token() != revision
                }) {
                    this.schedule_sidebar_search(this.sidebar_search_query.clone(), cx);
                    return;
                }
                this.sidebar_search_has_more = hits.len() > 100;
                this.sidebar_search_results = hits.into_iter().take(100).collect();
                this.sidebar_search_pending = false;
                cx.notify();
            });
        })
        .detach();
    }

    /// Inspect Git on a background thread and publish the snapshot into the
    /// active workspace if it is still the same load. Workspace scans never
    /// wait for Git, whose status walk can be slow for large parent repos.
    fn refresh_repository_async(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self
            .runtime
            .as_ref()
            .map(|runtime| runtime.workspace.root().to_path_buf())
        else {
            return;
        };
        self.repository_request = self.repository_request.wrapping_add(1);
        let request = self.repository_request;
        let expected_root = root.clone();
        cx.spawn(async move |weak, cx| {
            let repository = cx
                .background_executor()
                .spawn(async move { RepositoryState::inspect(&root) })
                .await;
            let _ = weak.update(cx, |this, cx| {
                if this.repository_request != request {
                    return;
                }
                let Some(runtime) = &mut this.runtime else {
                    return;
                };
                if runtime.workspace.root() != expected_root {
                    return;
                }
                runtime.developer.repository = repository;
                if matches!(this.modal, Some(ModalKind::DeveloperWorkspace)) {
                    cx.notify();
                }
            });
        })
        .detach();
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
            s
        };

        self.drop_request = self.drop_request.wrapping_add(1);
        self.pending_drop = None;
        if matches!(self.modal, Some(ModalKind::ConfirmDropImport { .. })) {
            self.modal = None;
        }
        self.previous_session = session.clone();
        self.open_tabs.clear();
        self.recovery_journal.forget_all();
        self.reading_callouts.clear();
        self.live_preview = session.live_preview;
        self.pane_tabs.clear();
        self.history.clear();
        self.expanded_folders.clear();
        self.selected_entry = None;
        self.selected_tag = None;
        self.sidebar_search_request = self.sidebar_search_request.wrapping_add(1);
        self.sidebar_search_query.clear();
        self.sidebar_search_results.clear();
        self.sidebar_search_has_more = false;
        self.sidebar_search_pending = false;
        self.file_filter.clear();
        self.file_filter_field
            .update(cx, |field, cx| field.set_text("", false, cx));
        self.graph_cache = None;
        self.graph_simulation = crate::graph::simulation::GraphSimulation::new();
        self.graph_simulation.set_motion(self.graph_motion);
        self.graph_label_slots.clear();
        self.graph_heat.clear();
        self.graph_selected = None;
        self.graph_camera_zoom = 1.0;
        self.graph_camera_pan = (0.0, 0.0);
        self.graph_generation = self.graph_generation.wrapping_add(1);
        self.graph_cache_key = None;
        self.graph_pan = (0.0, 0.0);
        self.graph_zoom = 1.0;
        self.graph_gesture = graph_view::GraphGesture::Idle;
        self.graph_hovered = None;
        self.graph_depth = 2;
        self.sidebar_search_field
            .update(cx, |field, cx| field.set_text("", false, cx));
        self.sidebar_width = session.sidebar_width;
        self.backlinks_open = session.backlinks_open;
        self.graph_open = session.graph_open;
        self.rename_generation = self.rename_generation.wrapping_add(1);
        self.rename_busy = false;
        self.property_generation = self.property_generation.wrapping_add(1);
        self.property_note = None;
        self.property_busy = false;
        self.daily_generation = self.daily_generation.wrapping_add(1);
        self.daily_loading = false;
        self.daily_tasks.clear();
        self.link_mentions_generation = self.link_mentions_generation.wrapping_add(1);
        self.link_mentions_pending = false;
        self.link_mentions.clear();
        self.plugins.reset_workspace(cx);
        self.runtime = Some(runtime);
        self.refresh_repository_async(cx);
        self.notify_recovery_available(cx);
        self.rebuild_tree_rows();

        let tabs_to_open = std::mem::take(&mut session.tabs);
        let active_to_restore = session.active.take();
        let reading_mode = session.reading;
        let positions = std::mem::take(&mut session.positions);
        let pane_layout = session.pane_layout.take();

        for note in tabs_to_open {
            self.open_note_internal(note, reading_mode, false, cx);
        }
        if let Some(active) = active_to_restore {
            self.open_note_internal(active, reading_mode, true, cx);
        }
        self.resizing_split = false;
        self.split_vertical = true;
        self.split_ratio = 0.5;
        if let Some(mut layout) = pane_layout {
            for key in layout.tabs.primary.iter().chain(&layout.tabs.secondary) {
                if let TabKey::Image(path) = key {
                    self.open_image_internal(path);
                }
            }
            let keys: Vec<_> = self.open_tabs.iter().map(TabItem::key).collect();
            layout.tabs.restore_loaded(&keys);
            layout.normalize_ratio();
            self.pane_tabs = layout.tabs;
            self.split_vertical = layout.vertical;
            self.split_ratio = layout.ratio;
        }
        self.restore_editor_positions(positions, cx);
        self.recent_notes = if session.recent_notes.is_empty() {
            self.open_tabs
                .iter()
                .rev()
                .filter_map(|tab| tab.note().map(|tab| tab.note.clone()))
                .collect()
        } else {
            session.recent_notes
        };
        if let Some(active) = self.active_note().cloned() {
            crate::navigation::switcher::remember_recent(&mut self.recent_notes, active);
        }
        if unreadable_count > 0 {
            self.push_toast(
                ToastKind::Info,
                format!("{unreadable_count} non-UTF-8 Markdown file(s) skipped from index"),
                cx,
            );
        }
        self.save_session_state(cx);
    }

    pub fn rebuild_tree_rows(&mut self) {
        if let Some(runtime) = &self.runtime {
            self.tree_rows = flatten_tree(runtime.workspace.tree(), &self.expanded_folders);
        } else {
            self.tree_rows.clear();
        }
    }

    /// Copy live editor cursors and scroll offsets into tab state. This keeps
    /// positions valid when switching tabs, which is why it runs before every
    /// session write.
    pub fn capture_editor_positions(&mut self, cx: &mut App) {
        for tab in &mut self.open_tabs {
            let TabItem::Note(tab) = tab else {
                continue;
            };
            let reading_y = -f32::from(tab.reading_scroll.offset().y);
            tab.reading_scroll_y = if reading_y.is_finite() {
                reading_y.max(0.0)
            } else {
                0.0
            };
            let Some(editor) = tab.editor.as_ref() else {
                continue;
            };
            let editor = editor.read(cx);
            tab.cursor = editor.cursor();
            tab.scroll_y = editor.scroll_position();
            tab.editor_mode = if tab.reading {
                EditorMode::Reading
            } else if editor.is_live_preview() {
                EditorMode::LivePreview
            } else {
                EditorMode::Source
            };
        }
    }

    /// Restore saved cursor/scroll offsets after a workspace's tabs are opened.
    fn restore_editor_positions(
        &mut self,
        positions: std::collections::BTreeMap<NoteId, crate::persistence::NotePosition>,
        cx: &mut App,
    ) {
        for tab in &mut self.open_tabs {
            let TabItem::Note(tab) = tab else {
                continue;
            };
            let Some(position) = positions.get(&tab.note) else {
                continue;
            };
            if let Some(mode) = position.mode {
                tab.reading = mode == EditorMode::Reading;
                tab.editor_mode = mode;
            }
            tab.reading_scroll_y = position.reading_scroll_y;
            tab.reading_scroll
                .restore(position.reading_anchor, position.reading_scroll_y);
            let Some(editor) = tab.editor.as_ref() else {
                continue;
            };
            editor.update(cx, |editor, cx| {
                if let Some(mode) = position.mode.filter(|mode| *mode != EditorMode::Reading) {
                    editor.set_live_preview(mode == EditorMode::LivePreview, cx);
                }
                editor.restore_reading_lines(position.reading_lines);
                editor.restore_position(position.cursor, position.scroll_y, cx);
            });
            tab.cursor = position.cursor;
            tab.scroll_y = position.scroll_y;
        }
    }

    pub fn save_session_state(&mut self, cx: &mut Context<Self>) {
        let result = self
            .capture_session_state(cx)
            .and_then(|()| self.persisted.lock().unwrap().save_background());
        match result {
            Ok(reply) => {
                cx.spawn(async move |weak, cx| {
                    let result = reply
                        .recv()
                        .await
                        .unwrap_or_else(|_| Err("Session writer stopped".into()));
                    if let Err(error) = result {
                        let _ = weak.update(cx, |this, cx| {
                            this.push_toast(
                                ToastKind::Error,
                                format!("Could not save the workspace session. {error}"),
                                cx,
                            );
                        });
                    }
                })
                .detach();
            }
            Err(error) => self.push_toast(
                ToastKind::Error,
                format!("Could not save the workspace session. {error}"),
                cx,
            ),
        }
    }

    fn try_save_session_state(&mut self, cx: &mut App) -> anyhow::Result<()> {
        self.capture_session_state(cx)?;
        self.persisted.lock().unwrap().save()
    }

    fn capture_session_state(&mut self, cx: &mut App) -> anyhow::Result<()> {
        self.capture_editor_positions(cx);
        let Some(runtime) = &self.runtime else {
            return Ok(());
        };
        let root_path = runtime.workspace.root();
        let tabs: Vec<NoteId> = self
            .open_tabs
            .iter()
            .filter_map(|t| t.note().map(|n| n.note.clone()))
            .collect();
        self.recovery_journal.retain_open_notes(root_path, &tabs);
        let active = self.active_note().cloned();
        let reading = self
            .active_tab_item()
            .and_then(|t| t.note())
            .is_some_and(|n| n.reading);
        let positions = self
            .open_tabs
            .iter()
            .filter_map(|tab| {
                tab.note().map(|note| {
                    (
                        note.note.clone(),
                        crate::persistence::NotePosition {
                            cursor: note.cursor,
                            scroll_y: note.scroll_y,
                            reading_scroll_y: note.reading_scroll_y,
                            reading_anchor: note.reading_scroll.anchor(),
                            mode: Some(note.editor_mode),
                            reading_lines: note
                                .editor
                                .as_ref()
                                .map_or(0, |editor| editor.read(cx).reading_lines()),
                        },
                    )
                })
            })
            .collect();

        let session = SessionState {
            recent_notes: self.recent_notes.clone(),
            tabs,
            active,
            reading,
            live_preview: self.live_preview,
            sidebar_width: self.sidebar_width,
            backlinks_open: self.backlinks_open,
            graph_open: self.graph_open,
            positions,
            pane_layout: Some(crate::persistence::PaneLayout {
                tabs: self.pane_tabs.clone(),
                vertical: self.split_vertical,
                ratio: self.split_ratio,
            }),
        };
        let mut persisted = self.persisted.lock().unwrap();
        persisted.set_session(root_path, session);
        Ok(())
    }

    // Follow GPUI's tab order, wrapping inside a visible dialog. The visited
    // handles also make a dialog with no eligible controls a safe stopping point.
    fn move_control_focus(&self, reverse: bool, window: &mut Window, cx: &mut App) {
        let mut visited = Vec::new();
        loop {
            if reverse {
                window.focus_prev();
            } else {
                window.focus_next();
            }
            let Some(focused) = window.focused(cx) else {
                break;
            };
            if self.modal.is_none() || self.modal_focus.contains_focused(window, cx) {
                break;
            }
            if visited.contains(&focused) {
                window.focus(&self.modal_focus);
                break;
            }
            visited.push(focused);
        }
    }

    /// Focus the active note's editor, or the root view while reading so
    /// navigation and undo actions still receive keyboard input.
    fn focus_active_editor(&self, window: &mut Window, cx: &mut App) {
        let target = self
            .active_tab_item()
            .and_then(|tab| tab.note())
            .filter(|note| !note.reading)
            .and_then(|note| note.editor.as_ref())
            .map(|editor| editor.read(cx).focus_handle(cx));
        window.focus(target.as_ref().unwrap_or(&self.focus_handle));
    }

    pub fn open_note(
        &mut self,
        note: NoteId,
        record_history: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let reading = self
            .active_tab_item()
            .and_then(|t| t.note())
            .is_some_and(|n| n.reading);
        self.open_note_then(note, reading, record_history, window, cx, |_, _, _| {});
    }

    fn open_note_internal(
        &mut self,
        note: NoteId,
        default_reading: bool,
        record_history: bool,
        cx: &mut Context<Self>,
    ) {
        self.note_open_request = self.note_open_request.wrapping_add(1);
        crate::navigation::switcher::remember_recent(&mut self.recent_notes, note.clone());
        self.plugins.leave_market();
        let key = TabKey::Note(note.clone());
        let mut expanded = false;
        for folder in ancestor_folders(note.as_path()) {
            expanded |= self.expanded_folders.insert(folder);
        }
        if expanded || !self.open_tabs.iter().any(|tab| tab.key() == key) {
            self.rebuild_tree_rows();
        }
        self.selected_entry = Some(note.as_path().to_path_buf());

        if self.open_tabs.iter().any(|t| t.key() == key) {
            self.pane_tabs.focus_or_open(key);
            if record_history {
                self.history.visit(note);
            }
            return;
        }

        let Some(runtime) = &self.runtime else {
            return;
        };
        let abs = runtime.workspace.note_path(&note);
        let loaded = match self.prepared_note.take() {
            Some((prepared_note, loaded)) if prepared_note == note => Ok(loaded),
            _ => opening::LoadedNote::read(&abs),
        };
        match loaded {
            Ok(loaded) => {
                let opening::LoadedNote {
                    prepared,
                    mtime,
                    revision: disk_revision,
                } = loaded;
                let editor = cx.new(|cx| {
                    let mut editor = NoteEditor::from_prepared(prepared, cx);
                    editor.set_live_preview(self.live_preview, cx);
                    editor.set_font_size(self.preferences.font_size, cx);
                    editor.set_line_height(self.preferences.line_height, cx);
                    editor.set_editor_width(self.preferences.editor_width, cx);
                    editor
                });
                let edited_note = note.clone();
                let editor_subscription =
                    cx.subscribe(&editor, move |this, editor, event: &EditorEvent, cx| {
                        this.handle_editor_event(&edited_note, &editor, event, cx);
                    });
                let note_tab = NoteTab {
                    note: note.clone(),
                    editor: Some(editor),
                    editor_subscription: Some(editor_subscription),
                    disk_mtime: mtime,
                    disk_revision,
                    disk_missing: false,
                    editor_mode: if self.live_preview {
                        EditorMode::LivePreview
                    } else {
                        EditorMode::Source
                    },
                    reading: default_reading,
                    reading_scroll: Default::default(),
                    reading_scroll_y: 0.0,
                    cursor: 0,
                    scroll_y: 0.0,
                    conflict: None,
                    pending_scroll_line: None,
                    last_edit_at: None,
                };
                self.open_tabs.push(TabItem::Note(note_tab));
                self.pane_tabs.open(key);
                if record_history {
                    self.history.visit(note);
                }
            }
            Err(err) => {
                self.push_toast(ToastKind::Error, format!("Cannot open {}: {err}", note), cx);
            }
        }
    }

    pub fn open_image(&mut self, relative: &Path, window: &mut Window, cx: &mut Context<Self>) {
        if self.open_image_internal(relative) {
            self.focus_active_editor(window, cx);
            self.save_session_state(cx);
            cx.notify();
        }
    }

    fn open_image_internal(&mut self, relative: &Path) -> bool {
        self.note_open_request = self.note_open_request.wrapping_add(1);
        self.plugins.leave_market();
        let Some(runtime) = &self.runtime else {
            return false;
        };
        if !crate::workspace::is_image_path(relative) {
            return false;
        }
        let Ok(abs) = crate::workspace::safe_join(runtime.workspace.root(), relative) else {
            return false;
        };
        if !abs.is_file() {
            return false;
        }
        let key = TabKey::Image(relative.to_path_buf());
        if !self.open_tabs.iter().any(|t| t.key() == key) {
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
        self.pane_tabs.focus_or_open(key);
        true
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
                    self.graph_open = false;
                    self.open_note(note, true, window, cx);
                }
            }
            FileKind::Image => {
                self.hide_sidebar_overlay();
                self.graph_open = false;
                self.open_image(relative, window, cx);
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

    pub fn close_tab_in_pane(
        &mut self,
        pane: SplitPane,
        key: &TabKey,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.note_open_request = self.note_open_request.wrapping_add(1);
        if !self.pane_tabs.tabs(pane).contains(key) {
            return;
        }
        if let Some(note) = key.note()
            && !self.save_note(note, cx)
        {
            return;
        }
        self.pane_tabs.close_in(pane, key);
        // The open-tab buffer is shared by both panes; drop it only once
        // neither pane lists the tab anymore.
        if self.pane_tabs.contains(key).is_none()
            && let Some(idx) = self.open_tabs.iter().position(|t| &t.key() == key)
        {
            let note = self.open_tabs[idx].note();
            let position = note.and_then(|tab| {
                tab.editor.as_ref().map(|entity| {
                    let editor = entity.read(cx);
                    crate::persistence::NotePosition {
                        cursor: editor.cursor(),
                        scroll_y: editor.scroll_position(),
                        reading_scroll_y: -f32::from(tab.reading_scroll.offset().y),
                        reading_anchor: tab.reading_scroll.anchor(),
                        mode: Some(if tab.reading {
                            EditorMode::Reading
                        } else if editor.is_live_preview() {
                            EditorMode::LivePreview
                        } else {
                            EditorMode::Source
                        }),
                        reading_lines: editor.reading_lines(),
                    }
                })
            });
            let live_preview = note
                .and_then(|tab| tab.editor.as_ref())
                .is_some_and(|editor| editor.read(cx).is_live_preview());
            self.closed_tabs.push(writing::ClosedTab {
                load: self.load_request,
                key: key.clone(),
                position,
                live_preview,
            });
            if self.closed_tabs.len() > 20 {
                self.closed_tabs.remove(0);
            }
            self.open_tabs.remove(idx);
            if let Some(note) = key.note()
                && let Some(runtime) = &self.runtime
            {
                self.recovery_journal.forget(runtime.workspace.root(), note);
            }
        }
        self.focus_active_editor(window, cx);
        self.save_session_state(cx);
        cx.notify();
    }

    pub fn set_sidebar_mode(
        &mut self,
        mode: SidebarMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.popup_menu = None;
        if mode != SidebarMode::Files {
            self.close_file_filter(window, cx);
        }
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
        if let ModalKind::InsertLink { selection } = modal {
            self.submit_insert_link(selection, value.trim(), window, cx);
            return;
        }
        if let ModalKind::ExtractNote { selection } = modal {
            self.submit_extract_note(selection, value.trim(), window, cx);
            return;
        }
        if matches!(modal, ModalKind::QuickCapture) {
            let body = value.as_str();
            if body.trim().is_empty() {
                self.push_toast(ToastKind::Error, "Capture text cannot be empty", cx);
                return;
            }
            self.submit_quick_capture(body.to_owned(), window, cx);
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
        if matches!(modal, ModalKind::RenameEntry { .. }) && !self.save_all_for_backup(cx) {
            return;
        }
        if let ModalKind::RenameEntry { relative, .. } = &modal {
            if let Some(note) = NoteId::parse(relative).filter(|note| note.is_markdown()) {
                self.show_note_rename(note, value.trim().to_string(), window, cx);
                return;
            }
        }
        if let ModalKind::RenameEntry { relative, .. } = &modal {
            if self.open_tabs.iter().any(|tab| {
                tab.note()
                    .is_some_and(|tab| tab.note.as_path().starts_with(relative))
            }) {
                self.push_toast(ToastKind::Error, "Close notes inside this folder before renaming it. Folder operations do not rewrite WikiLinks.", cx);
                return;
            }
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
                        runtime.add_note(note_id.clone(), "");
                        self.dismiss_modal(window, cx);
                        self.open_note_internal(note_id, false, true, cx);
                        self.focus_active_editor(window, cx);
                        self.save_session_state(cx);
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
                if let Err(error) = crate::note_rename::ensure_entry_relocation_safe(
                    &root,
                    runtime.index.links(),
                    &relative,
                ) {
                    self.push_toast(ToastKind::Error, error.to_string(), cx);
                    return;
                }
                match rename_entry(&root, &relative, new_name) {
                    Ok(new_rel) => {
                        self.remap_closed_paths(&relative, &new_rel, cx);
                        self.remap_open_entries(&relative, &new_rel, cx);
                        self.selected_entry = Some(new_rel);
                        self.dismiss_modal(window, cx);
                        self.refresh_workspace_sync(cx);
                        self.save_session_state(cx);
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
        self.trash_workspace_entry(relative, window, cx);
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

    /// Whether the user may dismiss the current modal with Esc or a
    /// backdrop click. Conflict resolution must be an explicit choice:
    /// silently closing it would leave the tab in an unexplained
    /// blocked-save state. Programmatic dismissals (after an action
    /// completes) bypass this guard via [`Self::dismiss_modal`].
    pub fn modal_is_dismissible(&self) -> bool {
        !matches!(self.modal, Some(ModalKind::ExternalConflict { .. }))
    }

    pub fn dismiss_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.pending_drop = None;
        if matches!(self.modal, Some(ModalKind::FindReplace { .. })) {
            self.clear_find_highlights(cx);
        }
        self.search_request_id += 1;
        self.search_pending = false;
        self.modal = None;
        self.modal_field = None;
        self.modal_subscription = None;
        self.focus_active_editor(window, cx);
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
        let Some((root, lease)) = self.runtime.as_ref().map(|runtime| {
            (
                runtime.workspace.root().to_path_buf(),
                runtime.lease.clone(),
            )
        }) else {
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
            let _lease = lease;
            let synced_root = root.clone();
            let result = cx
                .background_executor()
                .spawn(async move { crate::process::sync_git_workspace(&root) })
                .await;
            let _ = weak.update(cx, |this, cx| {
                this.syncing = false;
                if this
                    .runtime
                    .as_ref()
                    .is_some_and(|runtime| runtime.workspace.root() == synced_root)
                {
                    this.refresh_workspace_sync(cx);
                }
                match result {
                    Ok(()) => {
                        this.push_toast(ToastKind::Success, "Workspace synced", cx);
                    }
                    Err(error) => this.push_toast(ToastKind::Error, error.to_string(), cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Fade the status bar for a moment after an edit. One timer serves all
    /// keystrokes: each edit extends the deadline instead of spawning a task.
    fn quiet_status_bar(&mut self, cx: &mut Context<Self>) {
        let already_quiet = self
            .status_quiet_until
            .is_some_and(|until| until > Instant::now());
        self.status_quiet_until = Some(Instant::now() + Duration::from_millis(900));
        if !already_quiet {
            cx.notify();
        }
        if self.status_quiet_timer {
            return;
        }
        self.status_quiet_timer = true;
        cx.spawn(async move |weak, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(100))
                    .await;
                let keep_waiting = weak
                    .update(cx, |this, cx| {
                        if this
                            .status_quiet_until
                            .is_some_and(|until| until > Instant::now())
                        {
                            true
                        } else {
                            this.status_quiet_until = None;
                            this.status_quiet_timer = false;
                            cx.notify();
                            false
                        }
                    })
                    .unwrap_or(false);
                if !keep_waiting {
                    break;
                }
            }
        })
        .detach();
    }

    fn schedule_autosave(&mut self, note: NoteId, cx: &mut Context<Self>) {
        self.quiet_status_bar(cx);
        self.journal_draft(note.clone(), cx);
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
                        if this.syncing {
                            return true;
                        }
                        if this.open_tabs.iter().filter_map(TabItem::note).any(|tab| {
                            tab.note == note
                                && tab
                                    .editor
                                    .as_ref()
                                    .is_some_and(|editor| editor.read(cx).is_composing())
                        }) {
                            return true;
                        }
                        if this.pending_save.is_some() {
                            return true;
                        }
                        this.autosave_pending.remove(&note);
                        // Missing notes already have a rolling draft. Only explicit saves
                        // and close should retain an independent copy.
                        if !this
                            .open_tabs
                            .iter()
                            .filter_map(TabItem::note)
                            .any(|tab| tab.note == note && tab.disk_missing)
                        {
                            this.start_autosave(&note, cx);
                        }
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

    fn save_note(&mut self, note: &NoteId, cx: &mut Context<Self>) -> bool {
        // Explicit durability barriers join the worker before inspecting disk.
        // The worker never waits for a foreground callback.
        if !self.finish_pending_save(true, cx) {
            return false;
        }
        if self.syncing {
            self.push_toast(ToastKind::Info, "Saving is paused until Git sync finishes. Edits remain in the editor and recovery drafts.", cx);
            return false;
        }
        let Some((editor, expected_revision, conflict)) =
            self.open_tabs.iter().find_map(|tab| match tab {
                TabItem::Note(tab) if &tab.note == note => {
                    Some((tab.editor.clone(), tab.disk_revision, tab.conflict.clone()))
                }
                _ => None,
            })
        else {
            return false;
        };
        let Some(editor) = editor else {
            return false;
        };
        if editor.read(cx).is_composing() {
            self.push_toast(
                ToastKind::Info,
                "Finish text input before saving this note",
                cx,
            );
            return false;
        }
        if self
            .open_tabs
            .iter()
            .filter_map(TabItem::note)
            .any(|tab| &tab.note == note && tab.disk_missing)
        {
            let Some(runtime) = &self.runtime else {
                return false;
            };
            let result = self.recovery_journal.retain(
                runtime.lease.clone(),
                runtime.workspace.root().to_path_buf(),
                note.clone(),
                editor.read(cx).text().to_owned(),
            );
            return match result {
                Ok(_) => {
                    self.push_toast(ToastKind::Info, "This note is missing on disk. A recovery copy is saved in Recovery and Trash; restore it as a separate note.", cx);
                    true
                }
                Err(error) => {
                    self.push_toast(
                        ToastKind::Error,
                        format!("Could not preserve the missing note: {error}"),
                        cx,
                    );
                    false
                }
            };
        }
        if !editor.read(cx).is_dirty() {
            return true;
        }
        let text = editor.read(cx).text().to_string();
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
        let disk_text = match runtime.workspace.read_note(note) {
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
        if content_revision(&disk_text) != expected_revision {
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
                .and_then(|_| {
                    write_note_if_unchanged(
                        runtime.workspace.root(),
                        note,
                        &text,
                        expected_revision,
                    )
                })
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
            runtime.update_note(note.clone(), &text);
        }
        if let Some(TabItem::Note(tab)) = self
            .open_tabs
            .iter_mut()
            .find(|tab| matches!(tab, TabItem::Note(nt) if &nt.note == note))
        {
            tab.disk_mtime = modified_time(&path);
            tab.disk_revision = content_revision(&text);
            tab.conflict = None;
            tab.last_edit_at = None;
        }
        editor.update(cx, |editor, _| editor.mark_saved());
        self.clear_journal_draft(note, cx);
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
        if !self.finish_pending_save(true, cx) {
            return;
        }
        let Some(editor) = self
            .open_tabs
            .iter()
            .filter_map(TabItem::note)
            .find(|tab| tab.note == note)
            .and_then(|tab| tab.editor.as_ref())
        else {
            self.dismiss_modal(window, cx);
            return;
        };
        if editor.read(cx).is_composing() || editor.read(cx).text() != local_text {
            self.dismiss_modal(window, cx);
            self.push_toast(
                ToastKind::Info,
                "Your edits changed. Save again to review the latest versions.",
                cx,
            );
            return;
        }
        let Some(runtime) = &self.runtime else {
            return;
        };
        let path = runtime.workspace.note_path(&note);
        let current_disk = match runtime.workspace.read_note(&note) {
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
                    .and_then(|_| {
                        write_note_if_unchanged(
                            runtime.workspace.root(),
                            &note,
                            &local_text,
                            content_revision(&current_disk),
                        )
                    })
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
            if let Err(error) = runtime.history.capture_before_write(&note, &local_text) {
                self.push_toast(
                    ToastKind::Error,
                    format!("Could not preserve your edits in history: {error}"),
                    cx,
                );
                return;
            }
            current_disk
        };

        if let Some(runtime) = &mut self.runtime {
            runtime.update_note(note.clone(), &resulting_text);
        }
        if let Some(TabItem::Note(tab)) = self
            .open_tabs
            .iter_mut()
            .find(|tab| matches!(tab, TabItem::Note(open) if open.note == note))
        {
            if let Some(editor) = &tab.editor {
                editor.update(cx, |editor, _| {
                    editor.reload(resulting_text.clone());
                    editor.mark_saved();
                });
            }
            tab.disk_mtime = modified_time(&path);
            tab.disk_revision = content_revision(&resulting_text);
            tab.disk_missing = false;
            tab.conflict = None;
            tab.last_edit_at = None;
        }
        self.clear_journal_draft(&note, cx);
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

    pub fn close_active_tab(&mut self, _: &CloseTab, window: &mut Window, cx: &mut Context<Self>) {
        if self.plugins.market {
            self.close_plugins(window, cx);
            return;
        }
        if self.graph_open {
            self.toggle_graph(&ToggleGraph, window, cx);
            return;
        }
        if let Some(key) = self.active_tab_key().cloned() {
            self.close_tab_in_pane(self.pane_tabs.focused(), &key, window, cx);
        }
    }

    pub fn next_tab(&mut self, _: &NextTab, window: &mut Window, cx: &mut Context<Self>) {
        self.note_open_request = self.note_open_request.wrapping_add(1);
        if self.plugins.market {
            self.close_plugins(window, cx);
        }
        if self.graph_open && !self.open_tabs.is_empty() {
            self.toggle_graph(&ToggleGraph, window, cx);
            return;
        }
        if self.pane_tabs.cycle_focused(true).is_some() {
            if let Some(note) = self.active_note().cloned() {
                crate::navigation::switcher::remember_recent(&mut self.recent_notes, note);
            }
            self.focus_active_editor(window, cx);
            self.save_session_state(cx);
            cx.notify();
        }
    }

    pub fn prev_tab(&mut self, _: &PrevTab, window: &mut Window, cx: &mut Context<Self>) {
        self.note_open_request = self.note_open_request.wrapping_add(1);
        if self.plugins.market {
            self.close_plugins(window, cx);
        }
        if self.graph_open && !self.open_tabs.is_empty() {
            self.toggle_graph(&ToggleGraph, window, cx);
            return;
        }
        if self.pane_tabs.cycle_focused(false).is_some() {
            if let Some(note) = self.active_note().cloned() {
                crate::navigation::switcher::remember_recent(&mut self.recent_notes, note);
            }
            self.focus_active_editor(window, cx);
            self.save_session_state(cx);
            cx.notify();
        }
    }

    pub fn navigate_back(&mut self, _: &NavigateBack, window: &mut Window, cx: &mut Context<Self>) {
        self.remember_navigation_position(cx);
        if let Some(note) = self.history.back() {
            self.restore_navigation_visit(note, window, cx);
        }
    }

    pub fn navigate_forward(
        &mut self,
        _: &NavigateForward,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.remember_navigation_position(cx);
        if let Some(note) = self.history.forward() {
            self.restore_navigation_visit(note, window, cx);
        }
    }

    fn remember_navigation_position(&mut self, cx: &App) {
        let Some(tab) = self.active_tab_item().and_then(|item| item.note()) else {
            return;
        };
        let Some(editor) = &tab.editor else {
            return;
        };
        let editor = editor.read(cx);
        let position = crate::persistence::NotePosition {
            cursor: editor.cursor(),
            scroll_y: editor.scroll_position(),
            reading_scroll_y: (-f32::from(tab.reading_scroll.offset().y)).max(0.0),
            reading_anchor: tab.reading_scroll.anchor(),
            reading_lines: editor.reading_lines(),
            mode: Some(if tab.reading {
                EditorMode::Reading
            } else if editor.is_live_preview() {
                EditorMode::LivePreview
            } else {
                EditorMode::Source
            }),
        };
        let note = tab.note.clone();
        self.history.remember_position(note, position);
    }

    fn restore_navigation_visit(
        &mut self,
        note: NoteId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let position = self.history.current_position();
        let reading = self
            .active_tab_item()
            .and_then(|tab| tab.note())
            .is_some_and(|tab| tab.reading);
        self.open_note_then(
            note.clone(),
            reading,
            false,
            window,
            cx,
            move |this, window, cx| {
                if let Some(position) = position {
                    this.restore_editor_positions([(note, position)].into_iter().collect(), cx);
                    this.focus_active_editor(window, cx);
                    this.save_session_state(cx);
                }
            },
        );
    }

    pub fn toggle_sidebar(
        &mut self,
        _: &ToggleSidebar,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.focus_mode {
            self.focus_sidebar_open = !self.focus_sidebar_open;
            if !self.focus_sidebar_open {
                self.close_file_filter(window, cx);
                self.focus_active_editor(window, cx);
            }
            cx.notify();
            return;
        }
        let visible = self
            .sidebar_overlay
            .as_mut()
            .unwrap_or(&mut self.sidebar_open);
        *visible = !*visible;
        if !*visible {
            self.close_file_filter(window, cx);
            self.focus_active_editor(window, cx);
        }
        cx.notify();
    }

    /// Collapse the persistent chrome without changing the layout underneath.
    /// Leaving restores the sidebar, tab strip, header and status bar exactly
    /// as they were; focus mode itself is never persisted.
    pub fn toggle_focus_mode(
        &mut self,
        _: &ToggleFocusMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.focus_mode = !self.focus_mode;
        self.focus_sidebar_open = false;
        self.popup_menu = None;
        if self.focus_mode {
            self.focus_previous_sidebar_overlay = self.sidebar_overlay;
            self.sidebar_overlay = None;
        } else {
            self.sidebar_overlay = self.focus_previous_sidebar_overlay.take();
        }
        self.focus_active_editor(window, cx);
        cx.notify();
    }

    fn leave_focus_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.focus_mode {
            self.focus_mode = false;
            self.focus_sidebar_open = false;
            self.sidebar_overlay = self.focus_previous_sidebar_overlay.take();
            self.focus_active_editor(window, cx);
            cx.notify();
        }
    }

    pub fn toggle_backlinks(
        &mut self,
        _: &ToggleBacklinks,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.backlinks_open = !self.backlinks_open;
        if self.backlinks_open {
            // The strip is chrome, so revealing it has to leave focus mode.
            self.leave_focus_mode(window, cx);
        }
        self.save_session_state(cx);
        cx.notify();
    }

    pub fn toggle_graph(&mut self, _: &ToggleGraph, window: &mut Window, cx: &mut Context<Self>) {
        self.hide_sidebar_overlay();
        self.plugins.leave_market();
        self.graph_open = !self.graph_open;
        if self.graph_open {
            self.graph_simulation.set_motion(self.graph_motion);
            window.focus(&self.graph_focus);
        } else {
            self.focus_active_editor(window, cx);
        }
        self.save_session_state(cx);
        cx.notify();
    }

    pub fn set_theme(&mut self, _: &SetTheme, _window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.modal, Some(ModalKind::ThemePicker { .. })) {
            self.step_theme_preview(true, cx);
            return;
        }
        let catalog = &crate::themes::CATALOG;
        let next_index = catalog
            .iter()
            .position(|entry| entry.id == self.preferences.theme_id)
            .map(|i| (i + 1) % catalog.len())
            .unwrap_or(0);
        let mut preferences = self.preferences.clone();
        preferences.theme_id = catalog[next_index].id.clone();
        self.apply_preferences(preferences, cx);
    }

    fn handle_file_drop(&mut self, paths: &ExternalPaths, _: &mut Window, cx: &mut Context<Self>) {
        self.drop_paths.clear();
        if self.modal.is_some() || self.scanning {
            return;
        }
        let Some(runtime) = &self.runtime else {
            self.push_toast(
                ToastKind::Info,
                "Open a workspace before dropping files",
                cx,
            );
            return;
        };
        let root = runtime.workspace.root().to_owned();
        let paths = paths.paths().to_vec();
        if !paths.is_empty()
            && paths
                .iter()
                .all(|path| crate::workspace::attachments::is_supported_image(path))
        {
            if let Some(note) = self.active_note().cloned()
                && let Some(editor) = self.editor_for_tab_key(&TabKey::Note(note.clone()))
            {
                self.attach_images(&note, &editor, paths, None, cx);
            } else {
                self.push_toast(
                    ToastKind::Info,
                    "Open an editable note to attach images",
                    cx,
                );
            }
            return;
        }
        self.drop_request = self.drop_request.wrapping_add(1);
        let request = self.drop_request;
        cx.spawn(async move |weak, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { crate::workspace::import::ImportPlan::build(&root, &paths) })
                .await;
            let _ = weak.update(cx, |this, cx| {
                if this.drop_request != request || this.modal.is_some() || this.scanning {
                    return;
                }
                match result {
                    Ok(plan) if plan.files.is_empty() => this.push_toast(
                        ToastKind::Info,
                        format!(
                            "No new notes to import. {} already present or duplicated, {} skipped.",
                            plan.existing, plan.skipped
                        ),
                        cx,
                    ),
                    Ok(plan) => {
                        this.modal = Some(ModalKind::ConfirmDropImport {
                            to_import: plan.files.len(),
                            skip_existing: plan.existing,
                            skip_non_md: plan.skipped,
                        });
                        this.pending_drop = Some(plan);
                        cx.notify();
                    }
                    Err(error) => this.push_toast(
                        ToastKind::Error,
                        format!("Could not inspect dropped files: {error}"),
                        cx,
                    ),
                }
            });
        })
        .detach();
    }

    fn confirm_drop_import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(plan) = self.pending_drop.take() else {
            return;
        };
        self.dismiss_modal(window, cx);
        let Some(runtime) = &self.runtime else { return };
        let lease = runtime.lease.clone();
        let root = runtime.workspace.root().to_owned();
        cx.spawn(async move |weak, cx| {
            let total = plan.files.len();
            let imported = cx.background_executor().spawn(async move {
                plan.files.iter().filter(|file| file.copy(&root).is_ok()).count()
            }).await;
            let _ = weak.update(cx, |this, cx| {
                if !this.runtime.as_ref().is_some_and(|rt| std::sync::Arc::ptr_eq(&rt.lease, &lease)) {
                    return;
                }
                this.refresh_workspace_sync(cx);
                if imported == total {
                    this.push_toast(ToastKind::Success, format!("Imported {imported} note(s)"), cx);
                } else {
                    this.push_toast(ToastKind::Error, format!("Imported {imported} of {total} notes. Check file names, permissions and available space."), cx);
                }
            });
        }).detach();
    }

    fn cancel_drop_import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.dismiss_modal(window, cx);
    }

    /// Confirm a drag-and-drop move (user clicked Confirm in the dialog).
    pub fn confirm_drag_move(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.save_all_for_backup(cx) {
            return;
        }
        self.execute_drag_move(window, cx);
        self.modal = None;
        cx.notify();
    }

    fn remap_closed_paths(&mut self, old: &Path, new: &Path, cx: &mut Context<Self>) {
        self.remap_recent_notes(old, new);
        let Some(runtime) = &self.runtime else {
            return;
        };
        let remapped: Vec<_> = runtime
            .index
            .links()
            .notes()
            .filter_map(|note| {
                let suffix = note.as_path().strip_prefix(old).ok()?;
                Some((note.clone(), NoteId::parse(new.join(suffix))?))
            })
            .collect();
        let key = crate::persistence::workspace_key(runtime.workspace.root());
        for (old, new) in remapped {
            self.history.rename_note(&old, &new);
        }
        let result = self
            .persisted
            .lock()
            .map_err(|_| anyhow::anyhow!("Bookmarks lock unavailable"))
            .and_then(|mut state| {
                let mut changed = false;
                if let Some(bookmarks) = state.bookmarks.get_mut(&key) {
                    for bookmark in bookmarks {
                        changed |= bookmark.rename_prefix(old, new);
                    }
                }
                if changed {
                    state.save()?;
                }
                Ok(())
            });
        if let Err(error) = result {
            self.push_toast(
                ToastKind::Error,
                format!("Folder moved; could not update bookmarks: {error}"),
                cx,
            );
        }
    }

    /// Cancel a drag-and-drop move (user clicked Cancel in the dialog).
    pub fn cancel_drag_move(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.pending_drag_source = None;
        self.pending_drag_target = None;
        self.modal = None;
        cx.notify();
        let _ = window;
    }

    fn remap_open_entries(&mut self, source: &Path, destination: &Path, cx: &mut Context<Self>) {
        let root = self
            .runtime
            .as_ref()
            .map(|runtime| runtime.workspace.root().to_path_buf());
        for item in &mut self.open_tabs {
            match item {
                TabItem::Note(tab) => {
                    let key = TabKey::Note(tab.note.clone()).remap(source, destination);
                    if let TabKey::Note(note) = key
                        && note != tab.note
                    {
                        self.history.rename_note(&tab.note, &note);
                        tab.note = note.clone();
                        if let Some(editor) = &tab.editor {
                            tab.editor_subscription = Some(cx.subscribe(
                                editor,
                                move |this, editor, event: &EditorEvent, cx| {
                                    this.handle_editor_event(&note, &editor, event, cx);
                                },
                            ));
                        }
                    }
                }
                TabItem::Image(tab) => {
                    if let TabKey::Image(relative) =
                        TabKey::Image(tab.relative.clone()).remap(source, destination)
                    {
                        tab.relative = relative;
                        if let Some(root) = &root {
                            tab.absolute = root.join(&tab.relative);
                        }
                        tab.name = tab
                            .relative
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned();
                    }
                }
            }
        }
        self.pane_tabs.remap(source, destination);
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

        if let Some(note) = NoteId::parse(&source).filter(|note| note.is_markdown()) {
            if let Some(name) = source.file_name() {
                if let Some(destination) = NoteId::parse(target.join(name)) {
                    self.show_note_move(note, destination, window, cx);
                    return;
                }
            }
        }
        if self.open_tabs.iter().any(|tab| {
            tab.note()
                .is_some_and(|tab| tab.note.as_path().starts_with(&source))
        }) {
            self.push_toast(ToastKind::Error, "Close notes inside this folder before moving it. Folder operations do not rewrite WikiLinks.", cx);
            return;
        }
        let Some(runtime) = &mut self.runtime else {
            return;
        };

        let root = runtime.workspace.root().to_path_buf();
        if let Err(error) =
            crate::note_rename::ensure_entry_relocation_safe(&root, runtime.index.links(), &source)
        {
            self.push_toast(ToastKind::Error, error.to_string(), cx);
            return;
        }
        let result = move_entry(&root, &source, &target);

        match result {
            Ok(new_relative) => {
                if let Ok(ws) = runtime.workspace.refresh() {
                    runtime.workspace = ws;
                }
                self.remap_closed_paths(&source, &new_relative, cx);
                self.remap_open_entries(&source, &new_relative, cx);
                self.refresh_workspace_sync(cx);
                self.save_session_state(cx);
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

    fn render_drop_overlay(&self, _cx: &mut Context<Self>) -> impl IntoElement {
        let hint = "Drop Markdown files or folders to import";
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
        self.toggle_reading_mode(false, window, cx);
    }

    /// Toggle the active note between reading and writing. When
    /// `preserve_live_preview` is set (the Esc toggle), returning from
    /// reading restores Live Preview instead of forcing Source mode, so
    /// Esc round-trips Writing <-> Reading.
    fn toggle_reading_mode(
        &mut self,
        preserve_live_preview: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self.active_tab_item().and_then(TabItem::note) else {
            return;
        };
        let view = if !tab.reading {
            EditorMode::Reading
        } else if preserve_live_preview
            && tab
                .editor
                .as_ref()
                .is_some_and(|editor| editor.read(cx).is_live_preview())
        {
            EditorMode::LivePreview
        } else {
            EditorMode::Source
        };
        self.select_document_view(view, window, cx);
    }

    fn apply_live_preview(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.live_preview = enabled;
        if let Some(editor) = self
            .active_tab_item()
            .and_then(|tab| tab.note())
            .and_then(|tab| tab.editor.clone())
        {
            editor.update(cx, |editor, cx| editor.set_live_preview(enabled, cx));
        }
    }

    pub fn toggle_live_preview(
        &mut self,
        _: &ToggleLivePreview,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self.active_tab_item().and_then(TabItem::note) else {
            return;
        };
        let view = if tab.reading
            || !tab
                .editor
                .as_ref()
                .is_some_and(|editor| editor.read(cx).is_live_preview())
        {
            EditorMode::LivePreview
        } else {
            EditorMode::Source
        };
        self.select_document_view(view, window, cx);
    }

    pub fn open_daily_note(&mut self, _: &DailyNote, window: &mut Window, cx: &mut Context<Self>) {
        self.open_daily_date(local_date_string(), window, cx);
    }

    pub fn show_command_palette(
        &mut self,
        _: &CommandPalette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.command_filter.clear();
        self.command_selected = 0;
        self.command_scroll.scroll_to_item(0);

        let field = cx.new(|cx| TextField::new("Search commands...", cx));
        let sub = cx.subscribe_in(&field, window, |this, _, event, window, cx| match event {
            TextFieldEvent::Changed(value) => {
                this.command_filter = value.clone();
                this.command_selected = 0;
                this.command_scroll.scroll_to_item(0);
                cx.notify();
            }
            TextFieldEvent::Submit(_) => this.run_selected_command(window, cx),
            TextFieldEvent::Cancel => this.dismiss_modal(window, cx),
        });
        field.read(cx).focus(window);

        self.modal = Some(ModalKind::CommandPalette);
        self.modal_field = Some(field);
        self.modal_subscription = Some(sub);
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
        if self.runtime.is_none() {
            self.push_toast(ToastKind::Info, "Open a workspace first", cx);
            return;
        }
        self.modal = Some(ModalKind::DeveloperWorkspace);
        cx.notify();
        self.refresh_repository_async(cx);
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
        if matches!(runtime.developer.repository, RepositoryState::Pending) {
            self.push_toast(
                ToastKind::Info,
                "Still checking the Git repository; try again in a moment",
                cx,
            );
            return;
        }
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
                    runtime.add_note(note.clone(), &contents);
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
        let expected_current = match runtime.workspace.read_note(&note) {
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
        if !self.finish_pending_save(true, cx) {
            return;
        }
        if self
            .open_tabs
            .iter()
            .filter_map(TabItem::note)
            .find(|tab| tab.note == note)
            .and_then(|tab| tab.editor.as_ref())
            .is_none_or(|editor| editor.read(cx).is_dirty() || editor.read(cx).is_composing())
        {
            self.dismiss_modal(window, cx);
            self.push_toast(
                ToastKind::Info,
                "Open and save the note before restoring a version. Your edits are unchanged.",
                cx,
            );
            return;
        }
        let Some(runtime) = &self.runtime else {
            return;
        };
        let path = runtime.workspace.note_path(&note);
        let current = match runtime.workspace.read_note(&note) {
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
            .and_then(|_| {
                write_note_if_unchanged(
                    runtime.workspace.root(),
                    &note,
                    &contents,
                    content_revision(&current),
                )
            });
        if let Err(error) = result {
            self.push_toast(
                ToastKind::Error,
                format!("Could not restore version: {error}"),
                cx,
            );
            return;
        }
        if let Some(runtime) = &mut self.runtime {
            runtime.update_note(note.clone(), &contents);
        }
        if let Some(TabItem::Note(tab)) = self
            .open_tabs
            .iter_mut()
            .find(|tab| matches!(tab, TabItem::Note(open) if open.note == note))
        {
            if let Some(editor) = &tab.editor {
                editor.update(cx, |editor, _| {
                    editor.reload(contents.clone());
                    editor.mark_saved();
                });
            }
            tab.disk_mtime = modified_time(&path);
            tab.disk_revision = content_revision(&contents);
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
                runtime.add_note(note.clone(), &template.contents);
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
        if self.popup_menu.take().is_some() {
            self.focus_active_editor(window, cx);
            cx.notify();
        } else if self.modal.is_some() && self.modal_is_dismissible() {
            self.dismiss_modal(window, cx);
        } else if self.modal.is_none() && self.focus_mode && self.focus_sidebar_open {
            self.focus_sidebar_open = false;
            self.close_file_filter(window, cx);
            self.focus_active_editor(window, cx);
            cx.notify();
        } else if self.modal.is_none() && self.focus_mode {
            self.leave_focus_mode(window, cx);
        } else if self.modal.is_none() && self.sidebar_overlay == Some(true) {
            self.toggle_sidebar(&ToggleSidebar, window, cx);
        } else if self.modal.is_none() && self.plugins.visible() {
            self.plugin_back(window, cx);
        } else if self.modal.is_none()
            && !self.graph_open
            && self.active_tab_item().and_then(|tab| tab.note()).is_some()
        {
            // Nothing left for Esc to dismiss: toggle Reading <-> writing
            // like Vim's Esc leaving insert mode (and back again).
            self.toggle_reading_mode(true, window, cx);
        } else if self.modal.is_none() {
            self.focus_active_editor(window, cx);
        }
    }

    /// Split the editor area vertically.
    pub fn split_vertical_action(
        &mut self,
        _: &crate::app::actions::SplitVertical,
        _window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        self.begin_split(true, cx);
    }

    /// Split the editor area horizontally.
    pub fn split_horizontal_action(
        &mut self,
        _: &crate::app::actions::SplitHorizontal,
        _window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        self.begin_split(false, cx);
    }

    /// Put the active note in the primary pane and the next open note tab in
    /// the secondary pane. Splitting needs two note tabs so both panes have
    /// independent buffers. Asking for another split while split changes the
    /// orientation without disturbing the pane contents or sizes.
    fn begin_split(&mut self, vertical: bool, cx: &mut Context<Self>) {
        if self.pane_tabs.is_split() {
            if self.split_vertical != vertical {
                self.split_vertical = vertical;
                cx.notify();
            }
            return;
        }
        let Some(active) = self.active_tab_key().cloned() else {
            return;
        };
        if self.editor_for_tab_key(&active).is_none() {
            self.push_toast(ToastKind::Info, "Open a Markdown note before splitting", cx);
            return;
        }
        let secondary = self.open_tabs.iter().find_map(|tab| {
            let key = tab.key();
            if key == active || tab.note().and_then(|note| note.editor.as_ref()).is_none() {
                return None;
            }
            Some(key)
        });
        let Some(secondary) = secondary else {
            self.push_toast(
                ToastKind::Info,
                "Open another note tab before splitting",
                cx,
            );
            return;
        };
        if self.pane_tabs.begin_split(active, secondary) {
            self.split_vertical = vertical;
            self.split_ratio = 0.5;
            cx.notify();
        }
    }

    /// Remove the split and merge both tab lists back together.
    pub fn unsplit_action(
        &mut self,
        _: &crate::app::actions::Unsplit,
        _window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        if self.pane_tabs.is_split() {
            self.resizing_split = false;
            self.pane_tabs.unsplit();
            cx.notify();
        }
    }

    /// Focus the primary pane.
    pub fn focus_primary_action(
        &mut self,
        _: &crate::app::actions::FocusPrimary,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        if self.pane_tabs.focus_pane(SplitPane::Primary) {
            self.focus_active_editor(window, cx);
            cx.notify();
        }
    }

    /// Focus the secondary pane.
    pub fn focus_secondary_action(
        &mut self,
        _: &crate::app::actions::FocusSecondary,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        if self.pane_tabs.focus_pane(SplitPane::Secondary) {
            self.focus_active_editor(window, cx);
            cx.notify();
        }
    }

    /// Move the focused pane's active tab into the other pane.
    pub fn move_tab_to_other_pane_action(
        &mut self,
        _: &crate::app::actions::MoveTabToOtherPane,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        if self.pane_tabs.move_active_between_panes().is_some() {
            self.focus_active_editor(window, cx);
            self.save_session_state(cx);
            cx.notify();
        }
    }
}

impl Render for NodusRoot {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let revision = self
            .runtime
            .as_ref()
            .map(|runtime| runtime.index.revision_token());
        if matches!(self.modal, Some(ModalKind::SearchPanel))
            && !self.search_query.trim().is_empty()
            && self.search_revision != revision
        {
            self.schedule_search_panel(self.search_query.clone(), cx);
        }
        if !self.sidebar_search_query.trim().is_empty() && self.sidebar_search_revision != revision
        {
            self.schedule_sidebar_search(self.sidebar_search_query.clone(), cx);
        }
        // Preview belongs to the picker. Closing or replacing it automatically
        // restores the saved choice, even if the OS appearance changed meanwhile.
        self.theme = theme::resolve(
            self.displayed_theme_id(),
            &self.preferences,
            self.system_is_light,
        );
        theme::set_active(self.theme);
        if !self.focus_mode {
            if sidebar::needs_overlay(self.sidebar_width, f32::from(window.viewport_size().width)) {
                self.sidebar_overlay.get_or_insert(false);
            } else {
                self.sidebar_overlay = None;
            }
        }
        if (self.modal.is_some() || self.scanning)
            && self.popup_menu.take().is_some()
            && self.popup_focus.is_focused(window)
        {
            window.focus(&self.focus_handle);
        }
        if self.popup_menu.is_some() && !self.popup_focus.is_focused(window) {
            window.focus(&self.popup_focus);
        }
        if self.modal.is_some()
            && self.modal_field.is_none()
            && !self.modal_focus.contains_focused(window, cx)
        {
            window.focus(&self.modal_focus);
        }
        let toast_now = Instant::now();
        let toast_dt = toast_now
            .duration_since(self.toast_last_tick)
            .as_secs_f32()
            .clamp(0.0, 0.05);
        self.toast_last_tick = toast_now;
        if self.advance_toasts(toast_dt) {
            window.request_animation_frame();
        }
        self.advance_refresh_spin(window);
        div()
            .tab_group()
            .tab_stop(false)
            .size_full()
            .bg(self.theme.shell)
            .font_family(typography::UI_FONT)
            .font_weight(typography::REGULAR)
            .text_size(px(typography::UI_SIZE))
            .line_height(gpui::relative(
                typography::UI_LINE_HEIGHT / typography::UI_SIZE,
            ))
            .text_color(self.theme.fg)
            .key_context("NodusRoot")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(|this, _: &FocusNextControl, window, cx| {
                this.move_control_focus(false, window, cx)
            }))
            .on_action(cx.listener(|this, _: &FocusPreviousControl, window, cx| {
                this.move_control_focus(true, window, cx)
            }))
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                if this.modal.is_some() && event.keystroke.key == "tab" {
                    this.move_control_focus(event.keystroke.modifiers.shift, window, cx);
                    window.prevent_default();
                    cx.stop_propagation();
                }
            }))
            .on_action(cx.listener(Self::open_workspace_action))
            .on_action(cx.listener(Self::create_workspace_action))
            .on_action(cx.listener(Self::refresh_workspace))
            .on_action(cx.listener(Self::open_new_note_modal))
            .on_action(cx.listener(Self::insert_link_action))
            .on_action(cx.listener(Self::attach_image_action))
            .on_action(cx.listener(Self::insert_template_action))
            .on_action(cx.listener(Self::extract_selection_action))
            .on_action(cx.listener(Self::reopen_closed_tab))
            .on_action(cx.listener(Self::open_quick_switcher))
            .on_action(cx.listener(Self::open_search_panel))
            .on_action(cx.listener(Self::open_quick_capture))
            .on_action(cx.listener(Self::open_vault_health))
            .on_action(cx.listener(Self::open_project_board))
            .on_action(cx.listener(Self::open_resume))
            .on_action(cx.listener(Self::open_note_history))
            .on_action(cx.listener(Self::open_template_picker))
            .on_action(cx.listener(Self::open_developer_workspace))
            .on_action(cx.listener(Self::open_code_capture))
            .on_action(cx.listener(Self::open_daily_note))
            .on_action(cx.listener(Self::show_command_palette))
            .on_action(cx.listener(Self::find_in_note_action))
            .on_action(cx.listener(Self::replace_in_note_action))
            .on_action(cx.listener(Self::split_vertical_action))
            .on_action(cx.listener(Self::split_horizontal_action))
            .on_action(cx.listener(Self::unsplit_action))
            .on_action(cx.listener(Self::move_tab_to_other_pane_action))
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
            .on_action(cx.listener(Self::toggle_focus_mode))
            .on_action(cx.listener(Self::toggle_backlinks))
            .on_action(cx.listener(Self::toggle_graph))
            .on_action(cx.listener(Self::set_theme))
            .on_action(cx.listener(Self::toggle_reading))
            .on_action(cx.listener(Self::toggle_live_preview))
            .on_action(cx.listener(Self::save_active_note))
            .on_action(cx.listener(Self::undo_reading))
            .on_action(cx.listener(Self::redo_reading))
            .on_key_down(cx.listener(Self::wiki_link_picker_key))
            .on_action(cx.listener(Self::sync_vault))
            .on_action(cx.listener(Self::show_shortcuts))
            .on_action(
                cx.listener(|this, _: &OpenSettings, window, cx| this.show_settings(window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &OpenBookmarks, window, cx| this.show_bookmarks(window, cx)),
            )
            .on_action(cx.listener(Self::dismiss_overlay_action))
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, window, cx| {
                if this.resizing_sidebar {
                    let max_width = (f32::from(window.viewport_size().width)
                        - theme::MIN_CONTENT_WIDTH
                        - theme::PANEL_GAP)
                        .clamp(theme::SIDEBAR_MIN_WIDTH, theme::SIDEBAR_MAX_WIDTH);
                    this.sidebar_width = (f32::from(ev.position.x) - theme::PANEL_GAP / 2.0)
                        .clamp(theme::SIDEBAR_MIN_WIDTH, max_width);
                    cx.notify();
                } else if this.resizing_split {
                    this.drag_split(ev.position, cx);
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _: &MouseUpEvent, _, cx| {
                    if this.resizing_sidebar {
                        this.resizing_sidebar = false;
                        this.save_session_state(cx);
                    }
                    if this.resizing_split {
                        this.resizing_split = false;
                        cx.notify();
                    }
                }),
            )
            .on_drag_move::<ExternalPaths>(cx.listener(
                |this, event: &gpui::DragMoveEvent<ExternalPaths>, _, cx| {
                    let paths = event.drag(cx).paths();
                    if this.drop_paths != paths {
                        this.drop_paths = paths.to_vec();
                        cx.notify();
                    }
                },
            ))
            .on_drop(cx.listener(Self::handle_file_drop))
            .relative()
            .flex()
            .flex_col()
            .when(!self.focus_mode, |el| el.child(self.render_top_strip(cx)))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .relative()
                    .when(
                        !self.focus_mode && self.sidebar_overlay.is_none() && self.sidebar_open,
                        |el| el.child(render_sidebar(self, window, cx)),
                    )
                    .child(self.render_main_area(window, cx))
                    .when(
                        !self.focus_mode && self.sidebar_overlay == Some(true),
                        |el| {
                            el.child(
                                div()
                                    .id("sidebar-backdrop")
                                    .absolute()
                                    .inset_0()
                                    .occlude()
                                    .bg(self.theme.backdrop)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.toggle_sidebar(&ToggleSidebar, window, cx);
                                    })),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .top_0()
                                    .bottom_0()
                                    .left_0()
                                    .child(render_sidebar(self, window, cx)),
                            )
                        },
                    )
                    .when(self.focus_mode && self.focus_sidebar_open, |el| {
                        el.child(
                            div()
                                .id("focus-sidebar-backdrop")
                                .absolute()
                                .inset_0()
                                .occlude()
                                .bg(self.theme.backdrop)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.toggle_sidebar(&ToggleSidebar, window, cx);
                                })),
                        )
                        .child(
                            div()
                                .absolute()
                                .top_0()
                                .bottom_0()
                                .left_0()
                                .child(render_sidebar(self, window, cx)),
                        )
                    }),
            )
            .when_some(self.modal.clone(), |el, modal| {
                el.child(self.render_modal(modal, window, cx))
            })
            .when(self.popup_menu.is_some(), |el| {
                el.child(self.render_popup_menu(cx))
            })
            .when(!self.toasts.is_empty(), |el| {
                el.child(self.render_toasts(cx))
            })
            .when(cx.has_active_drag() && !self.drop_paths.is_empty(), |el| {
                el.child(self.render_drop_overlay(cx))
            })
    }
}

impl NodusRoot {
    fn render_top_strip(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let ws_name: SharedString = self
            .runtime
            .as_ref()
            .map(|r| r.workspace.name().to_string())
            .unwrap_or_else(|| "Open workspace".into())
            .into();
        div()
            .h(px(theme::HEADER_HEIGHT))
            .flex_shrink_0()
            .px(px(10.0))
            .flex()
            .items_center()
            .gap(px(5.0))
            .child(
                icon_button_with_tooltip(
                    "hdr-sidebar",
                    "sidebar",
                    if self.sidebar_visible() {
                        "Hide sidebar"
                    } else {
                        "Show sidebar"
                    },
                    false,
                    self.theme,
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.toggle_sidebar(&ToggleSidebar, window, cx)
                })),
            )
            .child(
                div()
                    .id("hdr-workspace-switcher")
                    .tab_index(0)
                    .key_context("NodusControl")
                    .border_1()
                    .border_color(theme::hsla(0.0, 0.0, 0.0, 0.0))
                    .focus(|style| style.border_color(self.theme.focus))
                    .max_w(px(174.0))
                    .px(px(7.0))
                    .h(px(28.0))
                    .rounded(px(5.0))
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
                    .child(icon("nodus", 20.0, self.theme.accent))
                    .child(
                        div()
                            .min_w_0()
                            .text_sm()
                            .text_color(self.theme.fg)
                            .line_clamp(1)
                            .text_ellipsis()
                            .child(ws_name),
                    )
                    .child(icon("chevron-down", 12.0, self.theme.dim)),
            )
            .when(
                !self.pane_tabs.is_split() || self.graph_open || self.plugins.market,
                |el| el.child(self.render_tab_bar(cx)),
            )
            .when(self.runtime.is_some(), |el| {
                el.child(
                    icon_button_with_tooltip("tab-new-note", "plus", "New note", false, self.theme)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open_new_note_modal(&NewNote, window, cx)
                        })),
                )
            })
    }

    fn tab_document_path(&self, tab: Option<&TabItem>) -> String {
        if self.plugins.market {
            "Plugins".to_owned()
        } else if self.graph_open {
            "Graph".to_owned()
        } else {
            tab.map(|tab| match tab {
                TabItem::Note(tab) => tab.note.to_string(),
                TabItem::Image(tab) => tab.relative.display().to_string(),
            })
            .unwrap_or_default()
        }
    }

    fn active_document_path(&self) -> String {
        self.tab_document_path(self.active_tab_item())
    }

    fn render_note_header(
        &self,
        pane: Option<SplitPane>,
        width: gpui::Pixels,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let pane_id = pane.map(pane_index).unwrap_or(0);
        let pane_is_active =
            pane.is_none_or(|pane| !self.pane_tabs.is_split() || self.pane_tabs.focused() == pane);
        let compact = width < px(560.0);
        let key = match pane {
            Some(pane) => self.pane_tabs.active(pane),
            None => self.active_tab_key(),
        };
        let current_tab = key.and_then(|key| self.tab_item_by_key(key));
        let active_title = self.tab_document_path(current_tab);
        let active_note_open = current_tab.and_then(|tab| tab.note()).is_some();
        let current_view = if current_tab
            .and_then(|tab| tab.note())
            .is_some_and(|tab| tab.reading)
        {
            EditorMode::Reading
        } else if current_tab
            .and_then(|tab| tab.note())
            .and_then(|tab| tab.editor.as_ref())
            .is_some_and(|editor| editor.read(cx).is_live_preview())
        {
            EditorMode::LivePreview
        } else {
            EditorMode::Source
        };
        let update_active = self.checking_update
            || self.update_available.is_some()
            || !matches!(self.update_download, UpdateDownload::Idle);
        div()
            .h(px(theme::HEADER_HEIGHT))
            .flex_shrink_0()
            .px(px(8.0))
            .flex()
            .items_center()
            .gap(px(6.0))
            .child({
                let path_theme = self.theme;
                let (parent, name) = active_title
                    .rsplit_once(['/', '\\'])
                    .unwrap_or(("", &active_title));
                let path_tip = active_title.clone();
                div()
                    .id(("hdr-active-path", pane_id))
                    .when(
                        pane_is_active
                            && !active_title.is_empty()
                            && !self.graph_open
                            && !self.plugins.market,
                        |el| {
                            el.track_focus(&self.path_focus)
                                .tab_index(0)
                                .key_context("NodusControl")
                                .border_1()
                                .border_color(theme::hsla(0., 0., 0., 0.))
                                .rounded(px(theme::CONTROL_RADIUS))
                                .focus(|style| style.border_color(path_theme.focus))
                        },
                    )
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(7.0))
                    .text_sm()
                    .overflow_hidden()
                    .tooltip(move |_, cx| {
                        cx.new(|_| crate::app::components::LabelTooltip {
                            label: path_tip.clone(),
                            theme: path_theme,
                        })
                        .into()
                    })
                    .when(!parent.is_empty() && width >= px(780.0), |el| {
                        el.child(
                            div()
                                .max_w(gpui::relative(0.4))
                                .min_w_0()
                                .line_clamp(1)
                                .text_ellipsis()
                                .text_color(path_theme.muted)
                                .child(parent.to_owned()),
                        )
                        .child(div().text_color(path_theme.dim).child("/"))
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .line_clamp(1)
                            .text_ellipsis()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(path_theme.fg)
                            .child(name.to_owned()),
                    )
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(3.0))
                    .when(
                        active_note_open && !self.graph_open && !self.plugins.market,
                        |el| {
                            // Document-mode segmented control. Only the active
                            // segment carries its text label; inactive segments
                            // are icon-only with tooltips. That keeps the
                            // header's minimum width small enough for narrow
                            // windows while the current mode stays named.
                            el.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(2.0))
                                    .p(px(2.0))
                                    .rounded(px(6.0))
                                    .bg(self.theme.bg)
                                    .children(
                                        [
                                            (
                                                EditorMode::Source,
                                                "hdr-source",
                                                "code",
                                                "Source",
                                                "Ctrl/Cmd+E",
                                            ),
                                            (
                                                EditorMode::LivePreview,
                                                "hdr-live-preview",
                                                "edit",
                                                "Live preview",
                                                "Ctrl/Cmd+Shift+E",
                                            ),
                                            (
                                                EditorMode::Reading,
                                                "hdr-reading-toggle",
                                                "book-open",
                                                "Reading",
                                                "Ctrl/Cmd+E",
                                            ),
                                        ]
                                        .into_iter()
                                        .map(
                                            |(view, id, glyph, label, shortcut)| {
                                                let active = current_view == view;
                                                let seg_theme = self.theme;
                                                let tip = if active {
                                                    format!("{label} (current)")
                                                } else {
                                                    format!("Switch to {label} ({shortcut})")
                                                };
                                                div()
                                                    .id((id, pane_id))
                                                    .tab_index(0)
                                                    .key_context("NodusControl")
                                                    .border_1()
                                                    .border_color(theme::hsla(0., 0., 0., 0.))
                                                    .focus(|s| s.border_color(seg_theme.focus))
                                                    .h(px(28.0))
                                                    .px(px(6.0))
                                                    .rounded(px(4.0))
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .gap(px(5.0))
                                                    .cursor_pointer()
                                                    .bg(if active {
                                                        self.theme.surface_2
                                                    } else {
                                                        theme::hsla(0.0, 0.0, 0.0, 0.0)
                                                    })
                                                    .text_xs()
                                                    .font_weight(if active {
                                                        gpui::FontWeight::MEDIUM
                                                    } else {
                                                        gpui::FontWeight::NORMAL
                                                    })
                                                    .text_color(if active {
                                                        self.theme.fg
                                                    } else {
                                                        self.theme.muted
                                                    })
                                                    .hover(|s| {
                                                        s.bg(if active {
                                                            self.theme.surface_2
                                                        } else {
                                                            self.theme.surface_hover
                                                        })
                                                        .text_color(self.theme.fg)
                                                    })
                                                    .tooltip(move |_, cx| {
                                                        cx.new(|_| {
                                                            crate::app::components::LabelTooltip {
                                                                label: tip.clone(),
                                                                theme: seg_theme,
                                                            }
                                                        })
                                                        .into()
                                                    })
                                                    .child(icon(
                                                        glyph,
                                                        12.0,
                                                        if active {
                                                            self.theme.fg
                                                        } else {
                                                            self.theme.muted
                                                        },
                                                    ))
                                                    .when(!compact, |el| el.child(label))
                                                    .on_click(cx.listener(
                                                        move |this, _, window, cx| {
                                                            if let Some(pane) = pane {
                                                                this.pane_tabs.focus_pane(pane);
                                                            }
                                                            this.select_document_view(
                                                                view, window, cx,
                                                            )
                                                        },
                                                    ))
                                            },
                                        ),
                                    ),
                            )
                        },
                    )
                    .when(
                        !self.graph_open && !self.plugins.market && active_note_open,
                        |el| {
                            el.child(
                                icon_button_with_tooltip(
                                    ("hdr-backlinks", pane_id),
                                    "link",
                                    "Toggle backlinks",
                                    self.backlinks_open,
                                    self.theme,
                                )
                                .on_click(cx.listener(
                                    |this, _, window, cx| {
                                        this.toggle_backlinks(&ToggleBacklinks, window, cx)
                                    },
                                )),
                            )
                        },
                    )
                    .when(update_active, |el| {
                        el.child(
                            icon_button_with_tooltip(
                                ("hdr-update", pane_id),
                                "update",
                                self.update_label(),
                                true,
                                self.theme,
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.open_update(cx))),
                        )
                    })
                    .child(
                        icon_button_with_tooltip(
                            ("hdr-commands", pane_id),
                            "terminal",
                            "Command palette (Ctrl/Cmd+Shift+P)",
                            false,
                            self.theme,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.show_command_palette(&CommandPalette, window, cx);
                        })),
                    )
                    .child(
                        icon_button_with_optional_tooltip(
                            ("hdr-more", pane_id),
                            "more",
                            "More actions",
                            self.popup_menu.is_none(),
                            self.popup_menu.is_some(),
                            self.theme,
                        )
                        .on_click(cx.listener(
                            |this, event: &gpui::ClickEvent, window, cx| {
                                this.open_popup_menu(MenuTarget::App, event.position(), window, cx)
                            },
                        )),
                    ),
            )
    }

    fn document_panel(&self, content_width: gpui::Pixels) -> gpui::Div {
        div()
            .flex_1()
            // A definite width keeps GPUI from measuring the header and status
            // labels at zero width in stacked panes. The panel is borderless
            // and flush with the shell in every mode; separation comes from
            // the surface tones.
            .w(content_width)
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .bg(self.theme.bg)
            .overflow_hidden()
            .relative()
    }

    fn split_side_by_side(&self, area_width: f32) -> bool {
        self.split_vertical && area_width - theme::PANEL_GAP >= theme::SPLIT_MIN_PANE_WIDTH * 2.0
    }

    fn render_main_area(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let width = self.plugin_area_width(window);
        self.sync_plugins(cx);
        if !self.graph_open && !self.plugins.market && self.pane_tabs.is_split() {
            return self.render_split_area(width, window, cx);
        }
        self.render_active_panel(width, window, cx)
    }

    fn render_split_area(
        &mut self,
        width: gpui::Pixels,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let area_width = f32::from(width);
        let viewport_height = f32::from(window.viewport_size().height);
        let available_height = (viewport_height
            - if self.focus_mode {
                0.0
            } else {
                theme::HEADER_HEIGHT
            })
        .max(1.0);
        let gap = theme::PANEL_GAP;
        let side_by_side = self.split_side_by_side(area_width);
        let (total, min_pane) = if side_by_side {
            (area_width, theme::SPLIT_MIN_PANE_WIDTH)
        } else {
            (available_height, theme::SPLIT_MIN_PANE_HEIGHT)
        };
        let ratio = clamp_split_ratio(self.split_ratio, total, gap, min_pane);
        let usable = (total - gap).max(0.0);
        let primary_size = usable * ratio;
        let secondary_size = (usable - primary_size).max(0.0);
        let primary_width = px(if side_by_side {
            primary_size
        } else {
            area_width
        });
        let secondary_width = px(if side_by_side {
            secondary_size
        } else {
            area_width
        });

        let bounds_slot = self.split_bounds.clone();
        let measure = canvas(
            move |frame, _, _| {
                bounds_slot.set(frame);
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0();

        let primary = self.render_pane(SplitPane::Primary, primary_width, window, cx);
        let secondary = self.render_pane(SplitPane::Secondary, secondary_width, window, cx);

        let mut primary_wrapper = div()
            .id("split-primary-pane")
            .flex_none()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .overflow_hidden();
        let mut secondary_wrapper = div()
            .id("split-secondary-pane")
            .flex_none()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .overflow_hidden();
        if side_by_side {
            primary_wrapper = primary_wrapper.w(px(primary_size)).h_full();
            secondary_wrapper = secondary_wrapper.w(px(secondary_size)).h_full();
        } else {
            primary_wrapper = primary_wrapper.h(px(primary_size)).w_full();
            secondary_wrapper = secondary_wrapper.h(px(secondary_size)).w_full();
        }
        let primary_wrapper = primary_wrapper.child(primary).on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, window, cx| {
                if this.pane_tabs.focused() != SplitPane::Primary
                    && this.pane_tabs.focus_pane(SplitPane::Primary)
                {
                    this.focus_active_editor(window, cx);
                    this.save_session_state(cx);
                    cx.notify();
                }
            }),
        );
        let secondary_wrapper = secondary_wrapper.child(secondary).on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, window, cx| {
                if this.pane_tabs.focused() != SplitPane::Secondary
                    && this.pane_tabs.focus_pane(SplitPane::Secondary)
                {
                    this.focus_active_editor(window, cx);
                    this.save_session_state(cx);
                    cx.notify();
                }
            }),
        );
        let divider = self.render_split_divider(side_by_side, cx);

        div()
            .relative()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .when(!side_by_side, |el| el.flex_col())
            .child(measure)
            .child(primary_wrapper)
            .child(divider)
            .child(secondary_wrapper)
            .into_any_element()
    }

    fn render_split_divider(&self, side_by_side: bool, cx: &mut Context<Self>) -> AnyElement {
        let palette = self.theme;
        let tip_theme = self.theme;
        let drag_bg = if self.resizing_split {
            palette.accent_dim
        } else {
            theme::hsla(0.0, 0.0, 0.0, 0.0)
        };
        div()
            .id("split-divider")
            .track_focus(&self.split_focus)
            .tab_index(0)
            .key_context("NodusControl")
            .flex_none()
            .when(side_by_side, |el| {
                el.w(px(theme::PANEL_GAP)).h_full().cursor_col_resize()
            })
            .when(!side_by_side, |el| {
                el.h(px(theme::PANEL_GAP)).w_full().cursor_row_resize()
            })
            .bg(drag_bg)
            .hover(|s| s.bg(palette.accent_dim))
            .focus(|s| s.bg(palette.accent_dim))
            .tooltip(move |_, cx| {
                cx.new(|_| crate::app::components::LabelTooltip {
                    label: "Drag or use arrow keys to resize · Home or double-click resets"
                        .to_owned(),
                    theme: tip_theme,
                })
                .into()
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.resizing_split = true;
                    window.focus(&this.split_focus);
                    cx.notify();
                }),
            )
            .on_click(cx.listener(|this, event: &gpui::ClickEvent, _, cx| {
                if event.click_count() >= 2 {
                    this.split_ratio = 0.5;
                    this.resizing_split = false;
                    cx.notify();
                }
            }))
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                if this.handle_split_key(&event.keystroke.key, window, cx) {
                    window.prevent_default();
                    cx.stop_propagation();
                }
            }))
            .into_any_element()
    }

    fn handle_split_key(
        &mut self,
        key: &str,
        window: &gpui::Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.pane_tabs.is_split() {
            return false;
        }
        let bounds = self.split_bounds.get();
        let bounds_width = f32::from(bounds.size.width);
        let bounds_height = f32::from(bounds.size.height);
        let area_width = if bounds_width > 1.0 {
            bounds_width
        } else {
            f32::from(self.plugin_area_width(window))
        };
        let side_by_side = self.split_side_by_side(area_width);
        let (total, min_pane) = if side_by_side {
            (area_width, theme::SPLIT_MIN_PANE_WIDTH)
        } else {
            let height = if bounds_height > 1.0 {
                bounds_height
            } else {
                (f32::from(window.viewport_size().height)
                    - if self.focus_mode {
                        0.0
                    } else {
                        theme::HEADER_HEIGHT
                    })
                .max(1.0)
            };
            (height, theme::SPLIT_MIN_PANE_HEIGHT)
        };
        let usable = (total - theme::PANEL_GAP).max(1.0);
        let step = (40.0 / usable).clamp(0.01, 0.1);
        let current = clamp_split_ratio(self.split_ratio, total, theme::PANEL_GAP, min_pane);
        let next = match key {
            "left" if side_by_side => current - step,
            "right" if side_by_side => current + step,
            "up" if !side_by_side => current - step,
            "down" if !side_by_side => current + step,
            "home" => 0.5,
            _ => return false,
        };
        let next = clamp_split_ratio(next, total, theme::PANEL_GAP, min_pane);
        if (next - self.split_ratio).abs() > f32::EPSILON {
            self.split_ratio = next;
            cx.notify();
        }
        true
    }

    fn drag_split(&mut self, position: gpui::Point<gpui::Pixels>, cx: &mut Context<Self>) {
        if !self.pane_tabs.is_split() {
            self.resizing_split = false;
            return;
        }
        let bounds = self.split_bounds.get();
        let bounds_width = f32::from(bounds.size.width);
        let bounds_height = f32::from(bounds.size.height);
        let side_by_side = self.split_side_by_side(bounds_width.max(1.0));
        let (origin, coordinate, total, min_pane) = if side_by_side {
            (
                f32::from(bounds.origin.x),
                f32::from(position.x),
                bounds_width,
                theme::SPLIT_MIN_PANE_WIDTH,
            )
        } else {
            (
                f32::from(bounds.origin.y),
                f32::from(position.y),
                bounds_height,
                theme::SPLIT_MIN_PANE_HEIGHT,
            )
        };
        if total <= 1.0 {
            return;
        }
        self.split_ratio =
            split_ratio_for_pointer(coordinate, origin, total, theme::PANEL_GAP, min_pane);
        cx.notify();
    }

    fn render_pane(
        &mut self,
        pane: SplitPane,
        width: gpui::Pixels,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let focused = self.pane_tabs.focused() == pane;
        let key = self.pane_tabs.active(pane).cloned();
        let tab_strip = if self.focus_mode {
            None
        } else {
            Some(self.render_pane_tab_strip(pane, cx))
        };
        let header =
            if self.focus_mode || (key.is_none() && !self.graph_open && !self.plugins.market) {
                None
            } else {
                Some(
                    self.render_note_header(Some(pane), width, cx)
                        .into_any_element(),
                )
            };
        let plugin_tools = if focused && !self.focus_mode && !self.plugins.market {
            self.render_plugin_tools(cx)
        } else {
            None
        };
        let body = if focused {
            self.render_content_with_panel(width, window, cx)
        } else {
            self.render_pane_content(key.as_ref(), pane_index(pane), width, cx)
        };
        let status = if self.focus_mode {
            None
        } else {
            let tab = self
                .pane_tabs
                .active(pane)
                .and_then(|key| self.tab_item_by_key(key));
            Some(self.render_status_bar(tab, cx).into_any_element())
        };
        let path_overlay = if focused
            && !self.focus_mode
            && self.path_focus.is_focused(window)
            && !self.graph_open
            && !self.plugins.market
        {
            let tab = self
                .pane_tabs
                .active(pane)
                .and_then(|key| self.tab_item_by_key(key));
            Some(self.tab_document_path(tab))
        } else {
            None
        };

        let mut panel = self.document_panel(width);
        if let Some(strip) = tab_strip {
            panel = panel.child(strip);
        }
        if let Some(header) = header {
            panel = panel.child(header);
        }
        if let Some(tools) = plugin_tools {
            panel = panel.child(tools);
        }
        panel = panel.child(body);
        if let Some(status) = status {
            panel = panel.child(status);
        }
        if let Some(path) = path_overlay {
            panel = panel.child(
                div()
                    .absolute()
                    .top(px(theme::TAB_BAR_HEIGHT + theme::HEADER_HEIGHT - 4.0))
                    .left(px(78.0))
                    .max_w((width - px(96.0)).max(px(1.0)))
                    .px(px(9.0))
                    .py(px(5.0))
                    .rounded(px(theme::CONTROL_RADIUS))
                    .bg(self.theme.overlay)
                    .border_1()
                    .border_color(self.theme.border_strong)
                    .shadow_lg()
                    .text_sm()
                    .child(path),
            );
        }
        panel.into_any_element()
    }

    fn render_active_panel(
        &mut self,
        width: gpui::Pixels,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let body = if self.plugins.market {
            self.render_market(width, cx).into_any_element()
        } else {
            self.render_content_with_panel(width, window, cx)
        };
        let plugin_tools = (!self.focus_mode && !self.plugins.market)
            .then(|| self.render_plugin_tools(cx))
            .flatten();
        let mut panel = self.document_panel(width);
        if !self.focus_mode {
            if self.active_tab_item().is_some() || self.graph_open || self.plugins.market {
                panel = panel.child(self.render_note_header(None, width, cx));
            }
            if let Some(tools) = plugin_tools {
                panel = panel.child(tools);
            }
        }
        panel
            .child(body)
            .when(!self.focus_mode, |el| {
                el.child(self.render_status_bar(self.active_tab_item(), cx))
            })
            .when(
                !self.focus_mode
                    && self.path_focus.is_focused(window)
                    && !self.graph_open
                    && !self.plugins.market,
                |el| {
                    el.child(
                        div()
                            .absolute()
                            .top(px(theme::HEADER_HEIGHT - 4.0))
                            .left(px(78.0))
                            .max_w((width - px(96.0)).max(px(1.0)))
                            .px(px(9.0))
                            .py(px(5.0))
                            .rounded(px(theme::CONTROL_RADIUS))
                            .bg(self.theme.overlay)
                            .border_1()
                            .border_color(self.theme.border_strong)
                            .shadow_lg()
                            .text_sm()
                            .child(self.active_document_path()),
                    )
                },
            )
            .into_any_element()
    }

    fn render_tab_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let active_key = self.pane_tabs.active(SplitPane::Primary).cloned();
        let keys: Vec<TabKey> = self.pane_tabs.tabs(SplitPane::Primary).to_vec();
        let mut items = Vec::new();
        for (idx, key) in keys.iter().enumerate() {
            let Some(tab) = self.tab_item_by_key(key) else {
                continue;
            };
            let is_active =
                !self.graph_open && !self.plugins.market && active_key.as_ref() == Some(key);
            items.push(self.render_tab_chip(SplitPane::Primary, idx, key, tab, is_active, cx));
        }
        div()
            .id("note-tabs")
            .h(px(theme::TAB_BAR_HEIGHT))
            .min_w_0()
            .flex()
            .gap(px(4.0))
            .items_center()
            .overflow_x_scroll()
            .when(self.graph_open, |bar| {
                bar.child(
                    div()
                        .h(px(theme::ROW_HEIGHT))
                        .flex_shrink_0()
                        .rounded(px(theme::CONTROL_RADIUS))
                        .px(px(8.0))
                        .bg(self.theme.surface_2)
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(icon("network", 14.0, self.theme.accent))
                        .child(
                            div()
                                .text_sm()
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .child("Graph"),
                        )
                        .child(
                            icon_button_with_tooltip(
                                "graph-tab-close",
                                "x",
                                "Close graph (Ctrl/Cmd+W)",
                                false,
                                self.theme,
                            )
                            .size(px(24.0))
                            .on_click(cx.listener(
                                |this, _, window, cx| this.toggle_graph(&ToggleGraph, window, cx),
                            )),
                        ),
                )
            })
            .children(items)
    }

    fn render_pane_tab_strip(&self, pane: SplitPane, cx: &mut Context<Self>) -> AnyElement {
        let pane_id = pane_index(pane);
        let active_key = self.pane_tabs.active(pane).cloned();
        let keys: Vec<TabKey> = self.pane_tabs.tabs(pane).to_vec();
        let mut items = Vec::new();
        for (idx, key) in keys.iter().enumerate() {
            let Some(tab) = self.tab_item_by_key(key) else {
                continue;
            };
            let is_active = active_key.as_ref() == Some(key);
            items.push(self.render_tab_chip(pane, idx, key, tab, is_active, cx));
        }
        div()
            .id(("pane-tab-strip", pane_id))
            .h(px(theme::TAB_BAR_HEIGHT))
            .flex_shrink_0()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(4.0))
            .px(px(6.0))
            .bg(self.theme.bg)
            .border_b_1()
            .border_color(self.theme.border)
            .child(
                div()
                    .id(("pane-tab-scroll", pane_id))
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .overflow_x_scroll()
                    .children(items),
            )
            .when(self.pane_tabs.is_split(), |el| {
                let move_icon = match pane {
                    SplitPane::Primary => "arrow-right",
                    SplitPane::Secondary => "arrow-left",
                };
                el.child(
                    icon_button_with_tooltip(
                        ("pane-move-tab", pane_id),
                        move_icon,
                        "Move tab to other pane",
                        false,
                        self.theme,
                    )
                    .size(px(24.0))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if this.pane_tabs.move_active_from(pane).is_some() {
                            this.focus_active_editor(window, cx);
                            this.save_session_state(cx);
                            cx.notify();
                        }
                    })),
                )
            })
            .when(pane == SplitPane::Secondary, |el| {
                el.child(
                    icon_button_with_tooltip(
                        ("pane-close-split", pane_id),
                        "x",
                        "Close split",
                        false,
                        self.theme,
                    )
                    .size(px(24.0))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.unsplit_action(&Unsplit, window, cx);
                    })),
                )
            })
            .into_any_element()
    }

    fn render_tab_chip(
        &self,
        pane: SplitPane,
        idx: usize,
        key: &TabKey,
        tab: &TabItem,
        is_active: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let is_dirty = tab.is_dirty(cx);
        let title: SharedString = tab.title().into();
        let close_key = key.clone();
        let select_key = key.clone();
        let middle_close_key = key.clone();
        let unique = if pane == SplitPane::Secondary {
            1000 + idx
        } else {
            idx
        };
        let group: SharedString = format!("note-tab-{unique}").into();
        let full_path: SharedString = match key {
            TabKey::Note(note) => note.as_path().to_string_lossy().into_owned().into(),
            TabKey::Image(path) => path.display().to_string().into(),
        };
        let tab_theme = theme::active();
        div()
            .id(("tab-item", unique))
            .tab_index(0)
            .key_context("NodusControl")
            .focus(|style| style.border_color(self.theme.focus))
            .group(group.clone())
            .tooltip(move |_, cx| {
                cx.new(|_| crate::app::components::LabelTooltip {
                    label: full_path.to_string(),
                    theme: tab_theme,
                })
                .into()
            })
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.close_tab_in_pane(pane, &middle_close_key, window, cx);
                }),
            )
            .h(px(theme::ROW_HEIGHT))
            .flex_shrink_0()
            .max_w(px(240.0))
            .pl(px(10.0))
            .pr(px(4.0))
            .rounded(px(theme::CONTROL_RADIUS))
            .border_1()
            .border_color(theme::hsla(0., 0., 0., 0.))
            .bg(if is_active {
                tab_theme.surface_2
            } else {
                tab_theme.shell
            })
            .flex()
            .items_center()
            .gap(px(6.0))
            .cursor_pointer()
            .hover(|s| {
                if is_active {
                    s
                } else {
                    s.bg(theme::active().surface_2)
                }
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                this.graph_open = false;
                this.plugins.leave_market();
                this.hide_sidebar_overlay();
                this.note_open_request = this.note_open_request.wrapping_add(1);
                this.pane_tabs.select_in_pane(pane, &select_key);
                if let Some(note) = select_key.note() {
                    this.selected_entry = Some(note.as_path().to_path_buf());
                    crate::navigation::switcher::remember_recent(
                        &mut this.recent_notes,
                        note.clone(),
                    );
                    this.history.visit(note.clone());
                }
                this.focus_active_editor(window, cx);
                this.save_session_state(cx);
                cx.notify();
            }))
            .child(icon(
                if key.note().is_some() {
                    "file-text"
                } else {
                    "image"
                },
                14.0,
                if is_active {
                    tab_theme.fg
                } else {
                    tab_theme.dim
                },
            ))
            .child(
                div()
                    .min_w_0()
                    .line_clamp(1)
                    .text_ellipsis()
                    .text_sm()
                    .font_weight(if is_active {
                        gpui::FontWeight::MEDIUM
                    } else {
                        gpui::FontWeight::NORMAL
                    })
                    .text_color(if is_active {
                        theme::active().fg
                    } else {
                        theme::active().muted
                    })
                    .child(title),
            )
            .child(
                // Fixed 24px trailing slot: the dirty dot yields to
                // the close button on hover (active tabs always
                // show close), so titles never shift.
                div()
                    .relative()
                    .size(px(24.0))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(is_dirty && !is_active, |el| {
                        el.child(
                            div()
                                .w(px(6.0))
                                .h(px(6.0))
                                .rounded(px(3.0))
                                .bg(theme::active().accent)
                                .group_hover(group.clone(), |s| s.opacity(0.0)),
                        )
                    })
                    .child(
                        div()
                            .id(("tab-close", unique))
                            .tab_index(0)
                            .key_context("NodusControl")
                            .focus(|style| style.bg(self.theme.surface_hover).opacity(1.0))
                            .absolute()
                            .inset_0()
                            .rounded(px(3.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .opacity(if is_active { 1.0 } else { 0.0 })
                            .group_hover(group.clone(), |s| s.opacity(1.0))
                            .hover(|s| s.bg(theme::active().surface_hover))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.close_tab_in_pane(pane, &close_key, window, cx);
                            }))
                            .child(icon("x", 11.0, theme::active().dim)),
                    ),
            )
            .into_any_element()
    }

    fn render_pane_content(
        &self,
        key: Option<&TabKey>,
        instance: usize,
        width: gpui::Pixels,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match key.and_then(|key| self.tab_item_by_key(key)) {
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
                        .text_color(theme::active().muted)
                        .child(image_tab.name.clone()),
                )
                .child(
                    img(image_tab.absolute.clone())
                        .max_w_full()
                        .max_h(px(620.0))
                        .rounded(px(6.0)),
                )
                .into_any_element(),
            Some(TabItem::Note(note_tab)) => div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .child(self.render_document(note_tab, width, instance, cx))
                .into_any_element(),
            None => div().into_any_element(),
        }
    }

    fn render_active_content(
        &mut self,
        width: gpui::Pixels,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.runtime.is_none() {
            return self.render_welcome_screen(cx).into_any_element();
        }
        if self.graph_open {
            return self.render_graph_view(window, cx).into_any_element();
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
                        .text_color(theme::active().muted)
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
                let instance = if self.pane_tabs.is_split()
                    && self.pane_tabs.focused() == SplitPane::Secondary
                {
                    1
                } else {
                    0
                };
                let content = self.render_document(note_tab, width, instance, cx);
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
                let show_backlinks = self.backlinks_open
                    && !self.focus_mode
                    && !(note_tab.reading && width >= px(theme::CONTEXT_MIN_WIDTH));
                let discovery_note = note_tab.note.clone();
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(content)
                    .when(show_backlinks, |el| {
                        // Slim bottom strip instead of a full button row:
                        // the count is information, the discovery panel is
                        // one click anywhere on the strip.
                        el.child(
                            div()
                                .id("open-link-discovery")
                                .h(px(32.0))
                                .px(px(12.0))
                                .flex_shrink_0()
                                .border_t_1()
                                .border_color(self.theme.border)
                                .bg(self.theme.bg)
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(12.0))
                                .cursor_pointer()
                                .hover(|s| s.bg(self.theme.surface_hover))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.show_link_discovery(discovery_note.clone(), window, cx)
                                }))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(6.0))
                                        .text_sm()
                                        .text_color(self.theme.muted)
                                        .child(icon("link", 13.0, self.theme.muted))
                                        .child(format!(
                                            "{} backlink{}",
                                            backlinks.len(),
                                            if backlinks.len() == 1 { "" } else { "s" }
                                        )),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(4.0))
                                        .text_sm()
                                        .text_color(self.theme.accent)
                                        .child("Discover mentions")
                                        .child(icon("arrow-right", 12.0, self.theme.accent)),
                                ),
                        )
                    })
                    .into_any_element()
            }
            None => self.render_empty_workspace(cx),
        }
    }

    fn note_reading_document(
        &self,
        note_tab: &NoteTab,
        cx: &gpui::App,
    ) -> std::rc::Rc<crate::markdown::reading::ReadingDocument> {
        let Some(editor) = note_tab.editor.as_ref() else {
            return std::rc::Rc::new(crate::markdown::reading::ReadingDocument {
                blocks: Vec::new(),
                source_offsets: Vec::new(),
                truncated: false,
                next_line: 0,
            });
        };
        editor.read(cx).reading_document()
    }

    /// Append the next bounded source chunk to a note's reading document.
    pub(super) fn load_more_reading(&mut self, note: NoteId, cx: &mut Context<Self>) {
        let Some(tab) = self.open_tabs.iter_mut().find_map(|item| match item {
            TabItem::Note(tab) if tab.note == note => Some(tab),
            _ => None,
        }) else {
            return;
        };
        let Some(editor) = tab.editor.clone() else {
            return;
        };
        editor.read(cx).load_more_reading();
        cx.notify();
    }

    fn render_document(
        &self,
        note_tab: &NoteTab,
        width: gpui::Pixels,
        instance: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(editor) = note_tab.editor.as_ref() else {
            return div().into_any_element();
        };
        if note_tab.reading {
            let document = self.note_reading_document(note_tab, cx);
            let revision = editor.read(cx).revision();
            let find_open = matches!(self.modal, Some(ModalKind::FindReplace { .. }))
                && self.active_tab_key() == Some(&TabKey::Note(note_tab.note.clone()));
            let (find_matches, active_match) = if find_open {
                let query = self
                    .find_field
                    .read(cx)
                    .text()
                    .trim_end_matches(['\r', '\n'])
                    .to_string();
                let matches = editor.read(cx).reading_matches(&query);
                let active = self
                    .reading_find_active
                    .filter(|index| *index < matches.len());
                (matches, active)
            } else {
                (std::rc::Rc::new(Vec::new()), None)
            };
            let (root, index) = {
                let runtime = self.runtime.as_ref().unwrap();
                (
                    runtime.workspace.root().to_path_buf(),
                    runtime.index.clone(),
                )
            };
            let show_context =
                self.backlinks_open && !self.focus_mode && width >= px(theme::CONTEXT_MIN_WIDTH);
            let document_width = if show_context {
                width - px(theme::INSPECTOR_WIDTH)
            } else {
                width
            };
            let content = reading::render(
                reading::ReadingView {
                    note: &note_tab.note,
                    document: document.clone(),
                    index,
                    root: &root,
                    theme: self.theme,
                    revision,
                    scroll: &note_tab.reading_scroll,
                    callouts: &self.reading_callouts,
                    font_size: self.preferences.font_size,
                    line_height: self.preferences.line_height,
                    max_width: self.preferences.editor_width,
                    pane_width: document_width,
                    instance,
                    find_matches: find_matches.clone(),
                    active_match,
                },
                cx,
            );
            div()
                .flex()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .child(content)
                .when(show_context, |el| {
                    el.child(self.render_note_context(note_tab, cx))
                })
                .into_any_element()
        } else {
            editor.clone().into_any_element()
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
                    .w(px(440.0))
                    .p(px(20.0))
                    .rounded(px(theme::MODAL_RADIUS))
                    .bg(theme::active().surface)
                    .border_1()
                    .border_color(theme::active().border)
                    .shadow_lg()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(
                        div()
                            .text_lg()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme::active().fg)
                            .child(title),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(theme::active().muted)
                            .child(detail),
                    );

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
                            primary_button("setup-confirm-create", "Create workspace", self.theme)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.confirm_setup(window, cx);
                                }))
                        }
                        Some(WorkspaceIntent::Open) => {
                            primary_button("setup-confirm-open", "Open workspace", self.theme)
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
                        primary_button("welcome-open", "Open workspace", self.theme)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.prompt_open_workspace(window, cx);
                            }))
                            .into_any_element(),
                        secondary_button("welcome-create", "Create workspace", self.theme)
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
                        .w(px(440.0))
                        .p(px(12.0))
                        .rounded(px(8.0))
                        .bg(theme::active().surface)
                        .border_1()
                        .border_color(theme::active().border)
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme::active().muted)
                                .child("Recent workspaces"),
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
                                .hover(|s| s.bg(theme::active().surface_hover))
                                .on_click(cx.listener(move |this, _, _window, cx| {
                                    this.begin_setup_scan(path.clone(), WorkspaceIntent::Open, cx);
                                }))
                                .child(
                                    div()
                                        .min_w_0()
                                        .flex()
                                        .flex_col()
                                        .gap(px(3.0))
                                        .child(
                                            div().text_sm().text_color(self.theme.fg).child(label),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(self.theme.muted)
                                                .overflow_hidden()
                                                .whitespace_nowrap()
                                                .child(full),
                                        ),
                                )
                        })),
                )
            })
    }

    fn render_status_bar(&self, tab: Option<&TabItem>, cx: &mut Context<Self>) -> impl IntoElement {
        let left_text: SharedString =
            if tab.is_some_and(|t| Some(&t.key()) != self.active_tab_key()) {
                "".into()
            } else if let Some(rt) = &self.runtime {
                let notes = rt.index.note_count();
                let links = rt.index.link_count();
                format!(
                    "{notes} note{} · {links} link{}",
                    if notes == 1 { "" } else { "s" },
                    if links == 1 { "" } else { "s" }
                )
                .into()
            } else {
                "No workspace".into()
            };

        let right_text: SharedString = match tab {
            Some(TabItem::Note(nt)) if nt.disk_missing => {
                "Missing on disk - text retained in Recovery and Trash".into()
            }
            Some(TabItem::Note(nt)) if nt.reading => {
                "Reading mode · Esc or Ctrl/Cmd+E to edit text".into()
            }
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
                let status = if nt.disk_missing {
                    "Missing on disk — copy retained in Recovery and Trash"
                } else if nt.conflict.is_some() {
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
            _ => "Ctrl/Cmd+Shift+P commands · F1 shortcuts".into(),
        };

        // Save-state dot mirrors the status word (Conflict / Unsaved /
        // Saved) so the state reads at a glance without parsing text.
        let save_dot = match tab {
            Some(TabItem::Note(nt)) if !nt.reading => {
                let dirty = nt
                    .editor
                    .as_ref()
                    .is_some_and(|editor| editor.read(cx).is_dirty());
                Some(if nt.disk_missing || nt.conflict.is_some() {
                    theme::active().danger
                } else if dirty {
                    theme::active().accent
                } else {
                    theme::active().success
                })
            }
            _ => None,
        };

        let quiet = self
            .status_quiet_until
            .is_some_and(|until| until > Instant::now());
        div()
            .h(px(theme::STATUS_BAR_HEIGHT))
            .flex_shrink_0()
            .px(px(12.0))
            .opacity(if quiet { 0.35 } else { 1.0 })
            .flex()
            .items_center()
            .justify_between()
            .text_xs()
            .text_color(theme::active().muted)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .line_clamp(1)
                    .text_ellipsis()
                    .child(left_text),
            )
            .child(
                div()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .when_some(save_dot, |el, color| {
                        el.child(
                            div()
                                .w(px(6.0))
                                .h(px(6.0))
                                .rounded(px(3.0))
                                .bg(color)
                                .flex_shrink_0(),
                        )
                    })
                    .child(
                        div()
                            .min_w_0()
                            .line_clamp(1)
                            .text_ellipsis()
                            .child(right_text),
                    ),
            )
    }

    fn render_modal(
        &self,
        modal: ModalKind,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let content: AnyElement =
            match modal {
                ModalKind::Backups => self.render_backups(cx),
                ModalKind::BackupPreview { source, name, files, bytes, comparison } => self.render_backup_preview(source, name, files, bytes, comparison, cx),
                ModalKind::InsertLink { .. } => self.render_prompt_dialog(
                    "Insert link", "Link the selected text to a URL or local Markdown path.".into(), "Insert", cx),
                ModalKind::ExtractNote { .. } => self.render_prompt_dialog(
                    "Extract into note", "Create a note in the same folder and replace the selection with a WikiLink. Undo keeps the new note.".into(), "Extract", cx),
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
                ModalKind::RenameEntry { current_name, relative } => self.render_prompt_dialog(
                    "Rename",
                    if NoteId::parse(relative).is_some_and(|note| note.is_markdown()) {
                        format!("Renaming '{current_name}'. Continue to preview incoming WikiLink updates.")
                    } else {
                        format!("Renaming '{current_name}'. Folder and attachment links are not rewritten.")
                    },
                    "Rename",
                    cx,
                ),
                ModalKind::DeleteConfirm {
                    relative,
                    is_folder,
                } => div()
                    .w(px(400.0))
                    .p(px(theme::PANEL_PADDING))
                    .rounded(px(8.0))
                    .bg(theme::active().overlay)
                    .border_1()
                    .border_color(theme::active().border_strong)
                    .shadow_lg()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(icon("alert-triangle", 16.0, theme::active().danger))
                            .child(
                                div()
                                    .text_base()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme::active().fg)
                                    .child("Move to Recycle Bin?"),
                            ),
                    )
                    .child(div().text_sm().text_color(theme::active().muted).child(format!(
                        "{} '{}' will be kept in Nodus Recovery and Trash until explicitly removed.",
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
                                danger_button("modal-confirm-del", "Move to Trash", self.theme)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.confirm_delete_modal(window, cx);
                                    })),
                            ),
                    )
                    .into_any_element(),
                ModalKind::Recovery { drafts, trash } => self.render_recovery(drafts, trash, cx),
                ModalKind::RecoveryPreview { draft, local_text, disk_text, base_text } => self.render_recovery_preview(draft, local_text, disk_text, base_text, cx),
                ModalKind::DailyNotes => self.render_daily_notes(cx),
                ModalKind::LinkDiscovery { note } => self.render_link_discovery(&note, cx),
                ModalKind::MentionDestination { note, mention } => self.render_mention_destination(&note, &mention, cx),
                ModalKind::Settings => self.render_settings(window, cx),
                ModalKind::ThemePicker { results, selected, scroll } => self.render_theme_picker(&results, selected, scroll, cx),
                ModalKind::Bookmarks => self.render_bookmarks(cx),
                ModalKind::ResumeLoading { .. } => self.panel_shell("Resume my thinking", "Reading your working context…".into(), cx).child(div().text_sm().child("You can close this panel while your notes are being read.")).into_any_element(),
                ModalKind::ResumeChanged => self.panel_shell("Resume my thinking", "Your notes changed while reading context".into(), cx).child(secondary_button("resume-retry", "Refresh context", self.theme).on_click(cx.listener(|this, _, window, cx| this.open_resume(&OpenResume, window, cx)))).into_any_element(),
                ModalKind::Resume { brief } => self.render_resume(&brief, cx),
                ModalKind::Properties { note } => self.render_properties(&note, cx),
                ModalKind::RenamePreview { plan } => self.render_rename_preview(plan, cx),
                ModalKind::WorkspaceSwitcher => self.render_workspace_switcher(cx),
                ModalKind::QuickSwitcher => render_quick_switcher(self, cx),
                ModalKind::FindReplace { replace } => self.render_find_replace(replace, cx),
                ModalKind::SearchPanel => render_search_panel(self, cx),
                ModalKind::Outline { .. } => self.render_outline(cx),
                ModalKind::WikiLinkPicker {
                    target,
                    candidates,
                    heading,
                } => self.render_wiki_link_picker(&target, &candidates, heading.as_deref(), cx),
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
                ModalKind::TemplatePicker | ModalKind::InsertTemplate { .. } => self.render_template_picker(cx),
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
                    .p(px(theme::PANEL_PADDING))
                    .rounded(px(8.0))
                    .bg(theme::active().overlay)
                    .border_1()
                    .border_color(theme::active().border_strong)
                    .shadow_lg()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(icon("clipboard-copy", 16.0, theme::active().accent))
                            .child(
                                div()
                                    .text_base()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme::active().fg)
                                    .child("Import dropped notes?"),
                            ),
                    )
                    .child(div().text_sm().text_color(theme::active().muted).child(format!(
                        "Import {to_import} note{}. {} already present or duplicated, {} skipped.",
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
                                primary_button("modal-confirm-drop", "Import", self.theme)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.confirm_drop_import(window, cx);
                                    })),
                            ),
                    )
                    .into_any_element(),

                ModalKind::ConfirmDragMove => div()
                    .w(px(400.0))
                    .p(px(theme::PANEL_PADDING))
                    .rounded(px(8.0))
                    .bg(theme::active().overlay)
                    .border_1()
                    .border_color(theme::active().border_strong)
                    .shadow_lg()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(icon("git-branch", 16.0, theme::active().accent))
                            .child(
                                div()
                                    .text_base()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme::active().fg)
                                    .child("Move item?"),
                            ),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(theme::active().muted)
                            .child(if self.pending_drag_source.as_ref().and_then(NoteId::parse).is_some_and(|note| note.is_markdown()) {
                                "Continue to preview WikiLink updates. Relative Markdown and image paths are not rewritten."
                            } else {
                                "Links to this item and relative Markdown or image links are not rewritten. Review them after moving. Save open notes before continuing."
                            }),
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
                                primary_button("modal-confirm-drag-move", "Move", self.theme)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.confirm_drag_move(window, cx);
                                    })),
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
            .p(px(theme::PANEL_PADDING))
            .absolute()
            .inset_0()
            .bg(theme::active().backdrop)
            .flex()
            .items_center()
            .justify_center()
            .on_click(cx.listener(|this, _, window, cx| {
                if this.modal_is_dismissible() {
                    this.dismiss_modal(window, cx);
                }
            }))
            .child(
                div()
                    .id("modal-card-wrapper")
                    .track_focus(&self.modal_focus)
                    .tab_group()
                    .tab_stop(false)
                    .max_w_full()
                    .max_h_full()
                    .overflow_x_scroll()
                    .overflow_y_scroll()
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
            .p(px(theme::PANEL_PADDING))
            .rounded(px(8.0))
            .bg(theme::active().overlay)
            .border_1()
            .border_color(theme::active().border_strong)
            .shadow_lg()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                div()
                    .text_base()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(theme::active().fg)
                    .child(title),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(theme::active().muted)
                    .child(subtitle),
            )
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
                    if let Some(ModalKind::InsertTemplate { selection }) = this.modal.clone() {
                        this.insert_selected_template(selection, &template, window, cx);
                    } else {
                        this.create_from_template(template.clone(), window, cx);
                    }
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
                RepositoryState::Pending => "Checking the Git repository...",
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
            .p(px(theme::PANEL_PADDING))
            .rounded(px(theme::PANEL_RADIUS))
            .bg(self.theme.overlay)
            .border_1()
            .border_color(self.theme.border_strong)
            .shadow_lg()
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
                    .when(self.modal_is_dismissible(), |el| {
                        el.child(icon_button("panel-close", "x", false, self.theme).on_click(
                            cx.listener(|this, _, window, cx| this.dismiss_modal(window, cx)),
                        ))
                    }),
            )
    }

    fn render_command_palette(&self, cx: &mut Context<Self>) -> AnyElement {
        command_palette::render(self, cx)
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
            .bg(theme::active().overlay)
            .border_1()
            .border_color(theme::active().border_strong)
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
                            theme::active().accent_soft
                        } else {
                            theme::active().surface_2
                        })
                        .flex()
                        .items_center()
                        .justify_between()
                        .cursor_pointer()
                        .hover(|s| s.bg(theme::active().surface_hover))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.load_workspace_async(path.clone(), false, window, cx);
                        }))
                        .child(div().text_sm().text_color(theme::active().fg).child(name))
                        .child(div().text_xs().text_color(theme::active().dim).child(full))
                }),
            ))
            .into_any_element()
    }

    fn render_shortcuts_modal(&self, cx: &mut Context<Self>) -> AnyElement {
        // Mirrors bind_default_keys; keep the two in sync when adding a
        // binding. "Ctrl/Cmd" is the primary modifier on each platform.
        let history = if cfg!(target_os = "macos") {
            "Cmd + Option + ← / →"
        } else {
            "Alt + ← / →"
        };
        let replace = if cfg!(target_os = "macos") {
            "Cmd + Option + F"
        } else {
            "Ctrl/Cmd + H"
        };
        let graph = if cfg!(target_os = "macos") {
            "Cmd + Option + G"
        } else {
            "Ctrl/Cmd + G"
        };
        let theme = if cfg!(target_os = "macos") {
            "Cmd + Option + T"
        } else {
            "Ctrl/Cmd + T"
        };
        let sections: [(&str, &[(&str, &str)]); 4] = [
            (
                "Navigate & open",
                &[
                    ("Ctrl/Cmd + O", "Open workspace"),
                    ("Ctrl/Cmd + P", "Quick switcher (open or create a note)"),
                    ("Ctrl/Cmd + Shift + P", "Command palette"),
                    ("Ctrl/Cmd + Shift + F", "Search workspace"),
                    ("Ctrl/Cmd + D", "Today's daily note"),
                    ("Ctrl/Cmd + W", "Close tab (middle-click a tab too)"),
                    ("Ctrl + Tab / Ctrl + Shift + Tab", "Next / previous tab"),
                    (history, "Back / forward"),
                    ("Ctrl/Cmd + 1 / 2", "Focus primary / secondary pane"),
                ],
            ),
            (
                "Create & capture",
                &[
                    ("Ctrl/Cmd + N", "New note"),
                    ("Ctrl/Cmd + Shift + N", "New folder"),
                    ("Ctrl/Cmd + Shift + C", "Quick capture to Inbox"),
                    ("Ctrl/Cmd + S", "Save note"),
                    ("F2", "Rename selected entry"),
                ],
            ),
            (
                "Find & edit",
                &[
                    ("Ctrl/Cmd + F", "Find in note or Reading view"),
                    ("Ctrl/Cmd + K", "Insert a Markdown link"),
                    ("Shift + F10", "Open editor menu"),
                    ("Shift + arrows / Home / End", "Extend the selection"),
                    ("[[", "Complete a WikiLink or heading"),
                    (
                        "/ on an empty line",
                        "Insert a Markdown structure or template",
                    ),
                    ("Ctrl/Cmd + Shift + T", "Reopen a closed tab"),
                    (replace, "Find and replace in note (not Reading view)"),
                    ("Ctrl/Cmd + Z / Shift + Z", "Undo / redo"),
                    ("Ctrl/Cmd + Backspace", "Delete previous word"),
                    (
                        "Ctrl/Cmd + B / I / `",
                        "Bold / italic / inline code (in editor)",
                    ),
                    ("Ctrl/Cmd + [ / ]", "Outdent / indent (in editor)"),
                ],
            ),
            (
                "View & panes",
                &[
                    ("Ctrl/Cmd + E", "Reading / Source mode"),
                    ("Ctrl/Cmd + Shift + E", "Live preview"),
                    ("Ctrl/Cmd + Shift + D", "Focus mode"),
                    ("Ctrl/Cmd + Shift + B", "Toggle sidebar"),
                    ("Ctrl/Cmd + Shift + L", "Toggle backlinks strip"),
                    (graph, "Graph view"),
                    (theme, "Cycle color theme"),
                    ("Ctrl/Cmd + \\", "Split editor vertically"),
                    ("Ctrl/Cmd + -", "Split editor horizontally"),
                    ("Ctrl/Cmd + Shift + U", "Remove split"),
                    (
                        "Split divider",
                        "Drag or arrow keys to resize; Home/double-click resets",
                    ),
                    ("Ctrl/Cmd + ,", "Settings"),
                    ("Ctrl/Cmd + Shift + M", "Bookmarks"),
                    ("F1", "This shortcuts list"),
                    ("F6 / Shift+F6", "Next / previous control"),
                    ("Tab / Shift+Tab", "Move between controls"),
                    ("Esc", "Close dialog/menu · toggle Reading / writing"),
                ],
            ),
        ];
        div()
            .w(px(480.0))
            .max_h(px(560.0))
            .p(px(theme::PANEL_PADDING))
            .rounded(px(8.0))
            .bg(theme::active().overlay)
            .border_1()
            .border_color(theme::active().border_strong)
            .shadow_lg()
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
                    .id("shortcuts-body")
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .children(sections.into_iter().map(|(title, rows)| {
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme::active().muted)
                                    .child(title),
                            )
                            .children(rows.iter().map(|(keys, desc)| {
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(12.0))
                                    .text_sm()
                                    .child(
                                        div()
                                            .text_color(theme::active().muted)
                                            .child((*desc).to_string()),
                                    )
                                    .child(
                                        div()
                                            .px(px(6.0))
                                            .py(px(2.0))
                                            .rounded(px(4.0))
                                            .bg(theme::active().surface_2)
                                            .border_1()
                                            .border_color(theme::active().border)
                                            .text_xs()
                                            .text_color(theme::active().accent)
                                            .flex_shrink_0()
                                            .child((*keys).to_string()),
                                    )
                            }))
                    })),
            )
            .into_any_element()
    }

    /// Eases toast positions and opacity. Returns whether another frame is
    /// needed. Heights are measured from the last prepaint so the stack reflows
    /// exactly, without a layout jump when a toast leaves.
    fn advance_toasts(&mut self, dt: f32) -> bool {
        if self.toasts.is_empty() {
            return false;
        }
        let heights: Vec<f32> = self
            .toasts
            .iter()
            .map(|toast| {
                self.toast_heights
                    .borrow()
                    .get(&toast.id)
                    .copied()
                    .unwrap_or(toast.height)
                    .max(28.0)
            })
            .collect();
        for (toast, height) in self.toasts.iter_mut().zip(&heights) {
            toast.height = *height;
        }
        let targets = toast_offsets(&heights);
        let ease = 1.0 - (-18.0 * dt).exp();
        let mut animating = false;
        for (index, toast) in self.toasts.iter_mut().enumerate() {
            toast.offset += (targets[index] - toast.offset) * ease;
            if (targets[index] - toast.offset).abs() < 0.4 {
                toast.offset = targets[index];
            } else {
                animating = true;
            }
            // Leaving toasts fall while they fade; arriving ones rise.
            let lift = if toast.closing { -8.0 } else { 0.0 };
            toast.lift += (lift - toast.lift) * ease;
            if (lift - toast.lift).abs() < 0.2 {
                toast.lift = lift;
            } else {
                animating = true;
            }
            let opacity = if toast.closing { 0.0 } else { 1.0 };
            toast.opacity += (opacity - toast.opacity) * ease;
            if (opacity - toast.opacity).abs() < 0.02 {
                toast.opacity = opacity;
            } else {
                animating = true;
            }
            animating |= toast.closing;
        }
        self.toasts
            .retain(|toast| !(toast.closing && toast.opacity <= 0.02));
        let live: HashSet<u64> = self.toasts.iter().map(|toast| toast.id).collect();
        self.toast_heights
            .borrow_mut()
            .retain(|id, _| live.contains(id));
        animating
    }

    fn dismiss_toast(&mut self, id: u64, cx: &mut Context<Self>) {
        if let Some(toast) = self.toasts.iter_mut().find(|toast| toast.id == id) {
            toast.closing = true;
        }
        cx.notify();
    }

    fn render_toasts(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let toasts: Vec<AnyElement> = self
            .toasts
            .iter()
            .map(|toast| {
                // Body text stays in the foreground color for contrast;
                // the icon and border carry the severity.
                let (border, glyph, glyph_color) = match toast.kind {
                    ToastKind::Info => {
                        (theme::active().border_strong, "info", theme::active().muted)
                    }
                    ToastKind::Success => {
                        (theme::active().success, "check", theme::active().success)
                    }
                    ToastKind::Error => (
                        theme::active().danger,
                        "alert-triangle",
                        theme::active().danger,
                    ),
                };
                let heights = self.toast_heights.clone();
                let id = toast.id;
                div()
                    .absolute()
                    .right(px(0.0))
                    .bottom(px(toast.offset + toast.lift))
                    .opacity(toast.opacity)
                    .on_children_prepainted(move |bounds, _, _| {
                        if let Some(child) = bounds.first() {
                            heights
                                .borrow_mut()
                                .insert(id, f32::from(child.size.height));
                        }
                    })
                    .child(
                        div()
                            .max_w(px(360.0))
                            .px(px(12.0))
                            .py(px(8.0))
                            .rounded(px(6.0))
                            .bg(theme::active().overlay)
                            .border_1()
                            .border_color(border)
                            .shadow_lg()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .text_xs()
                            .text_color(theme::active().fg)
                            .cursor_pointer()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    this.dismiss_toast(id, cx);
                                    cx.stop_propagation();
                                }),
                            )
                            .child(icon(glyph, 14.0, glyph_color))
                            .child(toast.message.clone()),
                    )
                    .into_any_element()
            })
            .collect();
        div()
            .absolute()
            .right(px(16.0))
            .bottom(px(34.0))
            .w(px(0.0))
            .h(px(0.0))
            .children(toasts)
    }
}

/// Boot the application: load persisted state, register keybindings, and open the main window.
pub fn run() {
    let load_started = Instant::now();
    let persisted = PersistedState::load();
    crate::diagnostics::record_timing("state_load", load_started.elapsed(), None);

    run_with_state(persisted);
}

/// Launch with an explicit state file, for development with disposable workspaces.
pub fn run_with_state(persisted: PersistedState) {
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
        KeyBinding::new("secondary-,", OpenSettings, None),
        KeyBinding::new("secondary-shift-m", OpenBookmarks, None),
        KeyBinding::new("secondary-n", NewNote, None),
        KeyBinding::new("secondary-k", InsertLink, Some("NodusEditor")),
        KeyBinding::new("secondary-shift-t", ReopenClosedTab, None),
        KeyBinding::new("secondary-shift-n", NewFolder, None),
        KeyBinding::new("secondary-s", Save, None),
        KeyBinding::new("secondary-shift-c", QuickCapture, None),
        KeyBinding::new("secondary-e", ToggleReading, None),
        KeyBinding::new("secondary-shift-e", ToggleLivePreview, None),
        // The editor owns the typing chords: Cmd/Ctrl+B is bold, so the
        // workspace sidebar moves to Shift+B and backlinks to Shift+L.
        KeyBinding::new("secondary-shift-b", ToggleSidebar, None),
        KeyBinding::new("secondary-shift-d", ToggleFocusMode, None),
        KeyBinding::new("secondary-shift-l", ToggleBacklinks, None),
        // Graph and theme are plain Ctrl+G / Ctrl+T on Windows and Linux. On
        // macOS those chords mean find-next and new tab, so they move to
        // Cmd+Option there (bound below).
        KeyBinding::new("secondary-p", QuickSwitcher, None),
        KeyBinding::new("secondary-shift-p", CommandPalette, None),
        KeyBinding::new("secondary-shift-f", FindInWorkspace, None),
        KeyBinding::new("secondary-f", FindInNote, None),
        KeyBinding::new("secondary-w", CloseTab, None),
        KeyBinding::new("ctrl-tab", NextTab, None),
        KeyBinding::new("ctrl-shift-tab", PrevTab, None),
        KeyBinding::new("secondary-d", DailyNote, None),
        KeyBinding::new("f2", RenameSelected, None),
        KeyBinding::new("f1", ShowShortcuts, None),
        KeyBinding::new("f6", FocusNextControl, None),
        KeyBinding::new("shift-f6", FocusPreviousControl, None),
        KeyBinding::new("tab", FocusNextControl, Some("NodusControl")),
        KeyBinding::new("shift-tab", FocusPreviousControl, Some("NodusControl")),
        KeyBinding::new("tab", FocusNextControl, Some("NodusTextField")),
        KeyBinding::new("shift-tab", FocusPreviousControl, Some("NodusTextField")),
        KeyBinding::new("escape", DismissOverlay, None),
        KeyBinding::new("secondary-\\", SplitVertical, None),
        KeyBinding::new("secondary--", SplitHorizontal, None),
        KeyBinding::new("secondary-shift-u", Unsplit, None),
        KeyBinding::new("ctrl-1", FocusPrimary, None),
        KeyBinding::new("ctrl-2", FocusSecondary, None),
        KeyBinding::new("secondary-1", FocusPrimary, None),
        KeyBinding::new("secondary-2", FocusSecondary, None),
        // Source editor bindings (active when the editor has focus).
        KeyBinding::new("shift-f10", EditorContextMenu, Some("NodusEditor")),
        KeyBinding::new("tab", EditorAcceptSuggestion, Some("NodusEditor")),
        KeyBinding::new("escape", EditorDismissSuggestion, Some("NodusEditor")),
        KeyBinding::new("secondary-z", EditorUndo, Some("NodusEditor")),
        KeyBinding::new("secondary-z", EditorUndo, Some("NodusRoot")),
        KeyBinding::new("secondary-shift-z", EditorRedo, Some("NodusRoot")),
        KeyBinding::new("secondary-y", EditorRedo, Some("NodusRoot")),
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
        KeyBinding::new("home", EditorMoveHome, Some("NodusEditor")),
        KeyBinding::new("end", EditorMoveEnd, Some("NodusEditor")),
        KeyBinding::new("shift-left", EditorSelectLeft, Some("NodusEditor")),
        KeyBinding::new("shift-right", EditorSelectRight, Some("NodusEditor")),
        KeyBinding::new("shift-up", EditorSelectUp, Some("NodusEditor")),
        KeyBinding::new("shift-down", EditorSelectDown, Some("NodusEditor")),
        KeyBinding::new("shift-home", EditorSelectHome, Some("NodusEditor")),
        KeyBinding::new("shift-end", EditorSelectEnd, Some("NodusEditor")),
        KeyBinding::new("secondary-a", EditorSelectAll, Some("NodusEditor")),
        KeyBinding::new("backspace", EditorBackspace, Some("NodusEditor")),
        KeyBinding::new(
            "secondary-backspace",
            EditorDeleteWordBackward,
            Some("NodusEditor"),
        ),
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

    // Platform conventions where plain Alt+Arrow means word movement.
    #[cfg(not(target_os = "macos"))]
    cx.bind_keys([
        KeyBinding::new("alt-left", NavigateBack, None),
        KeyBinding::new("alt-right", NavigateForward, None),
        KeyBinding::new("secondary-h", ReplaceInNote, None),
        KeyBinding::new("secondary-g", ToggleGraph, None),
        KeyBinding::new("secondary-t", SetTheme, None),
        KeyBinding::new(
            "secondary-shift-left",
            EditorSelectWordLeft,
            Some("NodusEditor"),
        ),
        KeyBinding::new(
            "secondary-shift-right",
            EditorSelectWordRight,
            Some("NodusEditor"),
        ),
        KeyBinding::new(
            "secondary-home",
            EditorMoveDocumentStart,
            Some("NodusEditor"),
        ),
        KeyBinding::new("secondary-end", EditorMoveDocumentEnd, Some("NodusEditor")),
        KeyBinding::new(
            "secondary-shift-home",
            EditorSelectDocumentStart,
            Some("NodusEditor"),
        ),
        KeyBinding::new(
            "secondary-shift-end",
            EditorSelectDocumentEnd,
            Some("NodusEditor"),
        ),
        KeyBinding::new("secondary-left", EditorMoveWordLeft, Some("NodusEditor")),
        KeyBinding::new("secondary-right", EditorMoveWordRight, Some("NodusEditor")),
    ]);
    #[cfg(target_os = "macos")]
    cx.bind_keys([
        // Cmd+H is Hide, and Option+Arrow moves by word in native text.
        KeyBinding::new("secondary-alt-left", NavigateBack, None),
        KeyBinding::new("secondary-alt-right", NavigateForward, None),
        KeyBinding::new("secondary-alt-f", ReplaceInNote, None),
        KeyBinding::new("secondary-alt-g", ToggleGraph, None),
        KeyBinding::new("secondary-alt-t", SetTheme, None),
        KeyBinding::new("alt-shift-left", EditorSelectWordLeft, Some("NodusEditor")),
        KeyBinding::new(
            "alt-shift-right",
            EditorSelectWordRight,
            Some("NodusEditor"),
        ),
        KeyBinding::new("alt-left", EditorMoveWordLeft, Some("NodusEditor")),
        KeyBinding::new("alt-right", EditorMoveWordRight, Some("NodusEditor")),
        KeyBinding::new("secondary-up", EditorMoveDocumentStart, Some("NodusEditor")),
        KeyBinding::new("secondary-down", EditorMoveDocumentEnd, Some("NodusEditor")),
        KeyBinding::new(
            "secondary-shift-up",
            EditorSelectDocumentStart,
            Some("NodusEditor"),
        ),
        KeyBinding::new(
            "secondary-shift-down",
            EditorSelectDocumentEnd,
            Some("NodusEditor"),
        ),
        KeyBinding::new(
            "secondary-shift-left",
            EditorSelectHome,
            Some("NodusEditor"),
        ),
        KeyBinding::new(
            "secondary-shift-right",
            EditorSelectEnd,
            Some("NodusEditor"),
        ),
        KeyBinding::new("secondary-left", EditorMoveHome, Some("NodusEditor")),
        KeyBinding::new("secondary-right", EditorMoveEnd, Some("NodusEditor")),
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

#[cfg(test)]
mod toast_tests {
    use super::{TOAST_GAP, toast_offsets};

    #[test]
    fn toasts_stack_upward_with_a_gap() {
        assert_eq!(toast_offsets(&[]), Vec::<f32>::new());
        assert_eq!(toast_offsets(&[34.0]), vec![0.0]);
        let offsets = toast_offsets(&[34.0, 48.0, 28.0]);
        assert_eq!(offsets.len(), 3);
        assert_eq!(offsets[2], 0.0);
        assert_eq!(offsets[1], 28.0 + TOAST_GAP);
        assert_eq!(offsets[0], offsets[1] + 48.0 + TOAST_GAP);
    }
}
