use super::*;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Stamp {
    epoch: u64,
    kind: Kind,
    editor: Option<EntityId>,
    revision: u64,
    start: usize,
    end: usize,
    date: DailyDate,
}
#[derive(Clone, Copy)]
struct MoveCard {
    stamp: Stamp,
    from: usize,
    index: usize,
}

struct DragLabel(String);
impl Render for DragLabel {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let t = theme::active();
        div()
            .p_2()
            .max_w(px(230.))
            .rounded_md()
            .bg(t.button_bg)
            .text_color(t.accent_fg)
            .child(self.0.clone())
    }
}

impl NodusRoot {
    fn stamp(&self, cx: &Context<Self>) -> Option<Stamp> {
        let kind = self.plugins.current?;
        if !self.enabled(kind)
            || self.plugins.market
            || self.scanning
            || self.modal.is_some()
            || self.rename_busy
            || self.property_busy
        {
            return None;
        }
        let mut stamp = Stamp {
            epoch: self.plugins.epoch,
            kind,
            editor: None,
            revision: 0,
            start: 0,
            end: 0,
            date: self.plugins.calendar.date,
        };
        if kind.reads_note() {
            let entity = self.plugin_editor()?;
            let editor = entity.read(cx);
            if editor.is_composing() || editor.text().len() > MAX_NOTE_BYTES {
                return None;
            }
            if matches!(kind, Kind::Tasks | Kind::Board)
                && (self.plugins.projection != Some((entity.entity_id(), editor.revision()))
                    || self.plugins.outline.is_none())
            {
                return None;
            }
            stamp.editor = Some(entity.entity_id());
            stamp.revision = editor.revision();
            stamp.start = editor.selection().start;
            stamp.end = editor.selection().end;
        }
        Some(stamp)
    }
    fn writable(&self, stamp: Stamp, cx: &Context<Self>) -> bool {
        self.plugins.editing && stamp.kind.reads_note() && self.stamp(cx) == Some(stamp)
    }

    fn jump(&mut self, stamp: Stamp, line: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.stamp(cx) != Some(stamp) {
            return;
        }
        let Some(entity) = self.plugin_editor() else {
            return;
        };
        entity.update(cx, |editor, cx| {
            editor.reveal_line(line);
            cx.notify();
        });
        if self.plugin_area_width(window) < px(700.) {
            self.show_panel(None, window, cx);
        }
        entity.read(cx).focus_handle(cx).focus(window);
    }

    fn toggle_task(&mut self, stamp: Stamp, index: usize, cx: &mut Context<Self>) {
        if stamp.kind != Kind::Tasks || !self.writable(stamp, cx) {
            return;
        }
        let Some(task) = self
            .plugins
            .outline
            .as_ref()
            .and_then(|outline| outline.tasks.get(index))
        else {
            return;
        };
        let Some(entity) = self.plugin_editor() else {
            return;
        };
        entity.update(cx, |editor, cx| {
            editor.toggle_task(&task.marker, stamp.revision, cx)
        });
    }

    fn edit(
        &mut self,
        stamp: Stamp,
        range: Range<usize>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.writable(stamp, cx) {
            return;
        }
        let Some(entity) = self.plugin_editor() else {
            return;
        };
        let editor = entity.read(cx);
        let source = editor.text();
        if source.get(range.clone()).is_none()
            || source.len() - range.len() + text.len() > MAX_NOTE_BYTES
        {
            self.push_toast(
                ToastKind::Error,
                "Edit would exceed the 80 KiB plugin limit.",
                cx,
            );
            cx.notify();
            return;
        }
        let start = source[..range.start].encode_utf16().count();
        let end = start + source[range].encode_utf16().count();
        entity.update(cx, |editor, cx| {
            editor.replace_text_in_range(Some(start..end), text, window, cx);
        });
        if self.plugin_area_width(window) < px(700.) {
            if stamp.kind == Kind::Template {
                self.close_plugins(window, cx);
            }
        } else {
            entity.read(cx).focus_handle(cx).focus(window);
        }
    }

    fn move_card(
        &mut self,
        card: MoveCard,
        to: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if card.stamp.kind != Kind::Board || !self.writable(card.stamp, cx) {
            return;
        }
        let Some(model) = &self.plugins.outline else {
            return;
        };
        let Some(entity) = self.plugin_editor() else {
            return;
        };
        let text = entity.read(cx).text();
        if card.from == to {
            return;
        }
        if let Some((range, body)) = model.move_card(text, card.from, card.index, to) {
            self.plugins.board.page = 0;
            self.edit(card.stamp, range, &body, window, cx);
        } else {
            self.push_toast(ToastKind::Error,"Move skipped. Use a plain bullet and leave a blank line before any column description.",cx);
            cx.notify();
        }
    }

    fn open_day(&mut self, stamp: Stamp, window: &mut Window, cx: &mut Context<Self>) {
        if stamp.kind != Kind::Calendar || self.stamp(cx) != Some(stamp) {
            return;
        }
        if self.plugin_area_width(window) < px(700.) {
            self.close_plugins(window, cx);
        }
        if let Ok(id) = self.daily_preferences.note_for_date(stamp.date)
            && self
                .open_tabs
                .iter()
                .any(|t| t.note().is_some_and(|n| n.note == id))
        {
            self.open_note(id, true, window, cx);
            return;
        }
        self.open_daily_date(stamp.date.to_string(), window, cx);
    }
    fn calendar(&self, stamp: Stamp, cx: &mut Context<Self>) -> Div {
        let t = theme::active();
        let date = self.plugins.calendar.date;
        let today = today();
        let mut controls = row().justify_between();
        for (dir, label) in [(-1, "Previous"), (0, "Today"), (1, "Next")] {
            let next = if dir == 0 {
                Some(today)
            } else {
                date.adjacent_month(dir)
                    .and_then(|(y, m)| DailyDate::new(y, m, 1))
            };
            if let Some(next) = next {
                controls = controls.child(secondary_button(label, label, t).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.plugins.calendar.date = next;
                        cx.notify();
                    },
                )));
            }
        }
        let months = [
            "January",
            "February",
            "March",
            "April",
            "May",
            "June",
            "July",
            "August",
            "September",
            "October",
            "November",
            "December",
        ];
        let mut view = column()
            .child(title(format!("{} {}", months[date.month as usize - 1], date.year)).text_lg())
            .child(controls);
        let mut labels = div().flex().gap_1();
        for day in ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"] {
            labels = labels.child(note(day).text_xs().text_center().flex_1());
        }
        view = view.child(labels);
        for week in calendar_month(date.year, date.month)
            .unwrap_or_default()
            .chunks(7)
        {
            if week.iter().all(Option::is_none) {
                continue;
            }
            let mut days = div().flex().gap_1();
            for &cell in week {
                if let Some(day) = cell {
                    days = days.child(
                        secondary_button(("day", day.day as usize), day.day.to_string(), t)
                            .px_0()
                            .min_w_0()
                            .flex_1()
                            .when(day == today, |d| d.text_color(t.accent))
                            .when(day == date, |d| d.bg(t.button_bg).text_color(t.accent_fg))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.plugins.calendar.date = day;
                                cx.notify();
                            })),
                    );
                } else {
                    days = days.child(div().flex_1());
                }
            }
            view = view.child(days);
        }
        view.child(note(format!("{date}")).text_xs())
            .child(
                primary_button("daily", "Open or create daily note", t).on_click(
                    cx.listener(move |this, _, window, cx| this.open_day(stamp, window, cx)),
                ),
            )
            .child(
                note(format!(
                    "Daily Notes folder · {}",
                    self.daily_preferences.folder
                ))
                .text_xs(),
            )
    }
    fn pager(&self, page: usize, pages: usize, board: bool, cx: &mut Context<Self>) -> Div {
        let t = theme::active();
        let mut bar = row().justify_between();
        if pages <= 1 {
            return bar;
        }
        for (label, step) in [("Previous", -1isize), ("Next", 1)] {
            if step > 0 {
                bar = bar.child(note(format!("{} / {}", page + 1, pages)).text_xs());
            }
            if let Some(next) = page.checked_add_signed(step).filter(|n| *n < pages) {
                bar = bar.child(secondary_button(label, label, t).on_click(cx.listener(
                    move |this, _, _, cx| {
                        if board {
                            this.plugins.board.page = next;
                        } else {
                            this.plugins.tasks.page = next;
                        }
                        cx.notify();
                    },
                )));
            }
        }
        bar
    }

    fn tasks(&self, stamp: Stamp, model: &Outline, cx: &mut Context<Self>) -> Div {
        let t = theme::active();
        let mut filters = row();
        let mut matched = Vec::new();
        let mut completed = 0;
        for (i, task) in model.tasks.iter().enumerate() {
            let checked = task.marker.checked;
            completed += usize::from(checked);
            if self.plugins.tasks.filter == FilterTasks::All
                || checked == (self.plugins.tasks.filter == FilterTasks::Done)
            {
                matched.push(i);
            }
        }
        for (filter, label) in [
            (FilterTasks::All, "All"),
            (FilterTasks::Open, "Open"),
            (FilterTasks::Done, "Done"),
        ] {
            filters = filters.child(
                secondary_button(label, label, t)
                    .when(filter == self.plugins.tasks.filter, |b| {
                        b.bg(t.accent_soft).text_color(t.accent)
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.plugins.tasks.filter = filter;
                        this.plugins.tasks.page = 0;
                        cx.notify();
                    })),
            );
        }
        let pages = matched.len().div_ceil(PAGE);
        let page = self.plugins.tasks.page.min(pages.saturating_sub(1));
        let mut list = column().child(
            row()
                .justify_between()
                .child(filters)
                .child(note(format!("{completed} of {} done", model.tasks.len())).text_xs()),
        );
        if matched.is_empty() {
            return list.child(note(if model.tasks.is_empty() {
                "Start a line with - [ ] to add a task."
            } else {
                "No matching tasks."
            }));
        }
        for &i in matched.iter().skip(page * PAGE).take(PAGE) {
            let task = &model.tasks[i];
            let line = task.line;
            let checked = task.marker.checked;
            let label = if task.label.is_empty() {
                "Untitled task"
            } else {
                &task.label
            };
            list = list.child(
                column()
                    .p_3()
                    .bg(t.surface_2)
                    .rounded_md()
                    .child(
                        div()
                            .text_color(if checked { t.muted } else { t.fg })
                            .child(label.to_owned()),
                    )
                    .child(
                        row()
                            .justify_between()
                            .child(
                                secondary_button(("source", i), format!("Line {}", line + 1), t)
                                    .text_xs()
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.jump(stamp, line, window, cx)
                                    })),
                            )
                            .when(self.plugins.editing, |r| {
                                r.child(
                                    secondary_button(
                                        ("toggle", i),
                                        if checked { "Reopen" } else { "Mark done" },
                                        t,
                                    )
                                    .on_click(cx.listener(
                                        move |this, _, _, cx| this.toggle_task(stamp, i, cx),
                                    )),
                                )
                            })
                            .when(!self.plugins.editing, |r| {
                                r.child(badge(
                                    if checked { "Done" } else { "Open" },
                                    if checked { t.success } else { t.accent },
                                    t.surface,
                                ))
                            }),
                    ),
            );
        }
        list.child(self.pager(page, pages, false, cx))
    }

    fn board(&self, stamp: Stamp, model: &Outline, width: Pixels, cx: &mut Context<Self>) -> Div {
        let t = theme::active();
        let n = model.columns.len();
        if n == 0 {
            return note(
                "Use Markdown headings for columns and a bullet list below each for cards.",
            );
        }
        let visible = if width >= px(630.) {
            3
        } else if width >= px(405.) {
            2
        } else {
            1
        };
        let start = self.plugins.board.start.min(n.saturating_sub(visible));
        let end = (start + visible).min(n);
        let mut bar = row().justify_between();
        for (label, step) in [("Earlier", -1isize), ("Later", 1)] {
            if step > 0 {
                bar = bar.child(note(format!("Columns {}–{} of {}", start + 1, end, n)).text_xs());
            }
            if let Some(next) = start
                .checked_add_signed(step)
                .filter(|&next| next + visible <= n)
            {
                bar = bar.child(secondary_button(label, label, t).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.plugins.board.start = next;
                        this.plugins.board.page = 0;
                        cx.notify();
                    },
                )));
            }
        }
        let pages = model.columns[start..end]
            .iter()
            .map(|c| c.cards.len().div_ceil(PAGE))
            .max()
            .unwrap_or(0);
        let page = self.plugins.board.page.min(pages.saturating_sub(1));
        let mut board = div().flex().gap_2();
        for (i, col) in model.columns.iter().enumerate().take(end).skip(start) {
            let mut lane = column()
                .flex_1()
                .min_w_0()
                .min_h(px(175.))
                .bg(t.surface_2)
                .rounded_lg()
                .border_1()
                .border_color(t.border)
                .p_2()
                .child(
                    row()
                        .justify_between()
                        .child(title(col.title.clone()))
                        .child(badge(col.cards.len().to_string(), t.muted, t.surface)),
                );
            if col.cards.is_empty() {
                lane = lane.child(note("Empty column").text_xs());
            }
            for (j, card) in col.cards.iter().enumerate().skip(page * PAGE).take(PAGE) {
                let line = card.line;
                let moving = MoveCard {
                    stamp,
                    from: i,
                    index: j,
                };
                let can_move = self.plugins.editing && card.movable;
                let mut actions = row().gap_1().child(
                    secondary_button(("jump", line), format!("L{}", line + 1), t)
                        .text_xs()
                        .px_2()
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.jump(stamp, line, window, cx)
                        })),
                );
                if can_move {
                    for (action, step) in [("←", -1isize), ("→", 1)] {
                        if let Some(to) = i.checked_add_signed(step).filter(|to| *to < n) {
                            actions = actions.child(
                                secondary_button((action, line), action, t).px_2().on_click(
                                    cx.listener(move |this, _, window, cx| {
                                        this.move_card(moving, to, window, cx)
                                    }),
                                ),
                            );
                        }
                    }
                }
                let label = card.label.clone();
                let item = column()
                    .id(("card", line))
                    .p_2()
                    .rounded_md()
                    .bg(t.surface)
                    .child(div().child(label.clone()))
                    .child(actions)
                    .when(self.plugins.editing && !card.movable, |el| {
                        el.child(note("Read only").text_xs())
                    })
                    .when(can_move, |el| {
                        el.cursor_pointer().on_drag(moving, move |_, _, _, cx| {
                            cx.new(|_| DragLabel(label.clone()))
                        })
                    });
                lane = lane.child(item);
            }
            board = board.child(lane.when(self.plugins.editing, |el| {
                el.drag_over::<MoveCard>(move |style, _, _, _| {
                    style.border_color(t.accent).bg(t.accent_soft)
                })
                .on_drop(cx.listener(move |this, card: &MoveCard, window, cx| {
                    this.move_card(*card, i, window, cx)
                }))
            }));
        }
        column()
            .child(bar)
            .child(board)
            .child(self.pager(page, pages, true, cx))
            .when(self.plugins.editing, |c| {
                c.child(
                    note("Drag a card to a column or use the arrows to move it one column.")
                        .text_xs(),
                )
            })
    }

    fn template(&self, stamp: Stamp, cx: &mut Context<Self>) -> Div {
        let t = theme::active();
        let Some(entity) = self.plugin_editor() else {
            return note("Open a note");
        };
        let editor = entity.read(cx);
        let selection = editor.selection();
        let sample = selection.is_empty();
        let name = self.plugins.template.name.read(cx).text();
        let source = if sample {
            SAMPLE
        } else {
            &editor.text()[selection.clone()]
        };
        let mut panel = column()
            .gap_3()
            .child(note(
                "Select text in the note or try the sample below. Dates use UTC.",
            ))
            .child(note("{{name}}   {{date}}   {{year}}   {{time}}").text_xs())
            .child(self.plugins.template.name.clone());
        if source.len() > 4096 || name.len() > 128 {
            return panel.child(note(
                "Use a selection up to 4 KiB and a name up to 128 bytes.",
            ));
        }
        let output = expand(source, name, self.plugins.template.clock);
        let can_apply = !output.is_empty() && output != source && output.len() <= MAX_NOTE_BYTES;
        panel = panel
            .child(title(if sample {
                "Sample preview"
            } else {
                "Selection preview"
            }))
            .child(
                div()
                    .p_3()
                    .bg(t.surface_2)
                    .rounded_md()
                    .child(output.chars().take(4096).collect::<String>()),
            )
            .when(output.chars().count() > 4096, |c| {
                c.child(note(
                    "Preview shortened. Select a smaller passage to apply.",
                ))
            })
            .when(
                self.plugins.editing && can_apply && output.chars().count() <= 4096,
                |p| {
                    p.child(
                        primary_button(
                            "apply-template",
                            if sample {
                                "Insert sample at cursor"
                            } else {
                                "Replace selection"
                            },
                            t,
                        )
                        .on_click(cx.listener(
                            move |this, _, window, cx| {
                                this.edit(stamp, selection.clone(), &output, window, cx);
                            },
                        )),
                    )
                },
            );
        panel
    }

    fn panel(&self, kind: Kind, width: Pixels, cx: &mut Context<Self>) -> Div {
        let t = theme::active();
        let mut controls = row()
            .justify_between()
            .child(title(kind.label()).text_base())
            .child(
                secondary_button("close-panel", "Close", t)
                    .track_focus(&self.plugins.close)
                    .on_click(cx.listener(|this, _, window, cx| this.show_panel(None, window, cx))),
            );
        let mut content = note(
            if self.plugins.pending.is_some() && self.plugins.outline.is_none() {
                "Updating…"
            } else {
                "Open an editable note up to 80 KiB. Leave reading or split mode and resolve any conflict first."
            },
        );
        if let Some(stamp) = self.stamp(cx) {
            if kind.reads_note() {
                controls = controls.child(
                    secondary_button(
                        "edit-panel",
                        if self.plugins.editing {
                            "Stop editing"
                        } else {
                            "Enable edits here"
                        },
                        t,
                    )
                    .when(self.plugins.editing, |b| b.text_color(t.accent))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.stamp(cx) == Some(stamp) {
                            this.plugins.epoch += 1;
                            this.plugins.editing = !this.plugins.editing;
                            cx.notify();
                        }
                    })),
                );
            }
            content = match kind {
                Kind::Word | Kind::Prompt => content,
                Kind::Calendar => self.calendar(stamp, cx),
                Kind::Template => self.template(stamp, cx),
                Kind::Tasks => self
                    .plugins
                    .outline
                    .as_ref()
                    .map_or(content, |data| self.tasks(stamp, data, cx)),
                Kind::Board => self
                    .plugins
                    .outline
                    .as_ref()
                    .map_or(content, |data| self.board(stamp, data, width, cx)),
            };
        }
        if kind.reads_note() && self.active_tab_item().is_none() {
            content = column()
                .child(note("Create or open a note to use this tool."))
                .child(
                    row()
                        .child(primary_button("panel-new-note", "New note", t).on_click(
                            cx.listener(|this, _, window, cx| {
                                this.open_new_note_modal(&NewNote, window, cx);
                            }),
                        ))
                        .child(
                            secondary_button("panel-open-note", "Open a note…", t).on_click(
                                cx.listener(|this, _, window, cx| {
                                    this.open_quick_switcher(&QuickSwitcher, window, cx);
                                }),
                            ),
                        ),
                );
        }
        column()
            .w(width)
            .flex_none()
            .min_h_0()
            .gap_0()
            .bg(t.surface)
            .border_l_1()
            .border_color(t.border)
            .child(controls.p_3().border_b_1().border_color(t.border))
            .child(
                div()
                    .id(kind.id())
                    .overflow_y_scroll()
                    .flex_1()
                    .min_h_0()
                    .child(column().w_full().p_3().child(content)),
            )
    }

    pub(in crate::app) fn render_content_with_panel(
        &mut self,
        width: Pixels,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(kind) = self
            .plugins
            .current
            .filter(|k| self.enabled(*k) && !self.graph_open)
        else {
            return self.render_active_content(width, window, cx);
        };
        let body = div().flex().flex_1().min_h_0().min_w_0();
        if width < px(700.) {
            return body.child(self.panel(kind, width, cx)).into_any_element();
        }
        let panel_width = if kind == Kind::Board {
            (width - px(330.)).min(px(690.))
        } else {
            px(360.)
        };
        let content = self.render_active_content(width - panel_width, window, cx);
        body.child(div().flex().flex_col().min_w_0().flex_1().child(content))
            .child(self.panel(kind, panel_width, cx))
            .into_any_element()
    }
    pub(in crate::app) fn empty_template_action(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        self.enabled(Kind::Template).then(|| {
            secondary_button("empty-templates", "Templates", self.theme)
                .on_click(cx.listener(|this, _, window, cx| {
                    this.show_panel(Some(Kind::Template), window, cx);
                }))
                .into_any_element()
        })
    }

    pub(in crate::app) fn render_plugin_tools(&self, cx: &mut Context<Self>) -> Option<Div> {
        if self.graph_open
            || self.active_tab_item().is_none()
            || !Kind::ALL.iter().any(|k| self.enabled(*k))
        {
            return None;
        }
        let t = theme::active();
        let mut tools = row()
            .px_3()
            .py_1()
            .bg(t.surface)
            .border_b_1()
            .border_color(t.border)
            .text_sm();
        for kind in Kind::ALL
            .into_iter()
            .filter(|k| k.panel() && self.enabled(*k))
        {
            let active = self.plugins.current == Some(kind);
            tools = tools.child(
                secondary_button(
                    kind.id(),
                    if kind == Kind::Template {
                        "Templates"
                    } else {
                        kind.label()
                    },
                    t,
                )
                .when(active, |b| b.text_color(t.accent))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.show_panel((!active).then_some(kind), window, cx)
                })),
            );
        }
        if self.enabled(Kind::Word) {
            let detailed = self
                .plugins
                .settings
                .entry(Kind::Word)
                .is_some_and(|i| i.expanded);
            let status = if let Some(editor) = self.plugin_note_editor() {
                let ed = editor.read(cx);
                if ed.text().len() <= MAX_NOTE_BYTES && !ed.is_composing() {
                    // Source-mode selections are hidden in reading mode.
                    let selection = if self
                        .active_tab_item()
                        .and_then(TabItem::note)
                        .is_some_and(|tab| tab.reading)
                    {
                        0..0
                    } else {
                        ed.selection()
                    };
                    word_status(ed.text(), selection, detailed)
                } else {
                    "Word Count paused".to_owned()
                }
            } else {
                "Word Count · no note".to_owned()
            };
            tools = tools.child(note(status).text_xs());
        }
        if self.enabled(Kind::Prompt) {
            let count = if self
                .plugins
                .settings
                .entry(Kind::Prompt)
                .is_some_and(|i| i.expanded)
            {
                IDEAS.len()
            } else {
                3
            };
            tools = tools
                .child(
                    secondary_button("next-prompt", "Next idea", t).on_click(cx.listener(
                        move |this, _, _, cx| {
                            this.plugins.prompt = (this.plugins.prompt + 1) % count;
                            cx.notify()
                        },
                    )),
                )
                .child(note(IDEAS[self.plugins.prompt % count]).text_xs());
        }
        Some(tools)
    }
}

/// Exercises real editor subscriptions and disk writes in a disposable workspace.
#[cfg(all(test, target_os = "windows"))]
#[test]
#[ignore = "requires an interactive Windows desktop"]
fn production_plugin_smoke() {
    use crate::workspace::atomic_write;
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("workspace");
    std::fs::create_dir(&root).unwrap();
    let file = root.join("Sample.md");
    const SOURCE: &str = "# Start 🌏\n- [ ] Task\n# Done\n";
    atomic_write(&file, SOURCE).unwrap();
    atomic_write(&root.join("Second.md"), "Second pane").unwrap();
    let settings = temp.path().join("state.json");
    let mut state = PersistedState::load_from(&settings);
    state.remember_workspace(&root);
    let done = Arc::new(AtomicBool::new(false));
    let completed = done.clone();
    gpui::Application::new()
        .with_assets(NodusAssets)
        .run(move |cx: &mut App| {
            bind_default_keys(cx);
            let handle = cx
                .open_window(WindowOptions::default(), move |window, cx| {
                    cx.new(|cx| NodusRoot::new(state, window, cx))
                })
                .unwrap();
            cx.spawn(async move |cx| {
                let mut step = -2;
                for _ in 0..120 {
                    cx.background_executor()
                        .timer(Duration::from_millis(150))
                        .await;
                    handle
                        .update(cx, |this, window, cx| {
                            if this.scanning {
                                return;
                            }
                            // Drive projections even when the test window is occluded.
                            this.sync_plugins(cx);
                            match step {
                                -2 => {
                                    // Calendar can create the first note without an editor.
                                    assert!(this.active_tab_item().is_none());
                                    this.change_plugin(Kind::Calendar, Change::Install, window, cx);
                                    this.change_plugin(Kind::Calendar, Change::Enable, window, cx);
                                    this.show_panel(Some(Kind::Calendar), window, cx);
                                    let stamp = this.stamp(cx).expect("calendar needs no editor");
                                    this.open_day(stamp, window, cx);
                                }
                                -1 => {
                                    let id = this
                                        .daily_preferences
                                        .note_for_date(this.plugins.calendar.date)
                                        .unwrap();
                                    if this.active_note() != Some(&id) {
                                        return;
                                    }
                                    assert!(root.join(id.as_path()).is_file());
                                    this.change_plugin(
                                        Kind::Calendar,
                                        Change::Uninstall,
                                        window,
                                        cx,
                                    );
                                }
                                0 => {
                                    let second = NoteId::parse("Second.md").unwrap();
                                    this.prepared_note = Some((
                                        second.clone(),
                                        opening::LoadedNote::read(&root.join("Second.md")).unwrap(),
                                    ));
                                    this.open_note_internal(second, false, false, cx);
                                    this.open_note(
                                        NoteId::parse("Sample.md").unwrap(),
                                        true,
                                        window,
                                        cx,
                                    );
                                }
                                1 => {
                                    // Opening a note is asynchronous. Wait before opening
                                    // the marketplace, which cancels pending navigation.
                                    if this.active_note()
                                        != Some(&NoteId::parse("Sample.md").unwrap())
                                    {
                                        return;
                                    }
                                    this.toggle_market(window, cx);
                                    assert!(this.plugins.market);
                                    this.plugins.detail = Some(Kind::Word);
                                    this.plugins.review = Some((Kind::Word, Change::Install));
                                    cx.notify();
                                }
                                2 => {
                                    for kind in Kind::ALL {
                                        this.change_plugin(kind, Change::Install, window, cx);
                                        this.change_plugin(kind, Change::Enable, window, cx);
                                        assert!(this.enabled(kind));
                                    }
                                    assert_eq!(
                                        PersistedState::load_from(&settings).plugins,
                                        this.plugins.settings
                                    );
                                    let editor_id = this.plugin_note_editor().unwrap().entity_id();
                                    this.active_tab_item_mut()
                                        .unwrap()
                                        .note_mut()
                                        .unwrap()
                                        .reading = true;
                                    assert_eq!(
                                        this.plugin_note_editor().unwrap().entity_id(),
                                        editor_id
                                    );
                                    assert!(this.plugin_editor().is_none());
                                    this.active_tab_item_mut()
                                        .unwrap()
                                        .note_mut()
                                        .unwrap()
                                        .reading = false;
                                    let first = this.active_tab_key().unwrap().clone();
                                    let second = TabKey::Note(NoteId::parse("Second.md").unwrap());
                                    assert!(this.pane_tabs.begin_split(first, second));
                                    this.pane_tabs.focus_pane(SplitPane::Secondary);
                                    assert_eq!(
                                        this.plugin_note_editor().unwrap().read(cx).text(),
                                        "Second pane"
                                    );
                                    assert!(this.plugin_editor().is_none());
                                    this.pane_tabs.unsplit();
                                    this.open_note(
                                        NoteId::parse("Sample.md").unwrap(),
                                        true,
                                        window,
                                        cx,
                                    );
                                    this.show_panel(Some(Kind::Tasks), window, cx);
                                }
                                3 => {
                                    let Some(stamp) = this.stamp(cx) else { return };
                                    let editor = this.plugin_editor().unwrap();
                                    this.toggle_task(stamp, 0, cx);
                                    assert_eq!(editor.read(cx).text(), SOURCE);
                                    this.plugins.editing = true;
                                    this.toggle_task(stamp, 0, cx);
                                    this.toggle_task(stamp, 0, cx);
                                    assert!(editor.read(cx).text().contains("[x]"));
                                }
                                4 => {
                                    if !std::fs::read_to_string(&file).unwrap().contains("[x]") {
                                        return;
                                    }
                                    this.plugin_editor().unwrap().update(cx, |editor, cx| {
                                        editor.undo(&EditorUndo, window, cx)
                                    });
                                    this.show_panel(Some(Kind::Board), window, cx);
                                }
                                5 => {
                                    let Some(stamp) = this.stamp(cx) else { return };
                                    assert!(!this.plugins.editing);
                                    this.plugins.editing = true;
                                    this.move_card(
                                        MoveCard {
                                            stamp,
                                            from: 0,
                                            index: 0,
                                        },
                                        1,
                                        window,
                                        cx,
                                    );
                                    let ed = this.plugin_editor().unwrap();
                                    assert_eq!(
                                        ed.read(cx).text(),
                                        "# Start 🌏\n# Done\n- [ ] Task\n"
                                    );
                                    ed.update(cx, |editor, cx| {
                                        editor.undo(&EditorUndo, window, cx)
                                    });
                                    this.show_panel(Some(Kind::Template), window, cx);
                                }
                                6 => {
                                    this.plugins.template.name.update(cx, |field, cx| {
                                        field.set_text("Keep me", false, cx)
                                    });
                                    this.plugins.tasks.page = 2;
                                    this.plugins.invalidate();
                                    assert_eq!(
                                        this.plugins.template.name.read(cx).text(),
                                        "Keep me"
                                    );
                                    assert_eq!(this.plugins.tasks.page, 2);
                                    this.plugins.reset_note_tools(cx);
                                    assert_eq!(this.plugins.template.name.read(cx).text(), "");
                                    assert_eq!(this.plugins.tasks.page, 0);
                                    let stamp = this.stamp(cx).unwrap();
                                    this.plugins.editing = true;
                                    this.edit(stamp, stamp.start..stamp.end, "Sample", window, cx);
                                    let ed = this.plugin_editor().unwrap();
                                    assert!(ed.read(cx).text().contains("Sample"));
                                    ed.update(cx, |editor, cx| {
                                        editor.undo(&EditorUndo, window, cx)
                                    });
                                    assert_eq!(ed.read(cx).text(), SOURCE);
                                    this.show_panel(Some(Kind::Calendar), window, cx);
                                }
                                7 => {
                                    if std::fs::read_to_string(&file).unwrap() != SOURCE {
                                        return;
                                    }
                                    let stamp = this.stamp(cx).unwrap();
                                    this.open_day(stamp, window, cx);
                                }
                                8 => {
                                    let id = this
                                        .daily_preferences
                                        .note_for_date(this.plugins.calendar.date)
                                        .unwrap();
                                    if this.active_note() != Some(&id) {
                                        return;
                                    }
                                    assert!(root.join(id.as_path()).is_file());
                                    this.change_plugin(Kind::Calendar, Change::Disable, window, cx);
                                    assert!(this.plugins.current.is_none());
                                    assert!(
                                        !PersistedState::load_from(&settings)
                                            .plugins
                                            .enabled(Kind::Calendar, this.plugin_root())
                                    );
                                }
                                _ => {
                                    completed.store(true, Ordering::SeqCst);
                                    cx.quit();
                                    return;
                                }
                            }
                            eprintln!("Plugin smoke step {step} passed");
                            step += 1;
                        })
                        .unwrap();
                    if completed.load(Ordering::SeqCst) {
                        return;
                    }
                }
                cx.update(|cx| cx.quit()).unwrap();
            })
            .detach();
        });
    assert!(done.load(Ordering::SeqCst));
}
