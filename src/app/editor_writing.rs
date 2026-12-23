//! Writing suggestions remain in the editor's normal undo and autosave flow.
use super::*;
use crate::notes::writing::{Request, Suggestion, SuggestionAction, Trigger};
use gpui::{AnyElement, ScrollHandle, anchored, deferred};

#[derive(Default)]
pub(super) struct State {
    request: Option<Request>,
    suggestions: Vec<Suggestion>,
    selected: usize,
    scroll: ScrollHandle,
}

impl NoteEditor {
    pub(super) fn render_selection_toolbar(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.buffer.has_selection()
            || self.drag_selecting
            || self.is_composing()
            || !self.focus_handle.contains_focused(window, cx)
        {
            return None;
        }
        let t = theme::active();
        let (position, height) = self.offset_position(self.cursor(), window);
        let actions: Vec<(&str, &str, Box<dyn gpui::Action>)> = vec![
            ("Bold", "Ctrl/Cmd+B", Box::new(EditorToggleBold)),
            ("Italic", "Ctrl/Cmd+I", Box::new(EditorToggleItalic)),
            ("Code", "Ctrl/Cmd+`", Box::new(EditorToggleCode)),
            ("Link", "Ctrl/Cmd+K", Box::new(InsertLink)),
            (
                "Extract",
                "Extract selection into note",
                Box::new(ExtractSelection),
            ),
        ];
        Some(
            deferred(
                anchored()
                    .position(point(position.x, position.y + height))
                    .snap_to_window_with_margin(px(theme::SPACE_2))
                    .child(
                        div()
                            .id("selection-toolbar")
                            .occlude()
                            .bg(t.overlay)
                            .border_1()
                            .border_color(t.border_strong)
                            .rounded(px(theme::PANEL_RADIUS))
                            .p(px(theme::SPACE_1))
                            .flex()
                            .flex_wrap()
                            .gap(px(theme::SPACE_1))
                            .shadow_lg()
                            .max_w(window.viewport_size().width - px(theme::SPACE_4))
                            .children(actions.into_iter().enumerate().map(
                                |(index, (label, hint, action))| {
                                    let focus = self.focus_handle.clone();
                                    crate::app::components::secondary_button(
                                        ("selection-action", index),
                                        label,
                                        t,
                                    )
                                    .tooltip(move |_, cx| {
                                        cx.new(|_| crate::app::components::LabelTooltip {
                                            label: hint.into(),
                                            theme: t,
                                        })
                                        .into()
                                    })
                                    .on_click(
                                        move |_, window, cx| {
                                            window.focus(&focus);
                                            window.dispatch_action(action.boxed_clone(), cx);
                                        },
                                    )
                                },
                            )),
                    ),
            )
            .with_priority(2)
            .into_any_element(),
        )
    }

    pub(crate) fn writing_request(&self) -> Option<Request> {
        if self.buffer.has_selection() || self.is_composing() {
            return None;
        }
        let cursor = self.cursor();
        let line = self.buffer.line_col(cursor).0;
        let highlighted = self.highlighted.get(line)?;
        if matches!(
            highlighted.base.role,
            Role::Code | Role::Muted | Role::Fenced(_)
        ) {
            return None;
        }
        let local = cursor.saturating_sub(*self.line_offsets.get(line)?);
        if highlighted.spans.iter().any(|span| {
            span.range.contains(&local.saturating_sub(1))
                && matches!(span.style.role, Role::Code | Role::Fenced(_))
        }) {
            return None;
        }
        crate::notes::writing::request(self.text(), cursor)
    }

    pub(super) fn update_writing_request(&mut self, cx: &mut Context<Self>) {
        self.writing = State::default();
        let Some(request) = self.writing_request() else {
            return;
        };
        self.writing.request = Some(request.clone());
        match request.trigger {
            Trigger::Slash => {
                let before = &self.text()[..request.range.start];
                let indent = before.rsplit('\n').next().unwrap_or("");
                let newline = if self.text().contains("\r\n") {
                    "\r\n"
                } else {
                    "\n"
                };
                self.writing.suggestions =
                    crate::notes::writing::slash_suggestions(&request.query, indent, newline);
            }
            Trigger::WikiLink => cx.emit(EditorEvent::Suggest(request)),
        }
    }

    pub(crate) fn set_writing_suggestions(
        &mut self,
        revision: u64,
        request: Request,
        suggestions: Vec<Suggestion>,
        cx: &mut Context<Self>,
    ) {
        if self.revision() == revision
            && self.writing.request.as_ref() == Some(&request)
            && self.writing_request().as_ref() == Some(&request)
        {
            self.writing.suggestions = suggestions;
            self.writing.selected = 0;
            cx.notify();
        }
    }

    pub(super) fn dismiss_writing(&mut self, cx: &mut Context<Self>) -> bool {
        let open = self.writing.request.is_some();
        self.writing = State::default();
        if open {
            cx.notify();
        }
        open
    }

    pub(super) fn move_writing_selection(&mut self, down: bool, cx: &mut Context<Self>) -> bool {
        if self.writing_request() != self.writing.request {
            self.dismiss_writing(cx);
            return false;
        }
        if self.writing.suggestions.is_empty() {
            return false;
        }
        self.writing.selected = crate::app::quick_switcher::next_selection(
            self.writing.selected,
            self.writing.suggestions.len(),
            down,
        );
        self.writing.scroll.scroll_to_item(self.writing.selected);
        cx.notify();
        true
    }

    pub(super) fn accept_writing(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(request) = self.writing.request.clone() else {
            return false;
        };
        if self.writing_request().as_ref() != Some(&request) {
            self.dismiss_writing(cx);
            return false;
        }
        let Some(suggestion) = self.writing.suggestions.get(self.writing.selected).cloned() else {
            return false;
        };
        self.writing = State::default();
        match suggestion.action {
            SuggestionAction::CreateNote(title) => cx.emit(EditorEvent::CreateLinkedNote {
                title,
                request,
                revision: self.revision(),
            }),
            SuggestionAction::Insert => {
                let start = request.range.start;
                self.buffer.replace_range(
                    request.range,
                    &suggestion.replacement,
                    EditKind::Replace,
                );
                if let Some(cursor) = suggestion.cursor {
                    self.buffer.set_cursor(start + cursor);
                }
                self.note_edited(cx);
                self.dismiss_writing(cx);
            }
            SuggestionAction::Template => {
                self.buffer.select(request.range.start, request.range.end);
                window.dispatch_action(Box::new(InsertTemplate), cx);
            }
        }
        true
    }

    pub(crate) fn replace_if_current(
        &mut self,
        revision: u64,
        selection: Range<usize>,
        replacement: &str,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self
            .buffer
            .replace_selection_if_current(revision, selection, replacement)
        {
            return false;
        }
        self.note_edited(cx);
        self.dismiss_writing(cx);
        true
    }

    pub(crate) fn complete_created_link(
        &mut self,
        revision: u64,
        request: &Request,
        target: &str,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.revision() != revision || self.writing_request().as_ref() != Some(request) {
            return false;
        }
        let link = format!("[[{target}{}]]", request.alias);
        self.buffer
            .replace_range(request.range.clone(), &link, EditKind::Replace);
        self.note_edited(cx);
        self.dismiss_writing(cx);
        true
    }

    pub(super) fn render_writing_suggestions(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self.writing.suggestions.is_empty()
            || !self.focus_handle.is_focused(window)
            || self.writing_request() != self.writing.request
        {
            return None;
        }
        let t = theme::active();
        let (position, height) = self.offset_position(self.cursor(), window);
        let position = point(position.x, position.y + height);
        Some(
            deferred(
                anchored()
                    .position(position)
                    .snap_to_window_with_margin(px(theme::SPACE_2))
                    .child(
                        div()
                            .id("writing-suggestions")
                            .occlude()
                            .w(px(theme::WRITING_SUGGESTIONS_WIDTH))
                            .max_w(window.viewport_size().width - px(theme::SPACE_4))
                            .p(px(theme::SPACE_1))
                            .rounded(px(theme::PANEL_RADIUS))
                            .border_1()
                            .border_color(t.border_strong)
                            .bg(t.overlay)
                            .shadow_lg()
                            .cursor_default()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .id("writing-suggestion-rows")
                                    .max_h(px(theme::WRITING_SUGGESTIONS_HEIGHT))
                                    .overflow_y_scroll()
                                    .track_scroll(&self.writing.scroll)
                                    .children(self.writing.suggestions.iter().enumerate().map(
                                        |(index, item)| {
                                            div()
                                                .id(("writing-suggestion", index))
                                                .px(px(theme::SPACE_3))
                                                .py(px(theme::SPACE_2))
                                                .rounded(px(theme::CONTROL_RADIUS))
                                                .text_sm()
                                                .text_color(t.fg)
                                                .cursor_pointer()
                                                .when(index == self.writing.selected, |el| {
                                                    el.bg(t.row_active)
                                                })
                                                .hover(|s| s.bg(t.surface_hover))
                                                .flex()
                                                .flex_col()
                                                .child(item.label.clone())
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .text_color(t.muted)
                                                        .child(item.detail.clone()),
                                                )
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(move |this, _, window, cx| {
                                                        this.writing.selected = index;
                                                        this.accept_writing(window, cx);
                                                        cx.stop_propagation();
                                                    }),
                                                )
                                        },
                                    )),
                            )
                            .child(
                                div()
                                    .px(px(theme::SPACE_3))
                                    .py(px(theme::SPACE_2))
                                    .text_xs()
                                    .text_color(t.muted)
                                    .child("↑↓ choose · Enter or Tab insert · Esc dismiss"),
                            ),
                    ),
            )
            .with_priority(2)
            .into_any_element(),
        )
    }
}
