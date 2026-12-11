use super::*;
use crate::preferences::{
    DEFAULT_EDITOR_WIDTH, DEFAULT_LINE_HEIGHT, MAX_EDITOR_WIDTH, MAX_FONT_SIZE, MAX_LINE_HEIGHT,
    MIN_EDITOR_WIDTH, MIN_FONT_SIZE, MIN_LINE_HEIGHT, Preferences,
};

impl NodusRoot {
    /// Open the Settings modal and synchronize the font-size input field.
    pub(super) fn show_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let formatted = format_font_size(self.preferences.font_size);
        self.settings_font_field
            .update(cx, |field, cx| field.set_text(formatted, false, cx));
        self.modal = Some(ModalKind::Settings);
        self.modal_field = None;
        window.focus(&self.focus_handle);
        cx.notify();
    }

    /// Persist validated user preferences and apply theme/font changes across open editors.
    pub(super) fn apply_preferences(
        &mut self,
        preferences: Preferences,
        cx: &mut Context<Self>,
    ) -> bool {
        if let Err(error) = preferences.validate() {
            self.push_toast(ToastKind::Error, error.to_string(), cx);
            return false;
        }
        let result = self
            .persisted
            .lock()
            .map_err(|_| anyhow::anyhow!("Settings lock unavailable"))
            .and_then(|mut state| {
                let previous = state.preferences.clone();
                state.preferences = preferences.clone();
                if let Err(error) = state.save() {
                    state.preferences = previous;
                    return Err(error);
                }
                Ok(())
            });
        if let Err(error) = result {
            self.push_toast(
                ToastKind::Error,
                format!("Could not save preferences: {error}"),
                cx,
            );
            return false;
        }
        self.theme = theme::resolve(&preferences.theme_name, self.system_is_light);
        theme::set_active(self.theme);
        for tab in &self.open_tabs {
            if let Some(editor) = tab.note().and_then(|note| note.editor.as_ref()) {
                editor.update(cx, |editor, cx| {
                    editor.set_font_size(preferences.font_size, cx);
                    editor.set_line_height(preferences.line_height, cx);
                    editor.set_editor_width(preferences.editor_width, cx);
                    cx.notify();
                });
            }
        }
        self.preferences = preferences;
        cx.notify();
        true
    }

    pub(super) fn save_settings_font(&mut self, cx: &mut Context<Self>) {
        let Ok(size) = self
            .settings_font_field
            .read(cx)
            .text()
            .trim()
            .parse::<f32>()
        else {
            self.push_toast(ToastKind::Error, "Enter a font size between 12 and 28", cx);
            return;
        };
        let mut preferences = self.preferences.clone();
        preferences.font_size = size;
        if self.apply_preferences(preferences, cx) {
            let formatted = format_font_size(size);
            self.settings_font_field
                .update(cx, |field, cx| field.set_text(formatted, false, cx));
            self.push_toast(ToastKind::Success, "Editor font size updated", cx);
        }
    }

    fn step_font_size(&mut self, delta: f32, cx: &mut Context<Self>) {
        let next = stepped_font_size(self.preferences.font_size, delta);
        if (next - self.preferences.font_size).abs() <= f32::EPSILON {
            return;
        }
        let mut preferences = self.preferences.clone();
        preferences.font_size = next;
        if self.apply_preferences(preferences, cx) {
            let formatted = format_font_size(self.preferences.font_size);
            self.settings_font_field
                .update(cx, |field, cx| field.set_text(formatted, false, cx));
        }
    }

    fn step_line_height(&mut self, delta: f32, cx: &mut Context<Self>) {
        let next = stepped_line_height(self.preferences.line_height, delta);
        if (next - self.preferences.line_height).abs() <= f32::EPSILON {
            return;
        }
        let mut preferences = self.preferences.clone();
        preferences.line_height = next;
        self.apply_preferences(preferences, cx);
    }

    fn step_editor_width(&mut self, delta: f32, cx: &mut Context<Self>) {
        let next = stepped_editor_width(self.preferences.editor_width, delta);
        if (next - self.preferences.editor_width).abs() <= f32::EPSILON {
            return;
        }
        let mut preferences = self.preferences.clone();
        preferences.editor_width = next;
        self.apply_preferences(preferences, cx);
    }

    /// Render appearance and editor typography.
    fn render_appearance_card(&self, cx: &mut Context<Self>) -> gpui::Div {
        let theme = self.theme;
        let can_dec = self.preferences.font_size > MIN_FONT_SIZE + f32::EPSILON;
        let can_inc = self.preferences.font_size < MAX_FONT_SIZE - f32::EPSILON;
        let can_line_dec = self.preferences.line_height > MIN_LINE_HEIGHT + f32::EPSILON;
        let can_line_inc = self.preferences.line_height < MAX_LINE_HEIGHT - f32::EPSILON;
        let can_width_dec = self.preferences.editor_width > MIN_EDITOR_WIDTH + f32::EPSILON;
        let can_width_inc = self.preferences.editor_width < MAX_EDITOR_WIDTH - f32::EPSILON;

        let mut theme_chips: Vec<AnyElement> = Vec::new();
        let system_selected = self.preferences.theme_name == theme::SYSTEM_THEME;
        theme_chips.push(
            render_theme_chip(0, theme::SYSTEM_THEME, self.theme, system_selected, theme)
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut preferences = this.preferences.clone();
                    preferences.theme_name = theme::SYSTEM_THEME.to_string();
                    this.apply_preferences(preferences, cx);
                }))
                .into_any_element(),
        );
        for (index, (name, candidate)) in theme::ALL_THEMES.iter().enumerate() {
            let selected = self.preferences.theme_name == *name;
            let chosen_name = (*name).to_string();
            theme_chips.push(
                render_theme_chip(index + 1, name, *candidate, selected, theme)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let mut preferences = this.preferences.clone();
                        preferences.theme_name = chosen_name.clone();
                        this.apply_preferences(preferences, cx);
                    }))
                    .into_any_element(),
            );
        }

        settings_card(theme)
            .child(
                div()
                    .px(px(12.0))
                    .py(px(10.0))
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(theme.fg)
                                    .child("Theme"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.muted)
                                    .child("Applied across editor and panels"),
                            ),
                    )
                    .child(div().grid().grid_cols(2).gap(px(6.0)).children(theme_chips)),
            )
            .child(settings_divider(theme))
            .child(
                div()
                    .px(px(12.0))
                    .py(px(10.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(theme.fg)
                                    .child("Editor font size"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.muted)
                                    .child("12–28 px · Source & preview"),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .flex_shrink_0()
                            .child(
                                icon_button_with_tooltip(
                                    "settings-font-dec",
                                    "minus",
                                    "Decrease font size",
                                    false,
                                    theme,
                                )
                                .when(!can_dec, |el| el.opacity(0.45))
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.step_font_size(-1.0, cx);
                                    },
                                )),
                            )
                            .child(div().w(px(58.0)).child(self.settings_font_field.clone()))
                            .child(
                                icon_button_with_tooltip(
                                    "settings-font-inc",
                                    "plus",
                                    "Increase font size",
                                    false,
                                    theme,
                                )
                                .when(!can_inc, |el| el.opacity(0.45))
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.step_font_size(1.0, cx);
                                    },
                                )),
                            )
                            .child(
                                secondary_button("settings-font-save", "Apply", theme).on_click(
                                    cx.listener(|this, _, _, cx| this.save_settings_font(cx)),
                                ),
                            ),
                    ),
            )
            .child(settings_divider(theme))
            .child(
                div()
                    .px(px(12.0))
                    .py(px(10.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(theme.fg)
                                    .child("Line height"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.muted)
                                    .child("Source, Live Preview, and reading text"),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .flex_shrink_0()
                            .child(
                                icon_button_with_tooltip(
                                    "settings-line-dec",
                                    "minus",
                                    "Decrease line height",
                                    false,
                                    theme,
                                )
                                .when(!can_line_dec, |el| el.opacity(0.45))
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.step_line_height(-0.1, cx);
                                    },
                                )),
                            )
                            .child(
                                div()
                                    .w(px(52.0))
                                    .text_sm()
                                    .text_center()
                                    .text_color(theme.fg)
                                    .child(format!("{:.1}×", self.preferences.line_height)),
                            )
                            .child(
                                icon_button_with_tooltip(
                                    "settings-line-inc",
                                    "plus",
                                    "Increase line height",
                                    false,
                                    theme,
                                )
                                .when(!can_line_inc, |el| el.opacity(0.45))
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.step_line_height(0.1, cx);
                                    },
                                )),
                            ),
                    ),
            )
            .child(settings_divider(theme))
            .child(
                div()
                    .px(px(12.0))
                    .py(px(10.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(theme.fg)
                                    .child("Editor width"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.muted)
                                    .child("Centered reading column; 480–1600 px"),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .flex_shrink_0()
                            .child(
                                icon_button_with_tooltip(
                                    "settings-width-dec",
                                    "minus",
                                    "Decrease editor width",
                                    false,
                                    theme,
                                )
                                .when(!can_width_dec, |el| el.opacity(0.45))
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.step_editor_width(-40.0, cx);
                                    },
                                )),
                            )
                            .child(
                                div()
                                    .w(px(64.0))
                                    .text_sm()
                                    .text_center()
                                    .text_color(theme.fg)
                                    .child(format!(
                                        "{} px",
                                        self.preferences.editor_width.round() as i32
                                    )),
                            )
                            .child(
                                icon_button_with_tooltip(
                                    "settings-width-inc",
                                    "plus",
                                    "Increase editor width",
                                    false,
                                    theme,
                                )
                                .when(!can_width_inc, |el| el.opacity(0.45))
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.step_editor_width(40.0, cx);
                                    },
                                )),
                            ),
                    ),
            )
    }

    /// Render daily-note, keyboard, and workspace shortcuts.
    fn render_writing_card(&self, cx: &mut Context<Self>) -> gpui::Div {
        let theme = self.theme;
        let has_workspace = self.runtime.is_some();

        let daily_subtitle: SharedString = if has_workspace {
            format!(
                "Folder '{}' and {{{{date}}}} template",
                self.daily_preferences.folder
            )
            .into()
        } else {
            "Open a workspace to configure".into()
        };

        settings_card(theme)
            .child(settings_action_row(
                "calendar",
                "Daily notes",
                daily_subtitle,
                secondary_button("settings-daily", "Configure", theme)
                    .when(!has_workspace, |el| el.opacity(0.55))
                    .on_click(cx.listener(|this, _, window, cx| {
                        if this.runtime.is_none() {
                            this.push_toast(
                                ToastKind::Info,
                                "Open a workspace to configure daily notes",
                                cx,
                            );
                        } else {
                            this.show_daily_notes(window, cx);
                        }
                    }))
                    .into_any_element(),
                theme,
            ))
            .child(settings_divider(theme))
            .child(settings_action_row(
                "list",
                "Keyboard shortcuts",
                "Navigation, editing, split panes, and more",
                secondary_button("settings-shortcuts", "View", theme)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.show_shortcuts(&ShowShortcuts, window, cx)
                    }))
                    .into_any_element(),
                theme,
            ))
    }

    /// Render recovery, trash, local data, and safety links.
    fn render_recovery_card(&self, cx: &mut Context<Self>) -> gpui::Div {
        let theme = self.theme;
        let has_workspace = self.runtime.is_some();

        let recovery_subtitle: SharedString = if has_workspace {
            "Restore unsaved drafts and deleted notes".into()
        } else {
            "Open a workspace to inspect drafts and trash".into()
        };

        settings_card(theme)
            .child(settings_action_row(
                "trash",
                "Recovery and Trash",
                recovery_subtitle,
                secondary_button("settings-recovery", "Open", theme)
                    .when(!has_workspace, |el| el.opacity(0.55))
                    .on_click(cx.listener(|this, _, window, cx| {
                        if this.runtime.is_none() {
                            this.push_toast(
                                ToastKind::Info,
                                "Open a workspace to inspect Recovery and Trash",
                                cx,
                            );
                        } else {
                            this.show_recovery(window, cx);
                        }
                    }))
                    .into_any_element(),
                theme,
            ))
            .child(settings_divider(theme))
            .child(settings_action_row(
                "folder-open",
                "Recovery storage",
                "Stored outside your workspace folder",
                secondary_button("settings-storage", "Browse", theme)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let result = dirs::data_local_dir()
                            .ok_or_else(|| {
                                anyhow::anyhow!("This system has no local data directory")
                            })
                            .and_then(|path| open_external(&path.join("Nodus")));
                        if let Err(error) = result {
                            this.push_toast(
                                ToastKind::Error,
                                format!("Could not open recovery storage: {error}"),
                                cx,
                            );
                        }
                    }))
                    .into_any_element(),
                theme,
            ))
    }

    /// Render version, update, and product footer.
    fn render_footer(&self, cx: &mut Context<Self>) -> gpui::Div {
        let theme = self.theme;

        let update_note: SharedString = if let Some(info) = &self.update_available {
            format!("· {} available", info.version).into()
        } else if self.checking_update {
            "· Checking for updates…".into()
        } else {
            "· Local-first Markdown".into()
        };

        div()
            .pt(px(2.0))
            .px(px(2.0))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(7.0))
                    .child(icon("nodus-mark", 14.0, theme.accent))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(theme.fg)
                            .child(format!("Nodus {}", env!("CARGO_PKG_VERSION"))),
                    )
                    .child(div().text_xs().text_color(theme.muted).child(update_note)),
            )
            .child(
                secondary_button("settings-update", self.update_label(), theme)
                    .on_click(cx.listener(|this, _, _, cx| this.open_update(cx))),
            )
    }

    /// Header for the Settings modal; stays fixed while the body scrolls.
    fn render_settings_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;

        div()
            .px(px(20.0))
            .pt(px(18.0))
            .pb(px(13.0))
            .flex()
            .items_start()
            .justify_between()
            .gap(px(12.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .child(
                        div()
                            .text_lg()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.fg)
                            .child("Settings"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.muted)
                            .child("Appearance, writing preferences, recovery, and updates"),
                    ),
            )
            .child(
                icon_button("settings-panel-close", "x", false, theme)
                    .on_click(cx.listener(|this, _, window, cx| this.dismiss_modal(window, cx))),
            )
    }

    /// Render the grouped Settings modal covering appearance, writing, recovery, and updates.
    pub(super) fn render_settings(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme;
        let appearance_card = self.render_appearance_card(cx);
        let writing_card = self.render_writing_card(cx);
        let recovery_card = self.render_recovery_card(cx);
        let footer = self.render_footer(cx);
        let header = self.render_settings_header(cx);

        div()
            .id("settings-panel")
            .w(px(760.0))
            .max_h(px(640.0))
            .rounded(px(crate::app::theme::MODAL_RADIUS))
            .bg(theme.overlay)
            .border_1()
            .border_color(theme.border_strong)
            .shadow_lg()
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(header)
            .child(settings_divider(theme))
            .child(
                div()
                    .id("settings-body")
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_y_scroll()
                    .px(px(20.0))
                    .py(px(14.0))
                    .flex()
                    .items_start()
                    .gap(px(14.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .flex()
                            .flex_col()
                            .gap(px(14.0))
                            .child(settings_section("Appearance", appearance_card, theme)),
                    )
                    .child(
                        div()
                            .w(px(288.0))
                            .flex_shrink_0()
                            .flex()
                            .flex_col()
                            .gap(px(14.0))
                            .child(settings_section("Writing & Workspace", writing_card, theme))
                            .child(settings_section("Recovery & Data", recovery_card, theme)),
                    ),
            )
            .child(settings_divider(theme))
            .child(div().px(px(20.0)).py(px(11.0)).child(footer))
            .into_any_element()
    }
}

fn settings_section(title: &'static str, card: impl IntoElement, theme: Theme) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(
            div()
                .px(px(2.0))
                .text_xs()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(theme.muted)
                .child(title),
        )
        .child(card)
}

fn settings_card(theme: Theme) -> gpui::Div {
    div()
        .rounded(px(theme::PANEL_RADIUS))
        .bg(theme.surface)
        .border_1()
        .border_color(theme.border)
        .flex()
        .flex_col()
}

fn settings_divider(theme: Theme) -> gpui::Div {
    div().h(px(1.0)).w_full().bg(theme.border)
}

fn settings_action_row(
    icon_name: &'static str,
    title: &'static str,
    subtitle: impl Into<SharedString>,
    action: AnyElement,
    theme: Theme,
) -> impl IntoElement {
    div()
        .px(px(12.0))
        .py(px(9.0))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(10.0))
                .child(
                    div()
                        .w(px(28.0))
                        .h(px(28.0))
                        .rounded(px(6.0))
                        .bg(theme.surface_2)
                        .border_1()
                        .border_color(theme.border)
                        .flex()
                        .items_center()
                        .justify_center()
                        .flex_shrink_0()
                        .child(icon(icon_name, 14.0, theme.muted)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_sm()
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(theme.fg)
                                .child(title),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.muted)
                                .child(subtitle.into()),
                        ),
                ),
        )
        .child(div().flex_shrink_0().child(action))
}

fn render_theme_chip(
    index: usize,
    name: &'static str,
    candidate: Theme,
    selected: bool,
    theme: Theme,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(("settings-theme", index))
        .w_full()
        .px(px(9.0))
        .py(px(5.0))
        .rounded(px(6.0))
        .border_1()
        .border_color(if selected { theme.accent } else { theme.border })
        .bg(if selected {
            theme.accent_soft
        } else {
            theme.surface_2
        })
        .flex()
        .items_center()
        .justify_between()
        .gap(px(7.0))
        .cursor_pointer()
        .when(!selected, |el| el.hover(|s| s.bg(theme.surface_hover)))
        .child(
            div()
                .min_w(px(0.0))
                .flex()
                .items_center()
                .gap(px(7.0))
                .child(
                    div()
                        .w(px(16.0))
                        .h(px(16.0))
                        .rounded(px(4.0))
                        .bg(candidate.bg)
                        .border_1()
                        .border_color(candidate.border_strong)
                        .flex()
                        .items_center()
                        .justify_center()
                        .flex_shrink_0()
                        .child(
                            div()
                                .w(px(7.0))
                                .h(px(7.0))
                                .rounded(px(2.0))
                                .bg(candidate.accent),
                        ),
                )
                .child(
                    div()
                        .text_sm()
                        .font_weight(if selected {
                            gpui::FontWeight::MEDIUM
                        } else {
                            gpui::FontWeight::NORMAL
                        })
                        .text_color(if selected { theme.fg } else { theme.muted })
                        .truncate()
                        .child(name),
                ),
        )
        .when(selected, |el| el.child(icon("check", 12.0, theme.accent)))
}

fn stepped_font_size(current: f32, delta: f32) -> f32 {
    if !current.is_finite() {
        return 15.0;
    }
    (current + delta)
        .round()
        .clamp(MIN_FONT_SIZE, MAX_FONT_SIZE)
}

fn stepped_line_height(current: f32, delta: f32) -> f32 {
    if !current.is_finite() {
        return DEFAULT_LINE_HEIGHT;
    }
    (((current + delta) * 10.0).round() / 10.0).clamp(MIN_LINE_HEIGHT, MAX_LINE_HEIGHT)
}

fn stepped_editor_width(current: f32, delta: f32) -> f32 {
    if !current.is_finite() {
        return DEFAULT_EDITOR_WIDTH;
    }
    (current + delta)
        .round()
        .clamp(MIN_EDITOR_WIDTH, MAX_EDITOR_WIDTH)
}

fn format_font_size(size: f32) -> String {
    if (size - size.round()).abs() < 0.05 {
        format!("{}", size.round() as i32)
    } else {
        format!("{size:.1}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stepped_font_size_clamps_to_supported_bounds() {
        assert_eq!(stepped_font_size(15.0, 1.0), 16.0);
        assert_eq!(stepped_font_size(15.0, -1.0), 14.0);
        assert_eq!(stepped_font_size(12.0, -1.0), 12.0);
        assert_eq!(stepped_font_size(28.0, 1.0), 28.0);
        assert_eq!(stepped_font_size(15.4, 1.0), 16.0);
        assert_eq!(stepped_font_size(f32::NAN, 1.0), 15.0);
    }

    #[test]
    fn format_font_size_keeps_whole_numbers_clean() {
        assert_eq!(format_font_size(15.0), "15");
        assert_eq!(format_font_size(15.5), "15.5");
    }

    #[test]
    fn typography_steps_round_and_clamp() {
        assert_eq!(stepped_line_height(1.6, 0.1), 1.7);
        assert_eq!(stepped_line_height(1.2, -0.1), 1.2);
        assert_eq!(stepped_line_height(2.2, 0.1), 2.2);
        assert_eq!(stepped_line_height(f32::NAN, 0.1), DEFAULT_LINE_HEIGHT);
        assert_eq!(stepped_editor_width(860.0, 40.0), 900.0);
        assert_eq!(stepped_editor_width(480.0, -40.0), MIN_EDITOR_WIDTH);
        assert_eq!(stepped_editor_width(1600.0, 40.0), MAX_EDITOR_WIDTH);
        assert_eq!(
            stepped_editor_width(f32::INFINITY, 0.0),
            DEFAULT_EDITOR_WIDTH
        );
    }
}
