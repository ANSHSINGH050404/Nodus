//! Quick Switcher — fuzzy file finder opened with Ctrl+P.
//!
//! Lists every note in the workspace, filters by substring/fuzzy match as you
//! type, and opens the highlighted note on Enter.

use gpui::{AnyElement, Context, Window, div, prelude::*, px};

use crate::app::theme;
use crate::app::{NodusRoot, TextFieldEvent, assets::icon, text_field::TextField};
use crate::notes::NoteId;

/// Render the Quick Switcher modal content.
pub fn render_quick_switcher(root: &NodusRoot) -> AnyElement {
    let notes: Vec<&NoteId> = root
        .runtime
        .as_ref()
        .map(|rt| rt.workspace.notes().iter().collect())
        .unwrap_or_default();

    let filter = &root.quick_switcher_filter;
    let selected = root
        .quick_switcher_selected
        .min(notes.len().saturating_sub(1));

    // Cap the rendered list so opening the switcher on a large vault does not
    // build thousands of rows. The filter itself still considers every note.
    const MAX_RESULTS: usize = 50;
    let matching: Vec<&NoteId> = notes
        .iter()
        .copied()
        .filter(|note| fuzzy_match(filter, note.title().as_str()))
        .take(MAX_RESULTS)
        .collect();

    let is_empty = matching.is_empty();

    div()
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
                .flex()
                .flex_col()
                .gap(px(2.0))
                .max_h(px(300.0))
                .when(!is_empty, |el| {
                    el.children(
                        matching
                            .iter()
                            .enumerate()
                            .map(|(i, note)| render_quick_switcher_row(note, i, i == selected)),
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
fn render_quick_switcher_row(note: &NoteId, _index: usize, selected: bool) -> AnyElement {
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

    div()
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
                .child(note.title()),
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
fn fuzzy_match(filter: &str, target: &str) -> bool {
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

impl NodusRoot {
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

        let field = cx.new(|cx| TextField::new("Search notes...", cx));

        let sub = cx.subscribe_in(&field, window, |this, _, event, window, cx| match event {
            TextFieldEvent::Changed(value) => {
                this.quick_switcher_filter = value.clone();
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
        let notes: Vec<&NoteId> = self
            .runtime
            .as_ref()
            .map(|rt| rt.workspace.notes().iter().collect())
            .unwrap_or_default();

        let filter = &self.quick_switcher_filter;
        let matching: Vec<&NoteId> = notes
            .iter()
            .copied()
            .filter(|note| fuzzy_match(filter, note.title().as_str()))
            .collect();

        if let Some(note) = matching.get(self.quick_switcher_selected).copied() {
            self.modal = None;
            self.modal_field = None;
            self.modal_subscription = None;
            self.quick_switcher_filter.clear();
            self.quick_switcher_selected = 0;
            self.open_note(note.clone(), true, window, cx);
        }
    }
}
