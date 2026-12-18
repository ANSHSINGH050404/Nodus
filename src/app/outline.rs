//! Searchable outline for the active note, built away from the UI thread.

use std::sync::Arc;

use gpui::{AnyElement, ClipboardItem, Context, Window, div, prelude::*, px};

use super::{
    NodusRoot, TextField, TextFieldEvent,
    components::secondary_button,
    state::{ModalKind, ToastKind},
    theme,
};
use crate::markdown::outline::Heading;

impl NodusRoot {
    pub fn outline_current_heading(&self) -> Option<&str> {
        self.outline_current.as_deref()
    }

    pub fn show_outline(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.active_tab_item().and_then(|item| item.note()) else {
            self.push_toast(ToastKind::Info, "Open a note first", cx);
            return;
        };
        let Some(editor) = &tab.editor else {
            return;
        };
        let note = tab.note.clone();
        let editor = editor.read(cx);
        let revision = editor.revision();
        let source = editor.text().to_owned();
        let reading = tab.reading;
        let current_line = editor.line_col(editor.cursor()).0;
        let reading_section = if reading {
            let document = editor.reading_document();
            document
                .blocks
                .iter()
                .take(tab.reading_scroll.top_item() + 1)
                .filter(|block| matches!(block, crate::markdown::reading::Block::Heading { .. }))
                .count()
                .checked_sub(1)
        } else {
            None
        };
        self.outline_query.clear();
        self.outline_current = None;
        self.outline_request = self.outline_request.wrapping_add(1);
        let request = self.outline_request;
        let load_request = self.load_request;
        self.outline_selected = 0;
        self.outline_scroll = gpui::ScrollHandle::new();
        let field = cx.new(|cx| TextField::new("Filter headings…", cx));
        self.modal_subscription =
            Some(
                cx.subscribe_in(&field, window, |this, _, event, window, cx| match event {
                    TextFieldEvent::Changed(query) => {
                        this.outline_query = query.clone();
                        this.outline_selected = 0;
                        this.outline_scroll.scroll_to_item(0);
                        cx.notify();
                    }
                    TextFieldEvent::Submit(_) => this.activate_outline_heading(false, window, cx),
                    TextFieldEvent::Cancel => this.dismiss_modal(window, cx),
                }),
            );
        field.read(cx).focus(window);
        self.modal_field = Some(field);
        self.modal = Some(ModalKind::Outline {
            note: note.clone(),
            revision,
            headings: None,
        });
        cx.spawn(async move |weak, cx| {
            let outline = cx
                .background_executor()
                .spawn(async move { crate::markdown::outline::headings(&source) })
                .await;
            let _ = weak.update(cx, |this, cx| {
                if this.outline_request != request || this.load_request != load_request {
                    return;
                }
                if let Some(ModalKind::Outline {
                    note: current,
                    revision: current_revision,
                    headings,
                }) = &mut this.modal
                    && *current == note
                    && *current_revision == revision
                {
                    let section = if reading {
                        reading_section
                    } else {
                        outline
                            .iter()
                            .rposition(|heading| heading.line <= current_line)
                    };
                    this.outline_current = section
                        .and_then(|index| outline.get(index))
                        .map(|heading| heading.anchor.clone());
                    *headings = Some(Arc::new(outline));
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn matching_headings(&self) -> Vec<&Heading> {
        match &self.modal {
            Some(ModalKind::Outline {
                headings: Some(headings),
                ..
            }) => headings
                .iter()
                .filter(|heading| heading.matches(&self.outline_query))
                .collect(),
            _ => Vec::new(),
        }
    }

    pub fn activate_outline_heading(
        &mut self,
        copy: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(ModalKind::Outline { note, revision, .. }) = &self.modal else {
            return;
        };
        let (note, revision) = (note.clone(), *revision);
        let Some(heading) = self
            .matching_headings()
            .get(self.outline_selected)
            .copied()
            .cloned()
        else {
            return;
        };
        let Some(editor) = self.editor_for_tab_key(&super::state::TabKey::Note(note.clone()))
        else {
            return;
        };
        if editor.read(cx).revision() != revision {
            self.open_note(note, false, window, cx);
            self.show_outline(window, cx);
            self.push_toast(
                ToastKind::Info,
                "The note changed. Its outline has been refreshed.",
                cx,
            );
            return;
        }
        if copy {
            cx.write_to_clipboard(ClipboardItem::new_string(heading.local_link()));
            self.push_toast(ToastKind::Success, "Heading link copied", cx);
            return;
        }
        self.dismiss_modal(window, cx);
        self.graph_open = false;
        self.open_note(note.clone(), true, window, cx);
        if self.active_note() != Some(&note) {
            return;
        }
        if let Some(tab) = self.active_tab_item_mut().and_then(|item| item.note_mut()) {
            if tab.reading {
                if let Some(index) = editor.read(cx).reading_heading(&heading.anchor) {
                    tab.reading_scroll.scroll_to_top_of_item(index);
                }
            } else {
                editor.update(cx, |editor, cx| {
                    editor.reveal_line(heading.line);
                    cx.notify();
                });
            }
        }
        self.history.visit_section(note);
        self.focus_active_editor(window, cx);
        self.save_session_state(cx);
        cx.notify();
    }

    pub(super) fn render_outline(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme;
        let headings = self.matching_headings();
        let count = headings.len();
        let loading = matches!(self.modal, Some(ModalKind::Outline { headings: None, .. }));
        div()
            .id("heading-outline")
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, _, cx| {
                let count = this.matching_headings().len();
                match event.keystroke.key.as_str() {
                    "down" => {
                        this.outline_selected =
                            (this.outline_selected + 1).min(count.saturating_sub(1))
                    }
                    "up" => this.outline_selected = this.outline_selected.saturating_sub(1),
                    "pagedown" => {
                        this.outline_selected =
                            (this.outline_selected + 8).min(count.saturating_sub(1))
                    }
                    "pageup" => this.outline_selected = this.outline_selected.saturating_sub(8),
                    _ => return,
                }
                this.outline_scroll.scroll_to_item(this.outline_selected);
                cx.stop_propagation();
                cx.notify();
            }))
            .w(px(theme::PICKER_WIDTH))
            .p(px(theme::PANEL_PADDING))
            .rounded(px(theme::PANEL_RADIUS))
            .bg(t.overlay)
            .border_1()
            .border_color(t.border_strong)
            .shadow_lg()
            .flex()
            .flex_col()
            .gap(px(theme::SPACE_2))
            .child(div().text_base().text_color(t.fg).child("Note outline"))
            .when_some(self.modal_field.as_ref(), |el, field| {
                el.child(field.clone())
            })
            .child(
                div()
                    .id("heading-outline-results")
                    .overflow_y_scroll()
                    .track_scroll(&self.outline_scroll)
                    .max_h(px(320.0))
                    .flex()
                    .flex_col()
                    .gap(px(theme::SPACE_1))
                    .children(headings.into_iter().enumerate().map(|(index, heading)| {
                        let query = self.outline_query.clone();
                        secondary_button(("outline-heading", index), heading.title.clone(), t)
                            .pl(px(theme::SPACE_3
                                + f32::from(heading.level.saturating_sub(1))
                                    * theme::SPACE_2))
                            .justify_start()
                            .when(index == self.outline_selected, |el| el.bg(t.accent_soft))
                            .when(
                                self.outline_current.as_deref() == Some(heading.anchor.as_str()),
                                |el| {
                                    el.child(
                                        div()
                                            .ml(px(theme::SPACE_2))
                                            .text_xs()
                                            .text_color(t.muted)
                                            .child("Current section"),
                                    )
                                },
                            )
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if this.outline_query != query {
                                    return;
                                }
                                this.outline_selected = index;
                                this.activate_outline_heading(false, window, cx);
                            }))
                    }))
                    .when(count == 0, |el| {
                        el.child(div().text_sm().text_color(t.muted).child(if loading {
                            "Reading headings…"
                        } else {
                            "No matching headings"
                        }))
                    }),
            )
            .child(
                div().text_xs().text_color(t.muted).child(
                    "↑↓ navigate · Enter opens · Copy link targets a heading within this note",
                ),
            )
            .child(
                div()
                    .flex()
                    .gap(px(theme::SPACE_2))
                    .child(
                        secondary_button("outline-open", "Go to heading", t).on_click(cx.listener(
                            |this, _, window, cx| this.activate_outline_heading(false, window, cx),
                        )),
                    )
                    .child(
                        secondary_button("outline-copy", "Copy link", t).on_click(cx.listener(
                            |this, _, window, cx| this.activate_outline_heading(true, window, cx),
                        )),
                    )
                    .child(secondary_button("outline-close", "Close", t).on_click(
                        cx.listener(|this, _, window, cx| this.dismiss_modal(window, cx)),
                    )),
            )
            .into_any_element()
    }
}
