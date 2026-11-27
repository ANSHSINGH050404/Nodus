//! Reusable GPUI UI primitives.

use gpui::{AnyElement, Div, Hsla, Stateful, div, prelude::*, px};

use crate::app::{assets::icon, theme};

pub fn icon_button(id: &'static str, icon_name: &str, active: bool) -> Stateful<Div> {
    let fg = if active { theme::ACCENT } else { theme::MUTED };
    let bg = if active {
        theme::ACCENT_SOFT
    } else {
        theme::hsla(0.0, 0.0, 0.0, 0.0)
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
        .hover(|s| s.bg(theme::SURFACE_HOVER))
        .child(icon(icon_name, 14.0, fg))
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
                .bg(theme::SURFACE_2)
                .border_1()
                .border_color(theme::BORDER)
                .flex()
                .items_center()
                .justify_center()
                .child(icon(icon_name, 20.0, theme::ACCENT)),
        )
        .child(
            div()
                .text_base()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(theme::FG)
                .child(title.into()),
        )
        .child(
            div()
                .max_w(px(380.0))
                .text_sm()
                .text_center()
                .text_color(theme::MUTED)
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

pub fn primary_button(id: impl Into<gpui::ElementId>, label: impl Into<String>) -> Stateful<Div> {
    div()
        .id(id)
        .px(px(12.0))
        .py(px(6.0))
        .rounded(px(6.0))
        .bg(theme::ACCENT)
        .text_sm()
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(theme::ACCENT_FG)
        .cursor_pointer()
        .hover(|s| s.opacity(0.9))
        .child(label.into())
}

pub fn secondary_button(id: impl Into<gpui::ElementId>, label: impl Into<String>) -> Stateful<Div> {
    div()
        .id(id)
        .px(px(12.0))
        .py(px(6.0))
        .rounded(px(6.0))
        .bg(theme::SURFACE_2)
        .border_1()
        .border_color(theme::BORDER_STRONG)
        .text_sm()
        .text_color(theme::FG)
        .cursor_pointer()
        .hover(|s| s.bg(theme::SURFACE_HOVER))
        .child(label.into())
}
