//! A quiet resume surface shown only when a workspace has no active document.
use super::*;

impl NodusRoot {
    pub(super) fn render_empty_workspace(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme;
        let recent: Vec<_> = self
            .recent_notes
            .iter()
            .filter(|note| {
                self.runtime
                    .as_ref()
                    .is_some_and(|rt| rt.workspace.notes().contains(note))
            })
            .take(4)
            .cloned()
            .collect();
        let actions = div()
            .flex()
            .flex_wrap()
            .justify_center()
            .gap(px(theme::SPACE_2))
            .child(primary_button("empty-new-note", "New note", t).on_click(
                cx.listener(|this, _, window, cx| this.open_new_note_modal(&NewNote, window, cx)),
            ))
            .child(
                secondary_button("empty-quick-switcher", "Open a note…", t).on_click(cx.listener(
                    |this, _, window, cx| {
                        this.open_quick_switcher(&QuickSwitcher, window, cx);
                    },
                )),
            )
            .when_some(self.empty_template_action(cx), |el, action| {
                el.child(action)
            });

        let content = div()
            .w_full()
            .max_w(px(theme::PICKER_WIDTH))
            .my_auto()
            .flex_shrink_0()
            .p(px(theme::SPACE_6))
            .flex()
            .flex_col()
            .gap(px(theme::SPACE_5))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(theme::SPACE_3))
                    .child(icon("file-text", 24.0, t.muted))
                    .child(
                        div()
                            .text_lg()
                            .font_weight(typography::STRONG)
                            .text_color(t.fg)
                            .child("No note open"),
                    )
                    .child(div().text_sm().text_center().text_color(t.muted).child(
                        if cfg!(target_os = "macos") {
                            "Choose a note in the explorer, or press Cmd+P."
                        } else {
                            "Choose a note in the explorer, or press Ctrl+P."
                        },
                    )),
            )
            .child(actions)
            .when(!recent.is_empty(), |el| {
                el.child(
                    div()
                        .pt(px(theme::SPACE_3))
                        .flex()
                        .flex_col()
                        .gap(px(theme::SPACE_1))
                        .child(
                            div()
                                .px(px(theme::SPACE_3))
                                .pb(px(theme::SPACE_2))
                                .text_xs()
                                .text_color(t.muted)
                                .child("Recent notes"),
                        )
                        .children(recent.into_iter().enumerate().map(|(i, note)| {
                            let title = note.title();
                            let path = note.as_path().to_string_lossy().into_owned();
                            secondary_button(("empty-recent", i), "", t)
                                .w_full()
                                .min_w_0()
                                .justify_start()
                                .gap(px(theme::SPACE_3))
                                .bg(t.bg)
                                .border_color(theme::hsla(0.0, 0.0, 0.0, 0.0))
                                .child(icon("file-text", 16.0, t.muted))
                                .child(
                                    div()
                                        .min_w_0()
                                        .flex_1()
                                        .flex()
                                        .flex_col()
                                        .items_start()
                                        .child(
                                            div()
                                                .w_full()
                                                .line_clamp(1)
                                                .text_ellipsis()
                                                .child(title),
                                        )
                                        .child(
                                            div()
                                                .w_full()
                                                .text_xs()
                                                .text_color(t.muted)
                                                .line_clamp(1)
                                                .text_ellipsis()
                                                .child(path),
                                        ),
                                )
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.open_note(note.clone(), true, window, cx);
                                }))
                        })),
                )
            });
        div()
            .id("empty-workspace")
            .flex_1()
            .min_h_0()
            .min_w_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .items_center()
            .child(content)
            .into_any_element()
    }
}
