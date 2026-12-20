use super::*;

impl NodusRoot {
    fn plugin_header(&self, kind: Kind) -> Div {
        let t = theme::active();
        let icon_name = match kind {
            Kind::Word => "clock",
            Kind::Prompt => "edit",
            Kind::Calendar => "calendar",
            Kind::Tasks => "check",
            Kind::Board => "sidebar",
            Kind::Template => "file-text",
        };
        let item = self.plugins.settings.entry(kind);
        let version = if !kind.has_update() || item.is_some_and(|i| i.updated) {
            "1.1.0"
        } else {
            "1.0.0"
        };
        let status = if self.enabled(kind) {
            "Enabled here"
        } else if item.is_some() {
            "Installed"
        } else {
            kind.category()
        };
        row()
            .child(icon(icon_name, 20., t.accent))
            .child(title(kind.label()).text_base())
            .child(badge(
                status,
                if self.enabled(kind) {
                    t.success
                } else {
                    t.muted
                },
                t.surface_2,
            ))
            .child(note(format!("v{version}")).text_xs())
            .when(item.is_some_and(|i| i.pinned), |el| {
                el.child(note("Pinned").text_xs())
            })
    }

    fn plugin_details(&self, kind: Kind, cx: &mut Context<Self>) -> Div {
        let t = theme::active();
        let mut view = column()
            .gap_3()
            .child(self.plugin_header(kind))
            .child(kind.description())
            .child(title("Workspace access").mt_3())
            .child(note(kind.access()));
        if kind.reads_note() {
            view = view.child(note(if kind == Kind::Word {
                "Available for notes up to 80 KiB, including reading and split modes."
            } else {
                "Available for editable notes up to 80 KiB outside split mode."
            }));
        }
        if kind.has_update() {
            view = view.child(note(if kind == Kind::Word {
                "Version 1.1 adds a character count."
            } else {
                "Version 1.1 expands the rotation from three prompts to six."
            }));
        }
        if let Some((_, change)) = self.plugins.review {
            let (label, effect) = match change {
                Change::Install => (
                    "Install",
                    "Adds the bundled plugin to this device. Enable it separately for each workspace.",
                ),
                Change::Enable => (
                    "Enable here",
                    "Allow the access above in the current workspace until you disable the plugin.",
                ),
                Change::Uninstall => (
                    "Uninstall",
                    "Remove this plugin and its settings for every workspace on this device. Your notes will stay in place.",
                ),
                Change::Update(true) => (
                    "Update to 1.1.0",
                    "Use version 1.1.0 in all enabled workspaces on this device.",
                ),
                Change::Update(false) => (
                    "Restore 1.0.0",
                    "Use version 1.0.0 in all enabled workspaces on this device.",
                ),
                _ => return view,
            };
            let confirm = if change == Change::Uninstall {
                danger_button("confirm-plugin", label, t)
            } else {
                primary_button("confirm-plugin", label, t)
            };
            return view
                .child(title("Review change").mt_3())
                .child(effect)
                .child(
                    row()
                        .child(
                            secondary_button("cancel-plugin", "Cancel", t)
                                .track_focus(&self.plugins.close)
                                .on_click(
                                    cx.listener(|this, _, window, cx| this.plugin_back(window, cx)),
                                ),
                        )
                        .child(confirm.on_click(cx.listener(move |this, _, window, cx| {
                            if this.plugins.review == Some((kind, change)) {
                                this.change_plugin(kind, change, window, cx)
                            }
                        }))),
                );
        }
        let action = |change| {
            cx.listener(move |this: &mut Self, _: &gpui::ClickEvent, window, cx| {
                if this.plugins.detail != Some(kind) {
                    return;
                }
                if matches!(change, Change::Disable | Change::Pin(_)) {
                    this.change_plugin(kind, change, window, cx);
                } else {
                    this.plugins.review = Some((kind, change));
                    this.plugins.close.focus(window);
                    cx.notify();
                }
            })
        };
        let mut buttons = row().mt_3();
        if let Some(item) = self.plugins.settings.entry(kind) {
            if self.enabled(kind) {
                buttons = buttons
                    .child(
                        primary_button(
                            "open-plugin",
                            if kind.panel() {
                                "Open panel"
                            } else {
                                "Return to editor"
                            },
                            t,
                        )
                        .on_click(cx.listener(
                            move |this, _, window, cx| {
                                this.show_panel(kind.panel().then_some(kind), window, cx)
                            },
                        )),
                    )
                    .child(
                        secondary_button("disable-plugin", "Disable here", t)
                            .on_click(action(Change::Disable)),
                    );
            } else if self.plugin_root().is_some() && !self.scanning {
                buttons = buttons.child(
                    primary_button("enable-plugin", "Enable here", t)
                        .on_click(action(Change::Enable)),
                );
            } else {
                buttons = buttons.child(note("Open a workspace to enable this plugin."));
            }
            if kind.has_update() {
                if !item.pinned {
                    buttons = buttons.child(
                        secondary_button(
                            "update-plugin",
                            if item.updated {
                                "Restore 1.0.0"
                            } else {
                                "Update to 1.1.0"
                            },
                            t,
                        )
                        .on_click(action(Change::Update(!item.updated))),
                    );
                }
                buttons = buttons.child(
                    secondary_button(
                        "pin-plugin",
                        if item.pinned { "Unpin" } else { "Pin version" },
                        t,
                    )
                    .on_click(action(Change::Pin(!item.pinned))),
                );
            }
            buttons = buttons.child(
                secondary_button("remove-plugin", "Uninstall", t)
                    .on_click(action(Change::Uninstall)),
            );
        } else {
            buttons = buttons.child(
                primary_button("install-plugin", "Install on this device", t)
                    .on_click(action(Change::Install)),
            );
        }
        view.child(buttons)
    }

    fn plugin_list(&self, cx: &mut Context<Self>) -> Div {
        let t = theme::active();
        let query = self.plugins.search.read(cx).text();
        let mut filters = row();
        for (label, filter) in [
            ("All", Filter::All),
            ("Writing", Filter::Writing),
            ("Planning", Filter::Planning),
            ("Statistics", Filter::Statistics),
            ("Installed", Filter::Installed),
            ("Updates", Filter::Updates),
        ] {
            filters = filters.child(
                secondary_button(label, label, t)
                    .when(self.plugins.filter == filter, |b| {
                        b.bg(t.button_bg).text_color(t.accent_fg)
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.plugins.filter = filter;
                        cx.notify()
                    })),
            );
        }
        let mut list = column()
            .gap_3()
            .child(self.plugins.search.clone())
            .child(filters);
        let mut found = false;
        for (index, kind) in Kind::ALL.into_iter().enumerate() {
            let item = self.plugins.settings.entry(kind);
            let show = match self.plugins.filter {
                Filter::All => true,
                Filter::Installed => item.is_some(),
                Filter::Updates => {
                    kind.has_update() && item.is_some_and(|i| !i.updated && !i.pinned)
                }
                Filter::Writing => kind.category() == "Writing",
                Filter::Statistics => kind.category() == "Statistics",
                Filter::Planning => kind.category() == "Planning",
            };
            if !show || !kind.matches(query) {
                continue;
            }
            found = true;
            list = list.child(
                column()
                    .rounded_lg()
                    .border_1()
                    .border_color(t.border)
                    .bg(t.surface)
                    .p_4()
                    .child(
                        row()
                            .justify_between()
                            .child(self.plugin_header(kind))
                            .child(
                                secondary_button(
                                    ("details", index),
                                    if item.is_some() {
                                        "Manage"
                                    } else {
                                        "View details"
                                    },
                                    t,
                                )
                                .on_click(cx.listener(
                                    move |this, _, window, cx| {
                                        this.plugins.detail = Some(kind);
                                        this.plugins.close.focus(window);
                                        cx.notify();
                                    },
                                )),
                            ),
                    )
                    .child(note(kind.description())),
            );
        }
        list.when(!found, |el| {
            el.child(note("No plugins match this search and filter."))
        })
    }

    pub(in crate::app) fn render_market(&self, width: Pixels, cx: &mut Context<Self>) -> Div {
        let t = theme::active();
        let mut header = row()
            .justify_between()
            .child(title("Plugin marketplace").text_xl());
        if self.plugins.detail.is_some() && self.plugins.review.is_none() {
            header = header.child(
                secondary_button("market-back", "Back to plugins", t)
                    .track_focus(&self.plugins.close)
                    .on_click(cx.listener(|this, _, window, cx| this.plugin_back(window, cx))),
            );
        }
        header = header.child(
            secondary_button("market-close", "Close", t)
                .on_click(cx.listener(|this, _, window, cx| this.close_plugins(window, cx))),
        );
        let body = if let Some(kind) = self.plugins.detail {
            self.plugin_details(kind, cx)
        } else {
            self.plugin_list(cx)
        };
        column().min_w_0().min_h_0().flex_1().text_sm().text_color(t.fg)
            .child(header.p_4().border_b_1().border_color(t.border))
            .child(div().flex_1().min_h_0().id(if self.plugins.detail.is_some(){"plugin-detail"}else{"plugin-list"}).overflow_y_scroll()
                .child(column().mx_auto().w(width.min(px(900.))).p_5().gap_4()
                    .child(note("Built into Nodus · Works offline · Enable separately in each workspace"))
                    .child(body)))
    }
}
