//! Appearance controls and temporary, window-wide theme previews.

use super::*;
use crate::themes::{self, ColorScheme, ThemeEntry};

impl NodusRoot {
    pub(super) fn displayed_theme_id(&self) -> &str {
        if let Some(ModalKind::ThemePicker {
            results, selected, ..
        }) = &self.modal
        {
            if let Some(entry) = results.get(*selected) {
                return &entry.id;
            }
        }
        &self.preferences.theme_id
    }

    pub(super) fn render_theme_controls(&self, cx: &mut Context<Self>) -> gpui::Div {
        let t = self.theme;
        let current = themes::find(&self.preferences.theme_id).expect("normalized theme");
        let fixed = current.fixed_scheme();
        let scheme = fixed.unwrap_or(self.preferences.color_scheme);
        let contrast = self.preferences.increase_contrast;

        let mut schemes = div().flex().gap(px(4.0));
        for (label, choice) in [
            ("System", ColorScheme::System),
            ("Light", ColorScheme::Light),
            ("Dark", ColorScheme::Dark),
        ] {
            let active = scheme == choice;
            schemes = schemes.child(
                div()
                    .id(label)
                    .flex_1()
                    .h(px(30.0))
                    .rounded(px(5.0))
                    .border_1()
                    .border_color(if active { t.accent } else { t.border })
                    .bg(if active { t.accent_soft } else { t.surface_2 })
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(5.0))
                    .text_sm()
                    .text_color(if active { t.fg } else { t.muted })
                    .when(active, |el| el.child(icon("check", 12.0, t.accent)))
                    .child(label)
                    .when(fixed.is_none(), |el| {
                        el.tab_index(0)
                            .key_context("NodusControl")
                            .cursor_pointer()
                            .focus(|s| s.border_2().border_color(t.focus))
                            .hover(|s| s.bg(t.surface_hover))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let mut prefs = this.preferences.clone();
                                prefs.color_scheme = choice;
                                this.apply_preferences(prefs, cx);
                            }))
                    })
                    .when(fixed.is_some() && !active, |el| el.opacity(0.55)),
            );
        }

        div()
            .px(px(12.0))
            .py(px(10.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .text_sm()
            .text_color(t.fg)
            .child("Theme")
            .child(
                div()
                    .id("choose-theme")
                    .tab_index(0)
                    .key_context("NodusControl")
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .h(px(34.0))
                    .px(px(9.0))
                    .rounded(px(6.0))
                    .bg(t.surface_2)
                    .border_1()
                    .border_color(t.border_strong)
                    .focus(|s| s.border_2().border_color(t.focus))
                    .cursor_pointer()
                    .hover(|s| s.bg(t.surface_hover))
                    .child(swatches(t))
                    .child(div().flex_1().truncate().child(current.name.clone()))
                    .child(icon("chevron-down", 14.0, t.muted))
                    .on_click(
                        cx.listener(|this, _, window, cx| this.open_theme_picker(window, cx)),
                    ),
            )
            .child(if fixed.is_some() {
                "Color scheme · Fixed by Classic theme"
            } else {
                "Color scheme"
            })
            .child(schemes)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child("Increase contrast")
                    .child(
                        secondary_button(
                            "increase-contrast",
                            if contrast { "On" } else { "Off" },
                            t,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let mut prefs = this.preferences.clone();
                            prefs.increase_contrast = !contrast;
                            this.apply_preferences(prefs, cx);
                        })),
                    ),
            )
    }

    fn open_theme_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let field = cx.new(|cx| TextField::new("Search themes or collections…", cx));
        let sub = cx.subscribe_in(&field, window, |this, _, event, window, cx| match event {
            TextFieldEvent::Changed(value) => {
                if let Some(ModalKind::ThemePicker {
                    results,
                    selected,
                    scroll,
                }) = &mut this.modal
                {
                    *results = themes::matching(value);
                    *selected = 0;
                    scroll.scroll_to_item(0);
                    cx.notify();
                }
            }
            TextFieldEvent::Submit(_) => {
                if let Some(ModalKind::ThemePicker {
                    results, selected, ..
                }) = &this.modal
                {
                    if let Some(entry) = results.get(*selected) {
                        this.choose_theme(entry, window, cx);
                    }
                }
            }
            TextFieldEvent::Cancel => this.return_to_appearance(window, cx),
        });
        field.read(cx).focus(window);
        let results = themes::matching("");
        let selected = results
            .iter()
            .position(|t| t.id == self.preferences.theme_id)
            .unwrap_or(0);
        let scroll = gpui::ScrollHandle::new();
        scroll.scroll_to_item(selected);
        self.modal = Some(ModalKind::ThemePicker {
            results,
            selected,
            scroll,
        });
        self.modal_field = Some(field);
        self.modal_subscription = Some(sub);
        cx.notify();
    }

    fn choose_theme(&mut self, entry: &ThemeEntry, window: &mut Window, cx: &mut Context<Self>) {
        let mut prefs = self.preferences.clone();
        prefs.theme_id = entry.id.clone();
        if self.apply_preferences(prefs, cx) {
            self.return_to_appearance(window, cx);
        }
    }

    fn return_to_appearance(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.modal_subscription = None;
        self.modal_field = None;
        self.modal = Some(ModalKind::Settings);
        window.focus(&self.modal_focus);
        cx.notify();
    }

    pub(super) fn step_theme_preview(&mut self, down: bool, cx: &mut Context<Self>) {
        if let Some(ModalKind::ThemePicker {
            results,
            selected,
            scroll,
        }) = &mut self.modal
        {
            *selected = quick_switcher::next_selection(*selected, results.len(), down);
            scroll.scroll_to_item(*selected);
            cx.notify();
        }
    }

    pub(super) fn render_theme_picker(
        &self,
        results: &[&'static ThemeEntry],
        selected: usize,
        scroll: gpui::ScrollHandle,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme;
        let rows = results.iter().enumerate().map(|(index, &entry)| {
            let candidate = theme::resolve(&entry.id, &self.preferences, self.system_is_light);
            let saved = self.preferences.theme_id == entry.id;
            let fixed_scheme = match entry.fixed_scheme() {
                Some(ColorScheme::Light) => Some("Fixed · Light"),
                Some(_) => Some("Fixed · Dark"),
                None => None,
            };
            div()
                .id(("theme-row", index))
                .flex_shrink_0()
                .h(px(32.0))
                .px(px(8.0))
                .rounded(px(6.0))
                .flex()
                .items_center()
                .gap(px(10.0))
                .cursor_pointer()
                .when(index == selected, |el| {
                    el.bg(t.accent_soft).border_1().border_color(t.focus)
                })
                .child(swatches(candidate))
                .child(
                    div()
                        .text_sm()
                        .text_color(t.fg)
                        .flex_1()
                        .truncate()
                        .child(entry.name.clone()),
                )
                .when(saved, |el| el.child(icon("check", 14.0, t.accent)))
                .when_some(fixed_scheme, |el, label| {
                    el.child(div().text_xs().text_color(t.muted).child(label))
                })
                .on_mouse_move(cx.listener(move |this, _, _, cx| {
                    if let Some(ModalKind::ThemePicker { selected, .. }) = &mut this.modal {
                        if *selected != index {
                            *selected = index;
                            cx.notify();
                        }
                    }
                }))
                .on_click(
                    cx.listener(move |this, _, window, cx| this.choose_theme(entry, window, cx)),
                )
        });
        div()
            .id("theme-picker")
            .w(px(theme::PICKER_WIDTH))
            .p(px(theme::PANEL_PADDING))
            .rounded(px(theme::PANEL_RADIUS))
            .bg(t.overlay)
            .border_1()
            .border_color(t.border_strong)
            .shadow_lg()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, _, cx| {
                match event.keystroke.key.as_str() {
                    "up" => this.step_theme_preview(false, cx),
                    "down" => this.step_theme_preview(true, cx),
                    _ => return,
                }
                cx.stop_propagation();
            }))
            .when_some(self.modal_field.clone(), |el, field| el.child(field))
            .child(
                div()
                    .id("theme-results")
                    .track_scroll(&scroll)
                    .overflow_y_scroll()
                    .max_h(px(320.0))
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .children(rows)
                    .when(results.is_empty(), |el| {
                        el.child(div().p_2().text_sm().child("No matching themes"))
                    }),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(t.muted)
                    .child("Theme collections: Rune and Classic"),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(t.muted)
                    .child("↑ ↓ Preview    Enter Apply    Esc Cancel"),
            )
            .into_any_element()
    }
}

fn swatches(t: Theme) -> gpui::Div {
    div()
        .flex()
        .gap(px(3.0))
        .p(px(4.0))
        .rounded(px(4.0))
        .bg(t.bg)
        .border_1()
        .border_color(t.border_strong)
        .children(
            [t.fg, t.accent, t.code_fg, t.wikilink]
                .map(|color| div().size(px(9.0)).rounded(px(2.0)).bg(color)),
        )
}
