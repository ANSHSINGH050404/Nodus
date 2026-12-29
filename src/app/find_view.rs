//! In-note Find and Replace modal. Find is Ctrl/Cmd+F everywhere; replace is
//! Ctrl/Cmd+H on Windows/Linux and Cmd+Option+F on macOS.
//!
//! The modal edits the active source/live-preview buffer through the editor's
//! match API. All match computation lives in `crate::search::find`; this module
//! only wires text fields, buttons, keyboard focus, and status text.

use super::*;
use gpui::{AnyElement, Context, KeyDownEvent, Window, div, prelude::*, px};

impl NodusRoot {
    pub(super) fn find_in_note_action(
        &mut self,
        _: &FindInNote,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_find_replace(false, window, cx);
    }

    pub(super) fn replace_in_note_action(
        &mut self,
        _: &ReplaceInNote,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_find_replace(true, window, cx);
    }

    fn find_active_editor(&self) -> Option<Entity<NoteEditor>> {
        self.active_tab_item()
            .and_then(|tab| tab.note())
            .filter(|note| !note.reading)
            .and_then(|note| note.editor.clone())
    }

    fn active_reading_tab(&self) -> Option<&NoteTab> {
        self.active_tab_item()
            .and_then(|tab| tab.note())
            .filter(|note| note.reading)
    }

    fn reading_matches(
        &self,
        _document: &crate::markdown::reading::ReadingDocument,
        query: &str,
        cx: &App,
    ) -> Rc<Vec<crate::markdown::reading::ReadingMatch>> {
        self.active_reading_tab()
            .and_then(|tab| tab.editor.as_ref())
            .map(|editor| editor.read(cx).reading_matches(query))
            .unwrap_or_default()
    }

    /// Open the Find/Replace modal and seed it from the current selection.
    pub(super) fn open_find_replace(
        &mut self,
        replace: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.active_reading_tab().is_some() {
            if replace {
                self.push_toast(
                    ToastKind::Info,
                    "Replace is unavailable in reading mode",
                    cx,
                );
            }
            self.find_field
                .update(cx, |field, cx| field.set_text(String::new(), true, cx));
            self.replace_field
                .update(cx, |field, cx| field.set_text("", false, cx));
            self.reading_find_active = None;
            self.modal = Some(ModalKind::FindReplace { replace: false });
            self.modal_field = Some(self.find_field.clone());
            self.modal_subscription = None;
            self.find_field.read(cx).focus(window);
            cx.notify();
            return;
        }
        let Some(editor) = self.find_active_editor() else {
            self.push_toast(
                ToastKind::Info,
                "Open a note in Source or Live Preview to find text",
                cx,
            );
            return;
        };
        editor.update(cx, |editor, _| editor.begin_find());
        let selected = {
            let editor = editor.read(cx);
            editor
                .text()
                .get(editor.selection())
                .filter(|text| !text.contains('\n') && text.len() <= 256)
                .unwrap_or_default()
                .to_string()
        };
        self.find_field
            .update(cx, |field, cx| field.set_text(selected.clone(), true, cx));
        self.replace_field
            .update(cx, |field, cx| field.set_text("", false, cx));
        if selected.is_empty() {
            editor.update(cx, |editor, cx| editor.clear_find(cx));
        } else {
            editor.update(cx, |editor, cx| editor.set_find_query(&selected, cx));
        }
        self.modal = Some(ModalKind::FindReplace { replace });
        self.modal_field = Some(self.find_field.clone());
        self.modal_subscription = None;
        self.find_field.read(cx).focus(window);
        cx.notify();
    }

    pub(super) fn find_field_changed(&mut self, value: String, cx: &mut Context<Self>) {
        let query = value.trim_end_matches(['\r', '\n']).to_string();
        if self.active_reading_tab().is_some() {
            self.reading_find_active = None;
        } else if let Some(editor) = self.find_active_editor() {
            editor.update(cx, |editor, cx| editor.set_find_query(&query, cx));
        }
        cx.notify();
    }

    pub(super) fn find_next_action(&mut self, forward: bool, cx: &mut Context<Self>) {
        if self.active_reading_tab().is_some() {
            let matches = {
                let Some(tab) = self.active_reading_tab() else {
                    return;
                };
                let document = self.note_reading_document(tab, cx);
                let query = self
                    .find_field
                    .read(cx)
                    .text()
                    .trim_end_matches(['\r', '\n'])
                    .to_string();
                self.reading_matches(&document, &query, cx)
            };
            if matches.is_empty() {
                self.reading_find_active = None;
                cx.notify();
                return;
            }
            let current = self
                .reading_find_active
                .filter(|index| *index < matches.len());
            let next = match (current, forward) {
                (None, true) => 0,
                (None, false) => matches.len() - 1,
                (Some(current), true) => (current + 1) % matches.len(),
                (Some(current), false) => {
                    if current == 0 {
                        matches.len() - 1
                    } else {
                        current - 1
                    }
                }
            };
            self.reading_find_active = Some(next);
            if let Some(tab) = self.active_reading_tab() {
                tab.reading_scroll
                    .scroll_to_top_of_item(matches[next].block);
            }
            cx.notify();
            return;
        }
        let Some(editor) = self.find_active_editor() else {
            return;
        };
        let query = self.find_field.read(cx).text().to_string();
        editor.update(cx, |editor, cx| {
            if query.is_empty() {
                editor.clear_find(cx);
            } else {
                editor.set_find_query(&query, cx);
                editor.find_next(forward, cx);
            }
        });
        cx.notify();
    }

    /// Remove find highlights when the modal closes.
    pub(super) fn clear_find_highlights(&mut self, cx: &mut App) {
        if self.active_reading_tab().is_some() {
            self.reading_find_active = None;
        }
        if let Some(editor) = self.find_active_editor() {
            editor.update(cx, |editor, cx| editor.clear_find(cx));
        }
    }

    pub(super) fn replace_current_action(&mut self, cx: &mut Context<Self>) {
        if self.active_reading_tab().is_some() {
            self.push_toast(
                ToastKind::Info,
                "Replace is unavailable in reading mode",
                cx,
            );
            return;
        }
        let Some(editor) = self.find_active_editor() else {
            return;
        };
        let query = self.find_field.read(cx).text().to_string();
        let replacement = self.replace_field.read(cx).text().to_string();
        editor.update(cx, |editor, cx| {
            editor.set_find_query(&query, cx);
            editor.replace_current(&replacement, cx);
        });
        cx.notify();
    }

    pub(super) fn replace_all_action(&mut self, cx: &mut Context<Self>) {
        if self.active_reading_tab().is_some() {
            self.push_toast(
                ToastKind::Info,
                "Replace is unavailable in reading mode",
                cx,
            );
            return;
        }
        let Some(editor) = self.find_active_editor() else {
            return;
        };
        let query = self.find_field.read(cx).text().to_string();
        let replacement = self.replace_field.read(cx).text().to_string();
        let replaced = editor.update(cx, |editor, cx| {
            editor.set_find_query(&query, cx);
            editor.replace_all(&replacement, cx)
        });
        if replaced > 0 {
            self.push_toast(
                ToastKind::Success,
                format!(
                    "Replaced {replaced} occurrence{}",
                    if replaced == 1 { "" } else { "s" }
                ),
                cx,
            );
        } else {
            self.push_toast(ToastKind::Info, "No matches to replace", cx);
        }
        cx.notify();
    }

    pub(super) fn render_find_replace(&self, replace: bool, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme;
        let reading = self.active_reading_tab().is_some();
        let replace = replace && !reading;
        let (count, active) = if reading {
            let Some(tab) = self.active_reading_tab() else {
                return div().into_any_element();
            };
            let document = self.note_reading_document(tab, cx);
            let query = self
                .find_field
                .read(cx)
                .text()
                .trim_end_matches(['\r', '\n'])
                .to_string();
            let matches = self.reading_matches(&document, &query, cx);
            (
                matches.len(),
                self.reading_find_active
                    .filter(|index| *index < matches.len()),
            )
        } else {
            self.find_active_editor()
                .map(|editor| {
                    let editor = editor.read(cx);
                    (editor.find_match_count(), editor.find_active_match())
                })
                .unwrap_or((0, None))
        };
        let query_empty = self
            .find_field
            .read(cx)
            .text()
            .trim_end_matches(['\r', '\n'])
            .is_empty();
        let status = find_status(query_empty, count, active);

        let find_row = div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(
                div()
                    .text_xs()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(theme.muted)
                    .child("Find"),
            )
            .child(
                div()
                    .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                        if replace
                            && event.keystroke.key == "tab"
                            && !event.keystroke.modifiers.shift
                        {
                            this.replace_field.read(cx).focus(window);
                            cx.stop_propagation();
                        }
                    }))
                    .child(self.find_field.clone()),
            );

        let mut card = div()
            .w(px(520.0))
            .p(px(crate::app::theme::PANEL_PADDING))
            .rounded(px(crate::app::theme::PANEL_RADIUS))
            .bg(theme.overlay)
            .border_1()
            .border_color(theme.border_strong)
            .shadow_lg()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_base()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.fg)
                            .child(if replace {
                                "Find and replace"
                            } else if reading {
                                "Find in reading"
                            } else {
                                "Find in note"
                            }),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(if count == 0 && !query_empty {
                                theme.danger
                            } else {
                                theme.muted
                            })
                            .child(status),
                    ),
            )
            .child(find_row);

        if !reading && let Some(editor) = self.find_active_editor() {
            let options = editor.read(cx).find_options();
            let mut controls = div().flex().flex_wrap().gap(px(theme::SPACE_2));
            for (option, id, label, active) in [
                (0, "find-case", "Match case", options.match_case),
                (1, "find-word", "Whole word", options.whole_word),
                (
                    2,
                    "find-selection",
                    "In selection",
                    options.selection.is_some(),
                ),
                (3, "find-regex", "Regex", options.regex),
            ] {
                let editor = editor.clone();
                controls = controls.child(
                    secondary_button(id, label, theme)
                        .when(active, |button| button.bg(theme.accent_soft))
                        .on_click(cx.listener(move |_, _, _, cx| {
                            editor.update(cx, |editor, cx| editor.toggle_find_option(option, cx));
                            cx.notify();
                        })),
                );
            }
            card = card.child(controls);
            if let Some(error) = self
                .find_active_editor()
                .and_then(|editor| editor.read(cx).find_error().map(str::to_string))
            {
                card = card.child(div().text_xs().text_color(theme.danger).child(error));
            }
            if options.regex {
                card = card.child(div().text_xs().text_color(theme.muted).child("Regex replacements: $1 or ${name} for captures; $$ for a literal dollar. In selection limits matches, not anchors."));
            }
        }

        if replace {
            card = card.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.muted)
                            .child("Replace with"),
                    )
                    .child(
                        div()
                            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                                if event.keystroke.key == "tab" {
                                    this.find_field.read(cx).focus(window);
                                    cx.stop_propagation();
                                }
                            }))
                            .child(self.replace_field.clone()),
                    ),
            );
        }

        let mut actions = div()
            .flex()
            .items_center()
            .gap(px(7.0))
            .child(
                secondary_button("find-prev", "Previous", theme)
                    .on_click(cx.listener(|this, _, _, cx| this.find_next_action(false, cx))),
            )
            .child(
                secondary_button("find-next", "Next", theme)
                    .on_click(cx.listener(|this, _, _, cx| this.find_next_action(true, cx))),
            );

        if replace {
            actions = actions
                .child(
                    secondary_button("find-replace-one", "Replace", theme)
                        .on_click(cx.listener(|this, _, _, cx| this.replace_current_action(cx))),
                )
                .child(
                    secondary_button("find-replace-all", "Replace all", theme)
                        .on_click(cx.listener(|this, _, _, cx| this.replace_all_action(cx))),
                );
        }

        card.child(
            div()
                .mt(px(2.0))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.dim)
                        .child("Enter to find next · Esc to close"),
                )
                .child(actions.child(
                    secondary_button("find-done", "Done", theme).on_click(
                        cx.listener(|this, _, window, cx| this.dismiss_modal(window, cx)),
                    ),
                )),
        )
        .into_any_element()
    }
}

fn find_status(query_empty: bool, count: usize, active: Option<usize>) -> String {
    if query_empty {
        "Type to find".into()
    } else if count == 0 {
        "No matches".into()
    } else if let Some(active) = active {
        format!("{} of {count} matches", (active + 1).min(count))
    } else {
        format!("{count} matches")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_reports_empty_missing_and_active_matches() {
        assert_eq!(find_status(true, 0, None), "Type to find");
        assert_eq!(find_status(false, 0, None), "No matches");
        assert_eq!(find_status(false, 4, None), "4 matches");
        assert_eq!(find_status(false, 4, Some(0)), "1 of 4 matches");
        assert_eq!(find_status(false, 4, Some(9)), "4 of 4 matches");
    }
}
