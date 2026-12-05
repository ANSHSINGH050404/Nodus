//! Reusable GPUI UI primitives.

use gpui::{AnyElement, Context, Div, Hsla, Render, Stateful, Window, div, prelude::*, px};

use crate::app::{
    assets::icon,
    theme::{Theme, hsla},
};

pub fn icon_button(id: &'static str, icon_name: &str, active: bool, theme: Theme) -> Stateful<Div> {
    let fg = if active { theme.accent } else { theme.muted };
    let bg = if active {
        theme.accent_soft
    } else {
        hsla(0.0, 0.0, 0.0, 0.0)
    };
    div()
        .id(id)
        .w(px(26.0))
        .h(px(26.0))
        .rounded(px(5.0))
        .flex()
        .items_center()
        .justify_center()
        .bg(bg)
        .cursor_pointer()
        .hover(|s| s.bg(theme.surface_hover))
        .child(icon(icon_name, 14.0, fg))
}

pub fn icon_button_with_tooltip(
    id: impl Into<gpui::ElementId>,
    icon_name: &str,
    label: impl Into<String>,
    active: bool,
    theme: Theme,
) -> Stateful<Div> {
    icon_button_with_optional_tooltip(id, icon_name, label, true, active, theme)
}

/// Like [`icon_button_with_tooltip`], but lets callers suppress the tooltip
/// while a popup opened by the button is visible.
pub fn icon_button_with_optional_tooltip(
    id: impl Into<gpui::ElementId>,
    icon_name: &str,
    label: impl Into<String>,
    show_tooltip: bool,
    active: bool,
    theme: Theme,
) -> Stateful<Div> {
    let label = label.into();
    let button = div()
        .id(id)
        .size(px(28.0))
        .rounded(px(5.0))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .when(active, |el| el.bg(theme.surface_2))
        .hover(|s| s.bg(theme.surface_hover))
        .child(icon(
            icon_name,
            16.0,
            if active { theme.fg } else { theme.muted },
        ));
    if show_tooltip {
        button.tooltip(move |_, cx| {
            cx.new(|_| IconTooltip {
                label: label.clone(),
                theme,
            })
            .into()
        })
    } else {
        button
    }
}

struct IconTooltip {
    label: String,
    theme: Theme,
}

impl Render for IconTooltip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(px(9.0))
            .py(px(5.0))
            .rounded(px(5.0))
            .bg(self.theme.overlay)
            .border_1()
            .border_color(self.theme.border_strong)
            .text_sm()
            .text_color(self.theme.fg)
            .child(self.label.clone())
    }
}

pub fn badge(label: impl Into<String>, fg: Hsla, bg: Hsla) -> impl IntoElement {
    div()
        .px(px(6.0))
        .py(px(1.0))
        .rounded(px(4.0))
        .bg(bg)
        .text_xs()
        .text_color(fg)
        .child(label.into())
}

pub fn empty_state(
    icon_name: &str,
    title: impl Into<String>,
    subtitle: impl Into<String>,
    actions: Vec<AnyElement>,
    theme: Theme,
) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(10.0))
        .p(px(24.0))
        .child(
            div()
                .w(px(44.0))
                .h(px(44.0))
                .rounded(px(10.0))
                .bg(theme.surface_2)
                .border_1()
                .border_color(theme.border)
                .flex()
                .items_center()
                .justify_center()
                .child(icon(icon_name, 20.0, theme.accent)),
        )
        .child(
            div()
                .text_base()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(theme.fg)
                .child(title.into()),
        )
        .child(
            div()
                .max_w(px(380.0))
                .text_sm()
                .text_center()
                .text_color(theme.muted)
                .child(subtitle.into()),
        )
        .child(
            div()
                .mt(px(6.0))
                .flex()
                .items_center()
                .gap(px(8.0))
                .children(actions),
        )
}

pub fn primary_button(
    id: impl Into<gpui::ElementId>,
    label: impl Into<String>,
    theme: Theme,
) -> Stateful<Div> {
    div()
        .id(id)
        .px(px(12.0))
        .py(px(6.0))
        .rounded(px(6.0))
        .bg(theme.accent)
        .text_sm()
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(theme.accent_fg)
        .cursor_pointer()
        .hover(|s| s.opacity(0.9))
        .child(label.into())
}

pub fn secondary_button(
    id: impl Into<gpui::ElementId>,
    label: impl Into<String>,
    theme: Theme,
) -> Stateful<Div> {
    div()
        .id(id)
        .px(px(12.0))
        .py(px(6.0))
        .rounded(px(6.0))
        .bg(theme.surface_2)
        .border_1()
        .border_color(theme.border_strong)
        .text_sm()
        .text_color(theme.fg)
        .cursor_pointer()
        .hover(|s| s.bg(theme.surface_hover))
        .child(label.into())
}
