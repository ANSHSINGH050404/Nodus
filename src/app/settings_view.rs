use super::*;
use crate::preferences::Preferences;

impl NodusRoot {
    pub(super) fn show_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings_font_field.update(cx, |field, cx| {
            field.set_text(self.preferences.font_size.to_string(), false, cx)
        });
        self.modal = Some(ModalKind::Settings);
        self.modal_field = None;
        window.focus(&self.focus_handle);
        cx.notify();
    }

    pub(super) fn apply_preferences(&mut self, preferences: Preferences, cx: &mut Context<Self>) {
        if let Err(error) = preferences.validate() {
            self.push_toast(ToastKind::Error, error.to_string(), cx);
            return;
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
            return;
        }
        self.theme = theme::ALL_THEMES
            .iter()
            .find(|(name, _)| *name == preferences.theme_name)
            .map(|(_, theme)| *theme)
            .unwrap_or_else(Theme::dark);
        theme::set_active(self.theme);
        for tab in &self.open_tabs {
            if let Some(editor) = tab.note().and_then(|note| note.editor.as_ref()) {
                editor.update(cx, |editor, cx| {
                    editor.set_font_size(preferences.font_size, cx);
                    cx.notify();
                });
            }
        }
        self.preferences = preferences;
        cx.notify();
    }

    fn save_settings_font(&mut self, cx: &mut Context<Self>) {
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
        self.apply_preferences(preferences, cx);
    }

    pub(super) fn render_settings(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme;
        let mut panel = self
            .panel_shell(
                "Settings",
                "Appearance, writing, recovery, and application updates".into(),
                cx,
            )
            .child(div().text_sm().text_color(theme.fg).child("Theme"));
        for (index, (name, _)) in theme::ALL_THEMES.iter().enumerate() {
            let name = name.to_string();
            let label = if self.preferences.theme_name == name {
                format!("{name} (selected)")
            } else {
                name.clone()
            };
            panel = panel.child(
                secondary_button(("settings-theme", index), label, theme).on_click(cx.listener(
                    move |this, _, _, cx| {
                        let mut preferences = this.preferences.clone();
                        preferences.theme_name = name.clone();
                        this.apply_preferences(preferences, cx);
                    },
                )),
            );
        }
        panel = panel
            .child(div().text_sm().text_color(theme.fg).child("Editor font size (12 to 28 pixels)"))
            .child(self.settings_font_field.clone())
            .child(secondary_button("settings-font-save", "Apply font size", theme).on_click(cx.listener(|this, _, _, cx| this.save_settings_font(cx))))
            .child(div().text_xs().text_color(theme.muted).child("Applies to Source and Live Preview. Reading mode uses its document typography."))
            .child(secondary_button("settings-daily", "Daily folder and template", theme).on_click(cx.listener(|this, _, window, cx| this.show_daily_notes(window, cx))))
            .child(secondary_button("settings-shortcuts", "Keyboard shortcuts", theme).on_click(cx.listener(|this, _, window, cx| this.show_shortcuts(&ShowShortcuts, window, cx))))
            .child(secondary_button("settings-recovery", "Recovery and Trash", theme).on_click(cx.listener(|this, _, window, cx| this.show_recovery(window, cx))))
            .child(div().text_xs().text_color(theme.muted).child("History, unsaved drafts, and trash are stored in Nodus's local application-data folder outside your workspace."))
            .child(secondary_button("settings-storage", "Open local recovery storage", theme).on_click(cx.listener(|this, _, _, cx| {
                let result = dirs::data_local_dir().ok_or_else(|| anyhow::anyhow!("This system has no local data directory"))
                    .and_then(|path| open_external(&path.join("Nodus")));
                if let Err(error) = result { this.push_toast(ToastKind::Error, format!("Could not open recovery storage: {error}"), cx); }
            })))
            .child(secondary_button("settings-update", if self.checking_update { "Checking for updates..." } else { "Check for updates" }, theme).on_click(cx.listener(|this, _, _, cx| this.check_for_updates(cx, true))))
            .child(div().text_xs().text_color(theme.muted).child(format!("Nodus {}", env!("CARGO_PKG_VERSION"))));
        panel.into_any_element()
    }
}
