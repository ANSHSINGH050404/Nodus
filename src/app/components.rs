//! Reusable GPUI UI primitives.

use gpui::{
    AnyElement, Context, Div, Hsla, Render, Stateful, Transformation, Window, div, prelude::*, px,
    radians,
};

use crate::app::{
    assets::icon,
    theme::{self, Theme, hsla},
};

pub fn icon_button(id: &'static str, icon_name: &str, active: bool, theme: Theme) -> Stateful<Div> {
    let fg = if active { theme.accent } else { theme.muted };
    icon_button_with_glyph(
        id,
        icon(icon_name, 14.0, fg).into_any_element(),
        None,
        active,
        theme,
    )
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
    let fg = if active { theme.accent } else { theme.muted };
    icon_button_with_glyph(
        id,
        icon(icon_name, 16.0, fg).into_any_element(),
        show_tooltip.then(|| label.into()),
        active,
        theme,
    )
}

/// Tooltip icon button whose glyph is rotated by `angle` radians. A `None`
/// angle draws the glyph upright. Used for refresh progress.
pub fn icon_button_with_rotating_tooltip(
    id: impl Into<gpui::ElementId>,
    icon_name: &str,
    label: impl Into<String>,
    active: bool,
    angle: Option<f32>,
    theme: Theme,
) -> Stateful<Div> {
    let fg = if active { theme.accent } else { theme.muted };
    let glyph = icon(icon_name, 16.0, fg);
    let glyph = match angle {
        Some(angle) => glyph.with_transformation(Transformation::rotate(radians(angle))),
        None => glyph,
    };
    icon_button_with_glyph(
        id,
        glyph.into_any_element(),
        Some(label.into()),
        active,
        theme,
    )
}

fn icon_button_with_glyph(
    id: impl Into<gpui::ElementId>,
    glyph: AnyElement,
    label: Option<String>,
    active: bool,
    theme: Theme,
) -> Stateful<Div> {
    let button = div()
        .id(id)
        .tab_index(0)
        .key_context("NodusControl")
        .border_1()
        .border_color(hsla(0.0, 0.0, 0.0, 0.0))
        .focus(|style| style.border_color(theme.fg))
        .size(px(theme::CONTROL_HEIGHT))
        .rounded(px(theme::CONTROL_RADIUS))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .when(active, |el| el.bg(theme.accent_soft))
        .hover(|s| s.bg(theme.surface_hover))
        .active(|s| s.bg(theme.surface_2))
        .child(glyph);
    if let Some(label) = label {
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
            .rounded(px(theme::CONTROL_RADIUS))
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
        .gap(px(theme::SPACE_3))
        .p(px(24.0))
        .child(
            div()
                .w(px(44.0))
                .h(px(44.0))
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
                .gap(px(theme::SPACE_2))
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
        .tab_index(0)
        .key_context("NodusControl")
        .border_1()
        .border_color(hsla(0.0, 0.0, 0.0, 0.0))
        .focus(|style| style.border_color(theme.fg))
        .px(px(theme::SPACE_3))
        .min_h(px(theme::CONTROL_HEIGHT))
        .py(px(6.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(theme::CONTROL_RADIUS))
        .bg(theme.button_bg)
        .text_sm()
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(theme.accent_fg)
        .cursor_pointer()
        .hover(|s| s.opacity(0.9))
        .active(|s| s.opacity(0.8))
        .child(label.into())
}

/// Destructive-action button (delete confirmations). Pairs with
/// [`secondary_button`] for the cancel action in the same dialog row.
pub fn danger_button(
    id: impl Into<gpui::ElementId>,
    label: impl Into<String>,
    theme: Theme,
) -> Stateful<Div> {
    div()
        .id(id)
        .tab_index(0)
        .key_context("NodusControl")
        .border_1()
        .border_color(hsla(0.0, 0.0, 0.0, 0.0))
        .focus(|style| style.border_color(theme.fg))
        .px(px(theme::SPACE_3))
        .h(px(theme::CONTROL_HEIGHT))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(theme::CONTROL_RADIUS))
        .bg(theme.danger)
        .text_sm()
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(theme.bg)
        .cursor_pointer()
        .hover(|s| s.opacity(0.9))
        .active(|s| s.opacity(0.8))
        .child(label.into())
}

/// Small keyboard-shortcut hint (e.g. `Ctrl+P`) shown at the trailing edge
/// of picker rows. Uses a quiet bordered chip instead of accent color so
/// selection state stays readable.
pub fn shortcut_hint(label: impl Into<String>, theme: Theme) -> impl IntoElement {
    div()
        .px(px(5.0))
        .py(px(1.0))
        .rounded(px(4.0))
        .border_1()
        .border_color(theme.border)
        .bg(theme.surface_2)
        .text_xs()
        .text_color(theme.muted)
        .flex_shrink_0()
        .child(label.into())
}

/// Tooltip view for arbitrary labels (tab full paths, truncated names).
pub struct LabelTooltip {
    pub label: String,
    pub theme: Theme,
}

impl Render for LabelTooltip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(px(9.0))
            .py(px(5.0))
            .rounded(px(theme::CONTROL_RADIUS))
            .bg(self.theme.overlay)
            .border_1()
            .border_color(self.theme.border_strong)
            .shadow_lg()
            .text_sm()
            .text_color(self.theme.fg)
            .child(self.label.clone())
    }
}

pub fn secondary_button(
    id: impl Into<gpui::ElementId>,
    label: impl Into<String>,
    theme: Theme,
) -> Stateful<Div> {
    div()
        .id(id)
        .tab_index(0)
        .key_context("NodusControl")
        .border_1()
        .border_color(hsla(0.0, 0.0, 0.0, 0.0))
        .focus(|style| style.border_color(theme.fg))
        .px(px(theme::SPACE_3))
        .min_h(px(theme::CONTROL_HEIGHT))
        .py(px(6.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(theme::CONTROL_RADIUS))
        .bg(theme.surface_2)
        .border_1()
        .border_color(theme.border_strong)
        .text_sm()
        .text_color(theme.fg)
        .cursor_pointer()
        .hover(|s| s.bg(theme.surface_hover))
        .active(|s| s.bg(theme.surface_2))
        .child(label.into())
}
