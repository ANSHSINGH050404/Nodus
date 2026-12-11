//! Quick Switcher — fuzzy file finder opened with Ctrl+P.
//!
//! Lists every note in the workspace, filters by substring/fuzzy match as you
//! type, and opens the highlighted note on Enter.

use gpui::{AnyElement, Context, Window, div, prelude::*, px};

use crate::app::theme;
use crate::app::{NodusRoot, TextFieldEvent, assets::icon, text_field::TextField};
use crate::notes::NoteId;

/// Whether the switcher should offer "Create note" for the current filter:
/// the text must be a valid note title and no existing note may already
/// carry that exact title (creation would only mint a duplicate).
fn offers_create(root: &NodusRoot, matching: &[NoteId]) -> bool {
    let title = root.quick_switcher_filter.trim();
    !title.is_empty()
        && crate::notes::is_safe_file_name(title.trim_end_matches(".md"))
        && !matching
            .iter()
            .any(|note| note.title().eq_ignore_ascii_case(title))
}

/// Render the Quick Switcher modal content.
pub fn render_quick_switcher(root: &NodusRoot, cx: &mut Context<NodusRoot>) -> AnyElement {
    let matching = root.quick_switcher_matches();
    let create_row = offers_create(root, &matching);
    let total = matching.len() + usize::from(create_row);
    let selected = root.quick_switcher_selected.min(total.saturating_sub(1));

    let is_empty = matching.is_empty() && !create_row;

    div()
        .id("quick-switcher")
        .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, _, cx| {
            let matches = this.quick_switcher_matches();
            let count = matches.len() + usize::from(offers_create(this, &matches));
            match event.keystroke.key.as_str() {
                "down" => {
                    this.quick_switcher_selected =
                        next_selection(this.quick_switcher_selected, count, true)
                }
                "up" => {
                    this.quick_switcher_selected =
                        next_selection(this.quick_switcher_selected, count, false)
                }
                "pageup" => {
                    this.quick_switcher_selected = this.quick_switcher_selected.saturating_sub(8)
                }
                "pagedown" => {
                    this.quick_switcher_selected = this
                        .quick_switcher_selected
                        .saturating_add(8)
                        .min(count.saturating_sub(1))
                }
                _ => return,
            }
            this.quick_switcher_scroll
                .scroll_to_item(this.quick_switcher_selected);
            cx.stop_propagation();
            cx.notify();
        }))
        .w(px(theme::PICKER_WIDTH))
        .p(px(theme::PANEL_PADDING))
        .rounded(px(theme::PANEL_RADIUS))
        .bg(theme::active().overlay)
        .border_1()
        .border_color(theme::active().border_strong)
        .shadow_lg()
        .flex()
        .flex_col()
        .gap(px(theme::SPACE_2))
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
                    .when(create_row, |el| {
                        el.child(render_create_row(
                            root.quick_switcher_filter.trim(),
                            matching.len(),
                            selected == matching.len(),
                            cx,
                        ))
                    })
                })
                .when(is_empty, |el| {
                    el.child(
                        div()
                            .py(px(8.0))
                            .text_xs()
                            .text_color(theme::active().muted)
                            .text_center()
                            .child("No matching notes. Keep typing or press Esc."),
                    )
                }),
        )
        .child(
            div()
                .text_xs()
                .text_color(theme::active().muted)
                .child(format!(
                    "{} note{} · ↑↓ navigate · ⏎ open{} · Esc close",
                    matching.len(),
                    if matching.len() == 1 { "" } else { "s" },
                    if create_row { " or create" } else { "" }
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
    let fg = theme::active().fg;
    let bg = if selected {
        theme::active().accent_soft
    } else {
        theme::hsla(0.0, 0.0, 0.0, 0.0)
    };

    let clicked = note.clone();
    div()
        .id(("quick-switcher-result", index))
        .on_mouse_move(cx.listener(move |this, _, _, cx| {
            if this.quick_switcher_selected != index {
                this.quick_switcher_selected = index;
                cx.notify();
            }
        }))
        .on_click(cx.listener(move |this, _, window, cx| {
            this.dismiss_modal(window, cx);
            this.graph_open = false;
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
        .hover(|s| {
            s.bg(if selected {
                theme::active().accent_soft
            } else {
                theme::active().surface_hover
            })
        })
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(icon(
                    "file-text",
                    13.0,
                    if selected {
                        theme::active().accent
                    } else {
                        theme::active().muted
                    },
                ))
                .child(
                    div().flex().flex_col().child(note.title()).child(
                        div()
                            .text_xs()
                            .text_color(theme::active().muted)
                            .child(note.as_path().to_string_lossy().into_owned()),
                    ),
                ),
        )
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

/// Render the trailing "Create note" row offered for a non-matching filter.
fn render_create_row(
    title: &str,
    index: usize,
    selected: bool,
    cx: &mut Context<NodusRoot>,
) -> AnyElement {
    let bg = if selected {
        theme::active().accent_soft
    } else {
        theme::hsla(0.0, 0.0, 0.0, 0.0)
    };
    div()
        .id(("quick-switcher-result", index))
        .on_mouse_move(cx.listener(move |this, _, _, cx| {
            if this.quick_switcher_selected != index {
                this.quick_switcher_selected = index;
                cx.notify();
            }
        }))
        .on_click(cx.listener(move |this, _, window, cx| {
            this.create_note_from_switcher(window, cx);
        }))
        .px(px(10.0))
        .py(px(6.0))
        .rounded(px(5.0))
        .bg(bg)
        .text_sm()
        .flex()
        .items_center()
        .gap(px(8.0))
        .cursor_pointer()
        .hover(|s| {
            s.bg(if selected {
                theme::active().accent_soft
            } else {
                theme::active().surface_hover
            })
        })
        .child(icon(
            "plus",
            13.0,
            if selected {
                theme::active().accent
            } else {
                theme::active().muted
            },
        ))
        .child(
            div()
                .flex()
                .flex_col()
                .child(format!("Create note \u{201c}{title}\u{201d}"))
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::active().muted)
                        .child("In the workspace root"),
                ),
        )
        .into_any_element()
}

const MAX_RESULTS: usize = 50;

/// Rank a note for a filter. Exact and prefix title matches outrank path
/// matches, which outrank scattered subsequence matches. Returns `None`
/// when the filter is not a fuzzy subsequence of the path at all.
fn note_match_score(filter: &str, path: &str) -> Option<i32> {
    if filter.is_empty() {
        return Some(0);
    }
    if !fuzzy_match(filter, path) {
        return None;
    }
    let needle = filter.to_lowercase();
    let lowered = path.to_lowercase();
    let title = lowered
        .rsplit('/')
        .next()
        .unwrap_or(&lowered)
        .trim_end_matches(".md")
        .trim_end_matches(".markdown");
    let mut score = 0;
    if title == needle {
        score += 1000;
    } else if title.starts_with(&needle) {
        score += 600;
    } else if title.contains(&needle) {
        score += 400;
    }
    if lowered.contains(&needle) {
        score += 200;
    }
    // Reward the longest contiguous run so "work/pl" beats a scattered hit.
    let mut best = 0;
    let haystack: Vec<char> = lowered.chars().collect();
    let needle_chars: Vec<char> = needle.chars().collect();
    for start in 0..haystack.len() {
        let mut run = 0;
        while start + run < haystack.len()
            && run < needle_chars.len()
            && haystack[start + run] == needle_chars[run]
        {
            run += 1;
        }
        best = best.max(run);
    }
    score += (best as i32) * 10;
    Some(score)
}

fn matching_notes(notes: &[NoteId], filter: &str) -> Vec<NoteId> {
    let mut scored: Vec<(i32, usize, NoteId)> = notes
        .iter()
        .enumerate()
        .filter_map(|(order, note)| {
            note_match_score(filter, &note.as_path().to_string_lossy())
                .map(|score| (score, order, note.clone()))
        })
        .collect();
    // Stable descending sort by score; ties keep workspace order.
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    scored
        .into_iter()
        .take(MAX_RESULTS)
        .map(|(_, _, note)| note)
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

    /// Open the currently selected note from the quick switcher results,
    /// or create a note when the trailing create row is selected.
    fn open_selected_quick_switcher_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let matching = self.quick_switcher_matches();
        if self.quick_switcher_selected >= matching.len() && offers_create(self, &matching) {
            self.create_note_from_switcher(window, cx);
            return;
        }
        if let Some(note) = matching.get(self.quick_switcher_selected).cloned() {
            self.dismiss_modal(window, cx);
            self.quick_switcher_filter.clear();
            self.quick_switcher_selected = 0;
            self.graph_open = false;
            self.open_note(note.clone(), true, window, cx);
        }
    }

    /// Create a note named by the current filter in the workspace root,
    /// mirroring the New Note modal flow (refresh, index, open, focus).
    pub(crate) fn create_note_from_switcher(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let title = self.quick_switcher_filter.trim().to_string();
        if title.is_empty() {
            return;
        }
        let Some(runtime) = &mut self.runtime else {
            return;
        };
        let root = runtime.workspace.root().to_path_buf();
        match crate::workspace::create_note(&root, std::path::Path::new(""), &title) {
            Ok(note_id) => {
                match runtime.workspace.refresh() {
                    Ok(ws) => runtime.workspace = ws,
                    Err(err) => {
                        self.push_toast(crate::app::state::ToastKind::Error, err.to_string(), cx);
                        return;
                    }
                }
                runtime.index.add(note_id.clone(), "");
                runtime.developer.update_note(note_id.clone(), "");
                self.dismiss_modal(window, cx);
                self.quick_switcher_filter.clear();
                self.quick_switcher_selected = 0;
                self.reading_scroll.scroll_to_item(0);
                self.open_note_internal(note_id, false, true, cx);
                self.focus_active_editor(window, cx);
                self.save_session_state(cx);
                self.push_toast(crate::app::state::ToastKind::Success, "Note created", cx);
            }
            Err(err) => self.push_toast(
                crate::app::state::ToastKind::Error,
                format!("Could not create note: {err}"),
                cx,
            ),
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
    #[test]
    fn exact_title_matches_rank_above_path_and_subsequence_matches() {
        let notes = [
            NoteId::parse("Archive/Planning.md").unwrap(),
            NoteId::parse("Work/Plan.md").unwrap(),
            NoteId::parse("Projects/Launch Plan Review.md").unwrap(),
        ];
        let ranked = matching_notes(&notes, "plan");
        assert_eq!(ranked[0], notes[1], "exact title wins: {ranked:?}");
        assert!(
            note_match_score("plan", "Work/Plan.md")
                > note_match_score("plan", "Archive/Planning.md")
        );
        assert!(note_match_score("plan", "Work/Plan.md").is_some());
        assert!(note_match_score("zzq", "Work/Plan.md").is_none());
        let scattered = note_match_score("wkpn", "Work/Plan.md").unwrap();
        let contiguous = note_match_score("work/pl", "Work/Plan.md").unwrap();
        assert!(contiguous > scattered);
    }
}
