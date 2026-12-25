//! Reading-mode note context, using the already parsed document and link index.
use super::{NodusRoot, assets::icon, components::secondary_button, state::NoteTab, theme};
use crate::markdown::reading::Block;
use gpui::{Context, div, prelude::*, px};

impl NodusRoot {
    pub(super) fn render_note_context(
        &self,
        tab: &NoteTab,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let t = self.theme;
        let document = self.note_reading_document(tab, cx);
        let current = tab.reading_scroll.top_item();
        let active = document
            .blocks
            .iter()
            .enumerate()
            .take(current + 1)
            .filter(|(_, block)| matches!(block, Block::Heading { level, .. } if *level > 1))
            .map(|(index, _)| index)
            .next_back();
        let headings = document
            .blocks
            .iter()
            .enumerate()
            .filter_map(|(index, block)| {
                if let Block::Heading { level, content } = block {
                    if *level == 1 {
                        return None;
                    }
                    Some((
                        index,
                        *level,
                        content
                            .iter()
                            .map(|span| span.text.as_str())
                            .collect::<String>(),
                    ))
                } else {
                    None
                }
            })
            .take(96)
            .collect::<Vec<_>>();
        let active = active.or_else(|| headings.first().map(|(index, _, _)| *index));
        let more_headings = document.truncated || headings.len() == 96;
        let no_headings = headings.is_empty();
        let note = tab.note.clone();
        let backlinks = self
            .runtime
            .as_ref()
            .map(|rt| rt.index.links().backlinks(&note))
            .unwrap_or_default();
        div()
            .id("note-context")
            .w(px(theme::INSPECTOR_WIDTH))
            .h_full()
            .flex_shrink_0()
            .border_l_1()
            .border_color(t.border)
            .bg(t.shell)
            .p(px(theme::SPACE_4))
            .flex()
            .flex_col()
            .gap(px(theme::SPACE_3))
            .child(div().text_xs().text_color(t.muted).child("Note context"))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(theme::SPACE_2))
                    .child(icon("list", 14.0, t.muted))
                    .child("Outline"),
            )
            .child(
                div()
                    .id("context-headings")
                    .max_h(px(theme::CONTEXT_OUTLINE_MAX_HEIGHT))
                    .min_h_0()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(px(theme::SPACE_1))
                    .children(headings.into_iter().map(|(index, level, title)| {
                        let note = note.clone();
                        secondary_button(("context-heading", index), title, t)
                            .justify_start()
                            .bg(t.shell)
                            .border_color(theme::hsla(0.0, 0.0, 0.0, 0.0))
                            .min_w_0()
                            .overflow_hidden()
                            .pl(px(theme::SPACE_2
                                + f32::from(level.saturating_sub(1)) * theme::SPACE_1))
                            .when(active == Some(index), |el| {
                                el.bg(t.accent_soft).text_color(t.accent)
                            })
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if this.active_note() != Some(&note) {
                                    this.open_note(note.clone(), true, window, cx);
                                    if this.active_note() != Some(&note) {
                                        return;
                                    }
                                }
                                if let Some(tab) =
                                    this.active_tab_item_mut().and_then(|item| item.note_mut())
                                {
                                    tab.reading_scroll.scroll_to_top_of_item(index);
                                }
                                this.focus_active_editor(window, cx);
                                cx.notify();
                            }))
                    }))
                    .when(no_headings, |el| {
                        el.child(
                            div()
                                .text_sm()
                                .text_color(t.muted)
                                .child("No section headings"),
                        )
                    })
                    .when(more_headings, |el| {
                        el.child(
                            secondary_button("context-all-headings", "All headings…", t).on_click(
                                cx.listener(|this, _, window, cx| this.show_outline(window, cx)),
                            ),
                        )
                    }),
            )
            .child(div().h(px(1.0)).bg(t.border))
            .child(
                div()
                    .flex()
                    .gap(px(theme::SPACE_2))
                    .items_center()
                    .child(icon("link", 14.0, t.muted))
                    .child(format!("Backlinks  {}", backlinks.len())),
            )
            .children(
                backlinks
                    .iter()
                    .take(4)
                    .enumerate()
                    .map(|(index, backlink)| {
                        let source = backlink.source.clone();
                        secondary_button(("context-backlink", index), source.title(), t)
                            .justify_start()
                            .bg(t.shell)
                            .border_color(theme::hsla(0.0, 0.0, 0.0, 0.0))
                            .overflow_hidden()
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.open_note(source.clone(), false, window, cx)
                            }))
                    }),
            )
            .child(
                secondary_button("context-discover", "Discover mentions", t).on_click(cx.listener(
                    move |this, _, window, cx| this.show_link_discovery(note.clone(), window, cx),
                )),
            )
    }
}
