//! Quick Switcher — fuzzy file finder opened with Ctrl+P.
//!
//! Lists every note in the workspace, filters by substring/fuzzy match as you
//! type, and opens the highlighted note on Enter.

use gpui::{AnyElement, Context, Window, div, prelude::*, px};

use crate::app::theme;
use crate::app::{NodusRoot, TextFieldEvent, assets::icon, text_field::TextField};
use crate::notes::NoteId;

/// Render the Quick Switcher modal content.
pub fn render_quick_switcher(root: &NodusRoot, cx: &mut Context<NodusRoot>) -> AnyElement {
    let matching = root.quick_switcher_matches();
    let selected = root
        .quick_switcher_selected
        .min(matching.len().saturating_sub(1));

    let is_empty = matching.is_empty();

    div()
        .id("quick-switcher")
        .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, _, cx| {
            let count = this.quick_switcher_matches().len();
            match event.keystroke.key.as_str() {
                "down" => {
                    this.quick_switcher_selected =
                        next_selection(this.quick_switcher_selected, count, true)
                }
                "up" => {
                    this.quick_switcher_selected =
                        next_selection(this.quick_switcher_selected, count, false)
                }
                _ => return,
            }
            this.quick_switcher_scroll
                .scroll_to_item(this.quick_switcher_selected);
            cx.stop_propagation();
            cx.notify();
        }))
        .w(px(460.0))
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
                .text_base()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(theme::active().fg)
                .child("Quick Switcher"),
        )
        .when_some(root.modal_field.as_ref(), |el, field| {
            el.child(field.clone())
        })
        .child(
            div()
                .id("quick-switcher-results")
                .overflow_y_scroll()
                .track_scroll(&root.quick_switcher_scroll)
                .flex()
                .flex_col()
                .gap(px(2.0))
                .max_h(px(300.0))
                .when(!is_empty, |el| {
                    el.children(
                        matching
                            .iter()
                            .enumerate()
                            .map(|(i, note)| render_quick_switcher_row(note, i, i == selected, cx)),
                    )
                })
                .when(is_empty, |el| {
                    el.child(
                        div()
                            .py(px(8.0))
                            .text_xs()
                            .text_color(theme::active().muted)
                            .text_center()
                            .child("No matching notes"),
                    )
                }),
        )
        .child(
            div()
                .text_xs()
                .text_color(theme::active().muted)
                .child(format!(
                    "{} note{} · ↑↓ to navigate · ⏎ to open · Esc to close",
                    matching.len(),
                    if matching.len() == 1 { "" } else { "s" }
                )),
        )
        .into_any_element()
}

/// Render a single row in the quick switcher list.
fn render_quick_switcher_row(
    note: &NoteId,
    index: usize,
    selected: bool,
    cx: &mut Context<NodusRoot>,
) -> AnyElement {
    let fg = if selected {
        theme::active().accent_fg
    } else {
        theme::active().fg
    };
    let bg = if selected {
        theme::active().accent
    } else {
        theme::hsla(0.0, 0.0, 0.0, 0.0)
    };

    let clicked = note.clone();
    div()
        .id(("quick-switcher-result", index))
        .on_click(cx.listener(move |this, _, window, cx| {
            this.dismiss_modal(window, cx);
            this.open_note(clicked.clone(), true, window, cx);
        }))
        .px(px(10.0))
        .py(px(6.0))
        .rounded(px(5.0))
        .bg(bg)
        .text_color(fg)
        .text_sm()
        .flex()
        .items_center()
        .justify_between()
        .cursor_pointer()
        .hover(|s| s.bg(theme::active().surface_hover))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(icon("file-text", 13.0, fg))
                .child(
                    div().flex().flex_col().child(note.title()).child(
                        div()
                            .text_xs()
                            .child(note.as_path().to_string_lossy().into_owned()),
                    ),
                ),
        )
        .when(selected, |el| {
            el.child(crate::app::components::badge(
                "selected",
                theme::active().accent_fg,
                theme::active().accent_soft,
            ))
        })
        .into_any_element()
}

/// Simple fuzzy match: filter characters must appear in order in the target.
pub(crate) fn fuzzy_match(filter: &str, target: &str) -> bool {
    if filter.is_empty() {
        return true;
    }
    let filter = filter.to_lowercase();
    let target = target.to_lowercase();
    let mut ti = target.chars();
    for fc in filter.chars() {
        match ti.find(|tc| *tc == fc) {
            Some(_) => {}
            None => return false,
        }
    }
    true
}

const MAX_RESULTS: usize = 50;

fn matching_notes(notes: &[NoteId], filter: &str) -> Vec<NoteId> {
    notes
        .iter()
        .filter(|note| fuzzy_match(filter, &note.as_path().to_string_lossy()))
        .take(MAX_RESULTS)
        .cloned()
        .collect()
}

pub(crate) fn next_selection(current: usize, count: usize, down: bool) -> usize {
    if down {
        current.saturating_add(1).min(count.saturating_sub(1))
    } else {
        current.saturating_sub(1).min(count.saturating_sub(1))
    }
}

impl NodusRoot {
    fn quick_switcher_matches(&self) -> Vec<NoteId> {
        self.runtime
            .as_ref()
            .map(|runtime| matching_notes(runtime.workspace.notes(), &self.quick_switcher_filter))
            .unwrap_or_default()
    }

    /// Open the Quick Switcher modal.
    pub fn open_quick_switcher(
        &mut self,
        _: &crate::app::actions::QuickSwitcher,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.runtime.is_none() {
            self.push_toast(
                crate::app::state::ToastKind::Info,
                "Open a workspace first",
                cx,
            );
            return;
        }

        self.quick_switcher_filter.clear();
        self.quick_switcher_selected = 0;
        self.quick_switcher_scroll.scroll_to_item(0);

        let field = cx.new(|cx| TextField::new("Search notes...", cx));

        let sub = cx.subscribe_in(&field, window, |this, _, event, window, cx| match event {
            TextFieldEvent::Changed(value) => {
                this.quick_switcher_filter = value.clone();
                this.quick_switcher_selected = 0;
                this.quick_switcher_scroll.scroll_to_item(0);
                cx.notify();
            }
            TextFieldEvent::Submit(_) => {
                this.open_selected_quick_switcher_note(window, cx);
            }
            TextFieldEvent::Cancel => {
                this.dismiss_modal(window, cx);
            }
        });

        field.read(cx).focus(window);

        self.modal = Some(crate::app::state::ModalKind::QuickSwitcher);
        self.modal_field = Some(field);
        self.modal_subscription = Some(sub);
        cx.notify();
    }

    /// Open the currently selected note from the quick switcher results.
    fn open_selected_quick_switcher_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let matching = self.quick_switcher_matches();
        if let Some(note) = matching.get(self.quick_switcher_selected).cloned() {
            self.dismiss_modal(window, cx);
            self.quick_switcher_filter.clear();
            self.quick_switcher_selected = 0;
            self.open_note(note.clone(), true, window, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn duplicate_titles_remain_distinct_and_folder_filters_select_the_correct_note() {
        let notes = [
            NoteId::parse("Personal/Plan.md").unwrap(),
            NoteId::parse("Work/Plan.md").unwrap(),
        ];
        assert_eq!(matching_notes(&notes, "plan"), notes);
        assert_eq!(matching_notes(&notes, "work/pl"), vec![notes[1].clone()]);
        assert!(matching_notes(&notes, "absent").is_empty());
    }
    #[test]
    fn selection_stays_within_the_visible_results() {
        assert_eq!(next_selection(0, 2, true), 1);
        assert_eq!(next_selection(1, 2, true), 1);
        assert_eq!(next_selection(1, 2, false), 0);
        assert_eq!(next_selection(0, 0, true), 0);
        let notes: Vec<_> = (0..80)
            .map(|i| NoteId::parse(format!("{i}.md")).unwrap())
            .collect();
        let results = matching_notes(&notes, "");
        assert_eq!(results.len(), 50);
        assert_eq!(next_selection(49, results.len(), true), 49);
    }
}
