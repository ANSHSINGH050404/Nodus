//! Native, bundled plugins only. Every edit goes through the current GPUI editor.
mod market;
mod panels;

use super::components::badge;
use super::*;
use crate::daily_notes::{DailyDate, calendar_month};
use crate::plugins::{Change, Clock, IDEAS, Kind, Outline, Plugins, expand, word_status};
use gpui::{Div, EntityId, EntityInputHandler, FontWeight, Pixels};
use std::ops::Range;

const PAGE: usize = 10;
const SAMPLE: &str = "# {{name}} · {{date}}\n\nStarted at {{time}} UTC\n";
const MAX_NOTE_BYTES: usize = 80 * 1024;

fn row() -> Div {
    div().flex().flex_wrap().items_center().gap_2()
}
fn column() -> Div {
    div().flex().flex_col().gap_2()
}
fn title(label: impl Into<String>) -> Div {
    div().font_weight(FontWeight::SEMIBOLD).child(label.into())
}
fn note(text: impl Into<String>) -> Div {
    div().text_color(theme::active().muted).child(text.into())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Filter {
    All,
    Writing,
    Planning,
    Statistics,
    Installed,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum FilterTasks {
    All,
    Open,
    Done,
}

struct CalendarState {
    date: DailyDate,
}
struct TemplateState {
    name: Entity<TextField>,
    clock: Clock,
}
struct TasksState {
    filter: FilterTasks,
    page: usize,
}
#[derive(Default)]
struct BoardState {
    start: usize,
    page: usize,
}

pub(super) struct State {
    pub(super) market: bool,
    settings: Plugins,
    detail: Option<Kind>,
    review: Option<(Kind, Change)>,
    filter: Filter,
    search: Entity<TextField>,
    template: TemplateState,
    _subscriptions: [Subscription; 2],
    close: FocusHandle,
    current: Option<Kind>,
    editing: bool,
    epoch: u64,
    calendar: CalendarState,
    tasks: TasksState,
    board: BoardState,
    prompt: usize,
    note: Option<NoteId>,
    observed: Option<(EntityId, Subscription)>,
    projection: Option<(EntityId, u64)>,
    pending: Option<gpui::Task<()>>,
    outline: Option<Outline>,
}

impl State {
    pub(super) fn new(settings: Plugins, window: &mut Window, cx: &mut Context<NodusRoot>) -> Self {
        let search = cx.new(|cx| TextField::new("Search plugins", cx));
        let name = cx.new(|cx| TextField::new("Name for {{name}}", cx));
        let subscriptions = [&search, &name].map(|field| {
            cx.subscribe_in(
                field,
                window,
                |this: &mut NodusRoot, _, event: &TextFieldEvent, window, cx| match event {
                    TextFieldEvent::Changed(_) => {
                        this.plugins.epoch += 1;
                        cx.notify();
                    }
                    TextFieldEvent::Cancel => this.plugin_back(window, cx),
                    TextFieldEvent::Submit(_) => window.focus_next(),
                },
            )
        });
        Self {
            settings,
            search,
            template: TemplateState {
                name,
                clock: Clock::now(),
            },
            _subscriptions: subscriptions,
            close: cx.focus_handle(),
            market: false,
            detail: None,
            review: None,
            filter: Filter::All,
            current: None,
            editing: false,
            epoch: 0,
            calendar: CalendarState { date: today() },
            tasks: TasksState {
                filter: FilterTasks::All,
                page: 0,
            },
            board: BoardState::default(),
            prompt: 0,
            note: None,
            observed: None,
            projection: None,
            pending: None,
            outline: None,
        }
    }

    pub(super) fn visible(&self) -> bool {
        self.market || self.current.is_some()
    }
    pub(super) fn leave_market(&mut self) {
        self.market = false;
        self.detail = None;
        self.review = None;
    }
    fn invalidate(&mut self) {
        self.epoch += 1;
        self.editing = false;
        self.projection = None;
        self.pending = None;
        self.outline = None;
    }
    fn reset_note_tools(&mut self, cx: &mut Context<NodusRoot>) {
        self.tasks.page = 0;
        self.board = BoardState::default();
        self.template
            .name
            .update(cx, |field, cx| field.set_text("", false, cx));
    }
    pub(super) fn reset_workspace(&mut self, cx: &mut Context<NodusRoot>) {
        self.leave_market();
        self.current = None;
        self.prompt = 0;
        self.note = None;
        self.observed = None;
        self.calendar.date = today();
        self.filter = Filter::All;
        self.tasks.filter = FilterTasks::All;
        self.search
            .update(cx, |field, cx| field.set_text("", false, cx));
        self.invalidate();
        self.reset_note_tools(cx);
    }
}

fn today() -> DailyDate {
    DailyDate::parse(&local_date_string()).unwrap_or_else(|| Clock::now().day)
}

impl NodusRoot {
    fn plugin_root(&self) -> Option<&str> {
        self.runtime.as_ref()?.workspace.root().to_str()
    }
    fn enabled(&self, kind: Kind) -> bool {
        self.plugins.settings.enabled(kind, self.plugin_root())
    }

    fn change_plugin(
        &mut self,
        kind: Kind,
        change: Change,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut next = self.plugins.settings.clone();
        let saved = next.apply(kind, change, self.plugin_root()).and_then(|()| {
            let mut state = self
                .persisted
                .lock()
                .map_err(|_| anyhow::anyhow!("State unavailable"))?;
            let previous = std::mem::replace(&mut state.plugins, next.clone());
            if let Err(error) = state.save() {
                state.plugins = previous;
                return Err(error);
            }
            Ok(())
        });
        if let Err(error) = saved {
            self.push_toast(
                ToastKind::Error,
                format!("Plugin settings unchanged. {error}"),
                cx,
            );
            return;
        }
        self.plugins.settings = next;
        self.plugins.review = None;
        self.plugins.detail = Some(kind);
        self.plugins.invalidate();
        if kind == Kind::Prompt {
            self.plugins.prompt = 0;
        }
        if !self.enabled(kind) && self.plugins.current == Some(kind) {
            self.plugins.current = None;
        }
        self.plugins.close.focus(window);
        cx.notify();
    }

    pub(super) fn toggle_market(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.plugins.market {
            self.close_plugins(window, cx);
            return;
        }
        self.popup_menu = None;
        self.plugins.invalidate();
        self.plugins.current = None;
        self.plugins.market = true;
        self.plugins.search.read(cx).focus(window);
        cx.notify();
    }
    pub(super) fn close_plugins(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.plugins.leave_market();
        self.plugins.current = None;
        self.plugins.invalidate();
        if self.graph_open {
            self.graph_focus.focus(window);
        } else {
            self.focus_active_editor(window, cx);
        }
        cx.notify();
    }
    pub(super) fn plugin_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.plugins.review.take().is_some() {
            self.plugins.close.focus(window);
        } else if self.plugins.detail.take().is_some() {
            self.plugins.search.read(cx).focus(window);
        } else if self.plugins.market
            && (!self.plugins.search.read(cx).text().is_empty()
                || self.plugins.filter != Filter::All)
        {
            self.plugins.filter = Filter::All;
            self.plugins
                .search
                .update(cx, |field, cx| field.set_text("", false, cx));
            self.plugins.search.read(cx).focus(window);
        } else {
            self.close_plugins(window, cx);
        }
        cx.notify();
    }
    fn show_panel(&mut self, kind: Option<Kind>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(kind) = kind else {
            self.close_plugins(window, cx);
            return;
        };
        if !self.enabled(kind) || !kind.panel() {
            return;
        }
        self.plugins.leave_market();
        self.plugins.invalidate();
        self.plugins.current = Some(kind);
        if kind == Kind::Template {
            self.plugins.template.clock = Clock::now();
        }
        self.plugins.close.focus(window);
        if self.graph_open {
            self.graph_open = false;
            self.save_session_state(cx);
        }
        cx.notify();
    }

    // Reading note text does not grant permission to edit it. The active tab
    // follows the focused pane, including when two panes show different notes.
    fn plugin_note_editor(&self) -> Option<Entity<NoteEditor>> {
        if self.graph_open || self.scanning || self.syncing {
            return None;
        }
        self.active_tab_item()?.note()?.editor.clone()
    }

    fn plugin_editor(&self) -> Option<Entity<NoteEditor>> {
        if self.graph_open || self.pane_tabs.is_split() || self.scanning || self.syncing {
            return None;
        }
        let tab = self.active_tab_item()?.note()?;
        if tab.reading || tab.disk_missing || tab.conflict.is_some() {
            return None;
        }
        tab.editor.clone()
    }

    pub(super) fn sync_plugins(&mut self, cx: &mut Context<Self>) {
        let note = self.active_note().cloned();
        if self.plugins.note != note {
            self.plugins.invalidate();
            self.plugins.reset_note_tools(cx);
            self.plugins.note = note;
        }
        let current = self.plugins.current;
        let needs_editor = !self.plugins.market
            && (current.is_some_and(Kind::reads_note) || self.enabled(Kind::Word));
        let editor = needs_editor
            .then(|| {
                self.plugin_editor().or_else(|| {
                    self.enabled(Kind::Word)
                        .then(|| self.plugin_note_editor())
                        .flatten()
                })
            })
            .flatten();
        let id = editor.as_ref().map(|ed| ed.entity_id());
        if self.plugins.observed.as_ref().map(|pair| pair.0) != id {
            self.plugins.invalidate();
            self.plugins.observed = editor
                .as_ref()
                .map(|ed| (ed.entity_id(), cx.observe(ed, |_, _, cx| cx.notify())));
        }
        let Some(editor) = editor else { return };
        if !matches!(current, Some(Kind::Tasks | Kind::Board)) || self.plugin_editor().is_none() {
            return;
        }
        let buffer = editor.read(cx);
        if buffer.is_composing() || buffer.text().len() > MAX_NOTE_BYTES {
            self.plugins.projection = None;
            self.plugins.outline = None;
            self.plugins.pending = None;
            return;
        }
        let key = (editor.entity_id(), buffer.revision());
        if self.plugins.projection == Some(key) {
            return;
        }
        let text = buffer.text().to_owned();
        self.plugins.projection = Some(key);
        self.plugins.outline = None;
        self.plugins.pending = Some(cx.spawn(async move |weak, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(60))
                .await;
            let model = cx
                .background_executor()
                .spawn(async move { Outline::parse(&text) })
                .await;
            let _ = weak.update(cx, |this, cx| {
                if this.plugins.projection == Some(key) {
                    this.plugins.outline = Some(model);
                    cx.notify();
                }
            });
        }));
    }

    pub(super) fn plugin_area_width(&self, window: &Window) -> Pixels {
        let view = f32::from(window.viewport_size().width);
        // The docked sidebar owns its width plus the resizer strip; the note
        // panel is borderless and flush, so nothing else is subtracted. Focus
        // mode never docks the sidebar, so the note owns the whole width.
        let docked = !self.focus_mode && self.sidebar_open && self.sidebar_overlay.is_none();
        let width = if docked {
            self.sidebar_width + theme::PANEL_GAP
        } else {
            0.
        };
        px((view - width).max(1.))
    }
}
