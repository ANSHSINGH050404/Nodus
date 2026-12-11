//! Search Panel — full-text search across the workspace (Ctrl+Shift+F).
//!
//! Uses the workspace's SearchIndex to find notes matching the query,
//! ranked by title relevance and body frequency.

use gpui::{AnyElement, Context, HighlightStyle, StyledText, Window, div, prelude::*, px};

use crate::app::theme;
use crate::app::{NodusRoot, TextFieldEvent, assets::icon, text_field::TextField};
use crate::search::SearchHit;

/// Render the Search Panel modal content.
pub fn render_search_panel(root: &NodusRoot, cx: &mut Context<NodusRoot>) -> AnyElement {
    let query = &root.search_query;
    let selected = root
        .search_selected
        .min(root.search_results.len().saturating_sub(1));

    let is_empty = root.search_results.is_empty();

    div()
        .id("workspace-search")
        .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, _, cx| {
            let count = this.search_results.len();
            match event.keystroke.key.as_str() {
                "down" if count > 0 => {
                    this.search_selected = (this.search_selected + 1).min(count - 1);
                }
                "up" if count > 0 => {
                    this.search_selected = this.search_selected.saturating_sub(1);
                }
                "pageup" => this.search_selected = this.search_selected.saturating_sub(8),
                "pagedown" => {
                    this.search_selected = this
                        .search_selected
                        .saturating_add(8)
                        .min(count.saturating_sub(1))
                }
                _ => return,
            }
            this.search_scroll.scroll_to_item(this.search_selected);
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
            div().flex().flex_wrap().gap(px(6.0)).children(
                [
                    ("filter-title", "Title", "title:"),
                    ("filter-folder", "Folder", "path:"),
                    ("filter-tag", "Tag", "tag:"),
                    ("filter-clear", "Clear", ""),
                ]
                .into_iter()
                .map(|(id, label, operator)| {
                    let active = !operator.is_empty() && root.search_query.contains(operator);
                    filter_chip(id, label, active, root.theme).on_click(cx.listener(
                        move |this, _, window, cx| {
                            let query = if operator.is_empty() {
                                String::new()
                            } else {
                                format!(
                                    "{}{}{}",
                                    this.search_query,
                                    if this.search_query.is_empty() {
                                        ""
                                    } else {
                                        " "
                                    },
                                    operator
                                )
                            };
                            if let Some(field) = &this.modal_field {
                                field.update(cx, |field, cx| {
                                    field.set_text(query.clone(), false, cx);
                                    cx.emit(TextFieldEvent::Changed(query));
                                });
                                field.read(cx).focus(window);
                            }
                        },
                    ))
                }),
            ),
        )
        .child(
            div()
                .id("workspace-search-results")
                .overflow_y_scroll()
                .track_scroll(&root.search_scroll)
                .flex()
                .flex_col()
                .gap(px(2.0))
                .max_h(px(320.0))
                .when(!is_empty, |el| {
                    el.children(
                        root.search_results
                            .iter()
                            .enumerate()
                            .map(|(i, hit)| render_search_row(hit, i, i == selected, cx)),
                    )
                })
                .when(is_empty, |el| {
                    el.child(
                        div()
                            .py(px(8.0))
                            .text_xs()
                            .text_color(theme::active().muted)
                            .text_center()
                            .child(if query.is_empty() {
                                "Type to search notes"
                            } else if root.search_pending {
                                "Searching…"
                            } else {
                                "No matching notes"
                            }),
                    )
                }),
        )
        .child(
            div().text_xs().text_color(theme::active().muted).child(
                "Use \"exact phrases\", title:meeting, path:projects/, tag:work or -exclude",
            ),
        )
        .child(
            div()
                .text_xs()
                .text_color(theme::active().muted)
                .child(format!(
                    "{} result{} · ↑↓ navigate · ⏎ open · Esc close",
                    root.search_results.len(),
                    if root.search_results.len() == 1 {
                        ""
                    } else {
                        "s"
                    }
                )),
        )
        .into_any_element()
}

/// Compact operator chip for the search panel (Title / Folder / Tag / Clear).
/// Quiet at rest, accent-tinted while its operator is present in the query.
fn filter_chip(
    id: &'static str,
    label: &'static str,
    active: bool,
    theme: theme::Theme,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .px(px(8.0))
        .py(px(3.0))
        .rounded(px(4.0))
        .border_1()
        .border_color(if active {
            theme.accent_dim
        } else {
            theme.border
        })
        .bg(if active {
            theme.accent_soft
        } else {
            theme::hsla(0.0, 0.0, 0.0, 0.0)
        })
        .text_xs()
        .text_color(if active { theme.accent } else { theme.muted })
        .cursor_pointer()
        .hover(|s| s.bg(theme.surface_hover))
        .child(label)
}

/// Render a single search result row.
fn render_search_row(
    hit: &SearchHit,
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

    div()
        .id(("search-result", index))
        .on_mouse_move(cx.listener(move |this, _, _, cx| {
            if this.search_selected != index {
                this.search_selected = index;
                cx.notify();
            }
        }))
        .on_click(cx.listener(move |this, _, window, cx| {
            this.search_selected = index;
            this.open_selected_search_result(window, cx);
        }))
        .px(px(10.0))
        .py(px(6.0))
        .rounded(px(5.0))
        .bg(bg)
        .text_color(fg)
        .text_sm()
        .flex()
        .flex_col()
        .gap(px(2.0))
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
                    div()
                        .text_sm()
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(fg)
                        .child(hit.title.clone()),
                ),
        )
        .when(!hit.snippet.is_empty(), |el| {
            el.child(div().text_xs().text_color(theme::active().muted).child(
                StyledText::new(hit.snippet.clone()).with_highlights(
                    (!hit.match_range.is_empty()).then_some((
                        hit.match_range.clone(),
                        HighlightStyle {
                            background_color: Some(theme::active().match_bg),
                            ..Default::default()
                        },
                    )),
                ),
            ))
        })
        .child(
            div()
                .text_xs()
                .text_color(theme::active().dim)
                .child(hit.note.as_path().display().to_string()),
        )
        .into_any_element()
}

impl NodusRoot {
    /// Open the Search Panel modal.
    pub fn open_search_panel(
        &mut self,
        _: &crate::app::actions::FindInWorkspace,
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

        self.search_query.clear();
        self.search_pending = false;
        self.search_results.clear();
        self.search_selected = 0;
        self.search_request_id += 1;
        self.search_scroll = gpui::ScrollHandle::new();

        let field = cx.new(|cx| TextField::new("Search notes...", cx));

        let sub = cx.subscribe_in(&field, window, |this, _, event, window, cx| match event {
            TextFieldEvent::Changed(value) => {
                this.search_query = value.clone();
                this.search_results.clear();
                this.search_selected = 0;
                this.search_pending = !value.trim().is_empty();

                this.search_request_id += 1;
                let request_id = this.search_request_id;
                let query = value.clone();
                // Debounce: only run the search after a short pause so rapid
                // typing does not trigger a full scan per keystroke.
                cx.spawn(async move |weak, cx| {
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(120))
                        .await;
                    let _ = weak.update(cx, |this, cx| {
                        if this.search_request_id != request_id
                            || !matches!(
                                this.modal,
                                Some(crate::app::state::ModalKind::SearchPanel)
                            )
                        {
                            return; // superseded by a newer keystroke
                        }
                        let Some(runtime) = &this.runtime else {
                            this.search_pending = false;
                            cx.notify();
                            return;
                        };
                        let mut snapshot = runtime.index.clone();
                        let revision = runtime.index.links_revision();
                        let workspace = runtime.workspace.root().to_path_buf();
                        cx.spawn(async move |weak, cx| {
                            let hits = cx
                                .background_executor()
                                .spawn(async move { snapshot.search(&query, 50) })
                                .await;
                            let _ = weak.update(cx, |this, cx| {
                                if this.search_request_id != request_id
                                    || !matches!(
                                        this.modal,
                                        Some(crate::app::state::ModalKind::SearchPanel)
                                    )
                                {
                                    return;
                                }
                                if this.runtime.as_ref().is_none_or(|runtime| {
                                    runtime.workspace.root() != workspace
                                        || runtime.index.links_revision() != revision
                                }) {
                                    this.search_pending = false;
                                    this.search_results.clear();
                                    cx.notify();
                                    return;
                                }
                                this.search_results = hits;
                                this.search_selected = 0;
                                this.search_scroll.scroll_to_item(0);
                                this.search_pending = false;
                                cx.notify();
                            });
                        })
                        .detach();
                    });
                })
                .detach();

                cx.notify();
            }
            TextFieldEvent::Submit(_) => {
                this.open_selected_search_result(window, cx);
            }
            TextFieldEvent::Cancel => {
                this.dismiss_modal(window, cx);
            }
        });

        field.read(cx).focus(window);

        self.modal = Some(crate::app::state::ModalKind::SearchPanel);
        self.modal_field = Some(field);
        self.modal_subscription = Some(sub);
        cx.notify();
    }

    /// Open the currently selected search result.
    fn open_selected_search_result(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(hit) = self.search_results.get(self.search_selected).cloned() {
            self.dismiss_modal(window, cx);
            self.search_query.clear();
            self.search_results.clear();
            self.search_selected = 0;
            self.graph_open = false;
            self.open_note(hit.note, true, window, cx);
        }
    }
}
