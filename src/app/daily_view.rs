use super::*;
use crate::daily_notes::{
    DailyDate, DailyPreferences, DailyTask, calendar_month, complete_task_edit, unfinished_tasks,
};

impl NodusRoot {
    pub(super) fn show_daily_notes(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if self.runtime.is_none() {
            return;
        }
        let date = DailyDate::parse(&self.daily_date)
            .or_else(|| DailyDate::parse(&local_date_string()))
            .unwrap();
        self.daily_calendar_year = i32::from(date.year);
        self.daily_calendar_month = u32::from(date.month);
        let folder = self.daily_preferences.folder.clone();
        let template = self.daily_preferences.template.replace('\n', "\\n");
        self.daily_folder_field
            .update(cx, |field, cx| field.set_text(folder, false, cx));
        self.daily_template_field
            .update(cx, |field, cx| field.set_text(template, false, cx));
        self.modal = Some(ModalKind::DailyNotes);
        self.refresh_daily_tasks(cx);
    }

    pub(super) fn open_daily_date(
        &mut self,
        date: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(parsed) = DailyDate::parse(&date) else {
            self.push_toast(ToastKind::Error, "Choose a valid date", cx);
            return;
        };
        let Some(runtime) = &self.runtime else {
            return;
        };
        let root = runtime.workspace.root().to_path_buf();
        let result = (|| -> anyhow::Result<NoteId> {
            let note = self.daily_preferences.note_for_date(parsed)?;
            let path = crate::workspace::safe_join(&root, note.as_path())?;
            if !path.exists() {
                let parent = note
                    .parent()
                    .ok_or_else(|| anyhow::anyhow!("Daily note needs a folder"))?;
                let parent_abs = crate::workspace::safe_join(&root, &parent)?;
                std::fs::create_dir_all(&parent_abs)?;
                let contents = self.daily_preferences.render_template(parsed)?;
                let mut file = tempfile::NamedTempFile::new_in(&parent_abs)?;
                use std::io::Write;
                file.write_all(contents.as_bytes())?;
                file.as_file().sync_all()?;
                file.persist_noclobber(&path).map_err(|error| error.error)?;
            }
            Ok(note)
        })();
        match result {
            Ok(note) => {
                self.daily_date = date;
                self.refresh_workspace_sync(cx);
                self.dismiss_modal(window, cx);
                self.open_note(note, true, window, cx);
            }
            Err(error) => self.push_toast(
                ToastKind::Error,
                format!("Could not open daily note: {error}"),
                cx,
            ),
        }
    }

    fn refresh_daily_tasks(&mut self, cx: &mut Context<Self>) {
        if self.daily_loading {
            return;
        }
        let Some(runtime) = &self.runtime else {
            return;
        };
        let workspace = runtime.workspace.clone();
        let root = workspace.root().to_path_buf();
        let prefs = self.daily_preferences.clone();
        self.daily_generation = self.daily_generation.wrapping_add(1);
        let generation = self.daily_generation;
        self.daily_loading = true;
        self.daily_tasks.clear();
        cx.notify();
        cx.spawn(async move |weak, cx| {
            let (tasks, errors) = cx
                .background_executor()
                .spawn(async move {
                    let (notes, errors) = workspace.read_all_notes();
                    let mut tasks: Vec<_> = notes
                        .iter()
                        .flat_map(|(note, source)| unfinished_tasks(note, source, &prefs))
                        .collect();
                    tasks.sort_by(|a, b| b.date.cmp(&a.date).then_with(|| a.line.cmp(&b.line)));
                    (tasks, errors.len())
                })
                .await;
            let _ = weak.update(cx, |this, cx| {
                if this.daily_generation == generation
                    && this
                        .runtime
                        .as_ref()
                        .is_some_and(|runtime| runtime.workspace.root() == root)
                {
                    this.daily_tasks = tasks;
                    this.daily_loading = false;
                    if errors > 0 {
                        this.push_toast(
                            ToastKind::Error,
                            format!(
                                "Could not read {errors} notes. Daily tasks may be incomplete."
                            ),
                            cx,
                        );
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn save_daily_preferences(&mut self, cx: &mut Context<Self>) {
        if self.daily_loading {
            return;
        }
        let prefs = DailyPreferences {
            folder: self.daily_folder_field.read(cx).text().trim().to_string(),
            template: self
                .daily_template_field
                .read(cx)
                .text()
                .replace("\\n", "\n"),
        };
        if let Err(error) = prefs.validate() {
            self.push_toast(ToastKind::Error, error.to_string(), cx);
            return;
        }
        let result = self
            .persisted
            .lock()
            .map_err(|_| anyhow::anyhow!("Settings lock unavailable"))
            .and_then(|mut state| {
                state.daily_preferences = prefs.clone();
                state.save()
            });
        match result {
            Ok(()) => {
                self.daily_preferences = prefs;
                self.refresh_daily_tasks(cx);
                self.push_toast(ToastKind::Success, "Daily note settings saved", cx);
            }
            Err(error) => self.push_toast(
                ToastKind::Error,
                format!("Could not save settings: {error}"),
                cx,
            ),
        }
    }

    fn complete_daily_task(&mut self, task: DailyTask, cx: &mut Context<Self>) {
        if self.daily_loading {
            return;
        }
        if self
            .editor_for_tab_key(&TabKey::Note(task.note.clone()))
            .is_some()
            && !self.save_note(&task.note, cx)
        {
            return;
        }
        let Some(runtime) = &self.runtime else {
            return;
        };
        let root = runtime.workspace.root().to_path_buf();
        let path = match crate::workspace::safe_join(&root, task.note.as_path()) {
            Ok(path) => path,
            Err(error) => {
                self.push_toast(
                    ToastKind::Error,
                    format!("Could not complete task: {error}"),
                    cx,
                );
                return;
            }
        };
        let history = runtime.history.clone();
        let lease = runtime.lease.clone();
        self.daily_generation = self.daily_generation.wrapping_add(1);
        let generation = self.daily_generation;
        self.daily_loading = true;
        cx.notify();
        cx.spawn(async move |weak, cx| {
            let _lease = lease;
            let work_path = path.clone();
            let work_root = root.clone();
            let work_task = task.clone();
            let result = cx
                .background_executor()
                .spawn(async move {
                    (|| -> anyhow::Result<String> {
                        let source = read_note(&work_path)?;
                        let (range, replacement) = complete_task_edit(&source, &work_task)?;
                        let mut updated = source.clone();
                        updated.replace_range(range, replacement);
                        history.capture_before_write(&work_task.note, &source)?;
                        if read_note(&work_path)? != source {
                            anyhow::bail!("This note changed. Refresh before completing the task");
                        }
                        write_note_if_unchanged(
                            &work_root,
                            &work_task.note,
                            &updated,
                            content_revision(&source),
                        )?;
                        Ok(updated)
                    })()
                })
                .await;
            let _ = weak.update(cx, |this, cx| {
                if !this
                    .runtime
                    .as_ref()
                    .is_some_and(|runtime| runtime.workspace.root() == root)
                {
                    return;
                }
                match result {
                    Ok(updated) => {
                        if let Some(runtime) = &mut this.runtime {
                            runtime.update_note(task.note.clone(), &updated);
                        }
                        if let Some(TabItem::Note(tab)) = this.open_tabs.iter_mut().find(
                            |tab| matches!(tab, TabItem::Note(open) if open.note == task.note),
                        ) {
                            if let Some(editor) = &tab.editor {
                                if editor.read(cx).is_dirty() {
                                    tab.conflict = Some(ConflictState { disk_text: updated });
                                } else {
                                    tab.disk_revision = content_revision(&updated);
                                    editor.update(cx, |editor, cx| {
                                        editor.reload(updated);
                                        editor.mark_saved();
                                        cx.notify();
                                    });
                                    tab.disk_mtime = modified_time(&path);
                                    tab.conflict = None;
                                }
                            }
                        }
                    }
                    Err(error) => this.push_toast(
                        ToastKind::Error,
                        format!("Could not complete task: {error}"),
                        cx,
                    ),
                }
                if this.daily_generation == generation {
                    this.daily_loading = false;
                    this.refresh_daily_tasks(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn render_daily_notes(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut panel = self.panel_shell(
            "Daily notes",
            "Calendar, templates, and unfinished daily tasks".into(),
            cx,
        );
        panel = panel
            .child(div().text_xs().text_color(self.theme.muted).child("Folder"))
            .child(self.daily_folder_field.clone())
            .child(
                div()
                    .text_xs()
                    .text_color(self.theme.muted)
                    .child("Template  -  {{date}} and {{title}}  -  use \\n for a new line"),
            )
            .child(self.daily_template_field.clone())
            .child(
                secondary_button("daily-save", "Save settings", self.theme)
                    .on_click(cx.listener(|this, _, _, cx| this.save_daily_preferences(cx))),
            );
        panel = panel.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    secondary_button("daily-prev-month", "Previous month", self.theme)
                        .on_click(cx.listener(|this, _, _, cx| this.shift_daily_month(-1, cx))),
                )
                .child(div().text_sm().child(format!(
                    "{:04}-{:02}",
                    self.daily_calendar_year, self.daily_calendar_month
                )))
                .child(
                    secondary_button("daily-next-month", "Next month", self.theme)
                        .on_click(cx.listener(|this, _, _, cx| this.shift_daily_month(1, cx))),
                ),
        );
        if let Some(cells) = calendar_month(
            self.daily_calendar_year as u16,
            self.daily_calendar_month as u8,
        ) {
            panel = panel.child(div().flex().children(
                ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"].map(|day| {
                    div()
                        .w(px(78.0))
                        .text_xs()
                        .text_color(self.theme.muted)
                        .child(day)
                }),
            ));
            for week in cells.chunks(7) {
                let mut row = div().flex().gap(px(3.0));
                for date in week {
                    row = if let Some(date) = date {
                        let date = *date;
                        row.child(
                            div().w(px(75.0)).child(
                                secondary_button(
                                    ("daily-date", usize::from(date.day)),
                                    date.day.to_string(),
                                    self.theme,
                                )
                                .on_click(cx.listener(
                                    move |this, _, window, cx| {
                                        this.open_daily_date(date.to_string(), window, cx)
                                    },
                                )),
                            ),
                        )
                    } else {
                        row.child(div().w(px(75.0)))
                    };
                }
                panel = panel.child(row);
            }
        }
        panel = panel.child(
            div()
                .flex()
                .justify_between()
                .child(div().text_sm().child("Unfinished daily tasks"))
                .child(
                    secondary_button("daily-refresh", "Refresh", self.theme)
                        .on_click(cx.listener(|this, _, _, cx| this.refresh_daily_tasks(cx))),
                ),
        );
        if self.daily_loading {
            panel = panel.child(div().text_sm().child("Loading daily tasks..."));
        } else if self.daily_tasks.is_empty() {
            panel = panel.child(
                div()
                    .text_sm()
                    .text_color(self.theme.muted)
                    .child("No unfinished tasks in daily notes."),
            );
        }
        for (index, task) in self.daily_tasks.iter().enumerate() {
            let complete = task.clone();
            let note = task.note.clone();
            let line = task.line;
            panel = panel.child(
                div()
                    .flex()
                    .gap(px(8.0))
                    .items_center()
                    .child(
                        secondary_button(("daily-complete", index), "Complete", self.theme)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.complete_daily_task(complete.clone(), cx)
                            })),
                    )
                    .child(
                        secondary_button(
                            ("daily-task", index),
                            format!("{}  -  {}", task.date, task.text),
                            self.theme,
                        )
                        .on_click(cx.listener(
                            move |this, _, window, cx| {
                                this.dismiss_modal(window, cx);
                                this.open_note(note.clone(), true, window, cx);
                                if let Some(editor) =
                                    this.editor_for_tab_key(&TabKey::Note(note.clone()))
                                {
                                    editor.update(cx, |editor, cx| {
                                        editor.scroll_to_line(line.saturating_sub(1));
                                        cx.notify();
                                    });
                                }
                            },
                        )),
                    ),
            );
        }
        panel.into_any_element()
    }

    fn shift_daily_month(&mut self, direction: i32, cx: &mut Context<Self>) {
        if let Some(date) = DailyDate::new(
            self.daily_calendar_year as u16,
            self.daily_calendar_month as u8,
            1,
        )
        .and_then(|date| date.adjacent_month(direction))
        {
            self.daily_calendar_year = i32::from(date.0);
            self.daily_calendar_month = u32::from(date.1);
            cx.notify();
        }
    }
}
