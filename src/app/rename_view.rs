use super::*;
use crate::note_rename::{RenamePlan, apply_plan, build_plan, build_plan_to};

enum NoteDestination {
    Title(String),
    Path(NoteId),
}

impl NodusRoot {
    pub(super) fn show_note_rename(
        &mut self,
        note: NoteId,
        new_name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.prepare_note_change(note, NoteDestination::Title(new_name), window, cx);
    }

    pub(super) fn show_note_move(
        &mut self,
        note: NoteId,
        destination: NoteId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.prepare_note_change(note, NoteDestination::Path(destination), window, cx);
    }

    fn prepare_note_change(
        &mut self,
        note: NoteId,
        destination: NoteDestination,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.rename_busy {
            return;
        }
        let dirty: Vec<_> = self
            .open_tabs
            .iter()
            .filter(|tab| tab.is_dirty(cx))
            .filter_map(|tab| tab.note().map(|tab| tab.note.clone()))
            .collect();
        for note in dirty {
            if !self.save_note(&note, cx) {
                return;
            }
        }
        let Some(runtime) = &self.runtime else {
            return;
        };
        let root = runtime.workspace.root().to_path_buf();
        let index = runtime.index.clone();
        let lease = runtime.lease.clone();
        self.rename_generation = self.rename_generation.wrapping_add(1);
        let generation = self.rename_generation;
        self.rename_busy = true;
        self.dismiss_modal(window, cx);
        self.push_toast(
            ToastKind::Info,
            "Preparing rename and incoming-link preview...",
            cx,
        );
        cx.spawn(async move |weak, cx| {
            let _lease = lease;
            let work_root = root.clone();
            let result = cx
                .background_executor()
                .spawn(async move {
                    match destination {
                        NoteDestination::Title(name) => {
                            build_plan(&work_root, index.links(), &note, &name)
                        }
                        NoteDestination::Path(new) => {
                            build_plan_to(&work_root, index.links(), &note, &new)
                        }
                    }
                })
                .await;
            let _ = weak.update(cx, |this, cx| {
                if this.rename_generation != generation
                    || this
                        .runtime
                        .as_ref()
                        .is_none_or(|runtime| runtime.workspace.root() != root)
                {
                    return;
                }
                this.rename_busy = false;
                match result {
                    Ok(plan) => {
                        this.modal = Some(ModalKind::RenamePreview { plan });
                        cx.notify();
                    }
                    Err(error) => this.push_toast(
                        ToastKind::Error,
                        format!("Could not prepare rename: {error}"),
                        cx,
                    ),
                }
            });
        })
        .detach();
    }

    pub(super) fn render_rename_preview(
        &self,
        plan: RenamePlan,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut panel=self.panel_shell("Rename or move note",format!("{} -> {}",plan.old,plan.new),cx)
            .child(div().text_sm().text_color(self.theme.fg).child(format!("{} links in {} notes will be updated. Aliases, headings, and embeds are preserved.",plan.link_count(),plan.edits.iter().filter(|edit|edit.links>0).count())))
            .child(div().text_xs().text_color(self.theme.muted).child("Changed files are checked again before applying. Existing note history keeps the original contents."));
        if plan.old.parent() != plan.new.parent() {
            panel = panel.child(div().text_xs().text_color(self.theme.muted).child("This updates WikiLinks. Relative Markdown links and image paths are unchanged; review them after moving."));
        }
        for (index, edit) in plan.edits.iter().filter(|edit| edit.links > 0).enumerate() {
            let note = edit.note.clone();
            panel = panel
                .child(
                    secondary_button(
                        ("rename-affected", index),
                        format!("{} ({} links)", edit.note, edit.links),
                        self.theme,
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.dismiss_modal(window, cx);
                        this.open_note(note.clone(), true, window, cx);
                    })),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(self.theme.muted)
                        .child(edit.updated.chars().take(240).collect::<String>()),
                );
        }
        panel
            .child(
                primary_button(
                    "rename-apply",
                    if self.rename_busy {
                        "Renaming..."
                    } else {
                        "Apply and update links"
                    },
                    self.theme,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.apply_note_rename(plan.clone(), window, cx)
                })),
            )
            .into_any_element()
    }

    fn apply_note_rename(&mut self, plan: RenamePlan, window: &mut Window, cx: &mut Context<Self>) {
        if self.rename_busy {
            return;
        }
        let dirty: Vec<_> = self
            .open_tabs
            .iter()
            .filter(|tab| tab.is_dirty(cx))
            .filter_map(|tab| tab.note().map(|tab| tab.note.clone()))
            .collect();
        for note in dirty {
            if !self.save_note(&note, cx) {
                return;
            }
        }
        let Some(runtime) = &self.runtime else {
            return;
        };
        let root = runtime.workspace.root().to_path_buf();
        let history = runtime.history.clone();
        let lease = runtime.lease.clone();
        self.rename_generation = self.rename_generation.wrapping_add(1);
        let generation = self.rename_generation;
        self.rename_busy = true;
        let handle = window.window_handle();
        cx.notify();
        cx.spawn(async move |weak, cx| {
            let _lease = lease;
            let work_root = root.clone();
            let work_plan = plan.clone();
            let result = cx
                .background_executor()
                .spawn(async move { apply_plan(&work_root, &work_plan, &history) })
                .await;
            let _ = handle.update(cx, |_, window, cx| {
                let _ = weak.update(cx, |this, cx| {
                    if this.rename_generation != generation
                        || this
                            .runtime
                            .as_ref()
                            .is_none_or(|runtime| runtime.workspace.root() != root)
                    {
                        return;
                    }
                    this.rename_busy = false;
                    match result {
                        Ok(()) => {
                            let renamed_editor = this.open_tabs.iter().find_map(|tab| match tab {
                                TabItem::Note(tab) if tab.note == plan.old => tab.editor.clone(),
                                _ => None,
                            });
                            let mut replacement_subscription =
                                renamed_editor.as_ref().map(|editor| {
                                    let note = plan.new.clone();
                                    cx.subscribe(editor, move |this, _, event: &EditorEvent, cx| {
                                        if matches!(event, EditorEvent::Edited) {
                                            this.schedule_autosave(note.clone(), cx);
                                        }
                                    })
                                });
                            for tab in &mut this.open_tabs {
                                let Some(tab) = tab.note_mut() else {
                                    continue;
                                };
                                let Some(edit) =
                                    plan.edits.iter().find(|edit| edit.note == tab.note)
                                else {
                                    continue;
                                };
                                if tab.note == plan.old {
                                    tab.note = plan.new.clone();
                                    tab.editor_subscription = replacement_subscription.take();
                                }
                                if let Some(editor) = &tab.editor {
                                    if editor.read(cx).is_dirty() {
                                        tab.conflict = Some(ConflictState {
                                            disk_text: edit.updated.clone(),
                                        });
                                    } else {
                                        editor.update(cx, |editor, cx| {
                                            editor.reload(edit.updated.clone());
                                            editor.mark_saved();
                                            cx.notify();
                                        });
                                        tab.disk_revision = content_revision(&edit.updated);
                                        tab.disk_mtime =
                                            modified_time(&tab.note.to_absolute(&root));
                                        tab.conflict = None;
                                    }
                                }
                            }
                            let old_key = TabKey::Note(plan.old.clone());
                            let new_key = TabKey::Note(plan.new.clone());
                            for key in [
                                &mut this.active_tab,
                                &mut this.split_primary,
                                &mut this.split_secondary,
                            ] {
                                if key.as_ref() == Some(&old_key) {
                                    *key = Some(new_key.clone());
                                }
                            }
                            this.history.rename_note(&plan.old, &plan.new);
                            this.selected_entry = Some(plan.new.as_path().to_path_buf());
                            if let Ok(mut state) = this.persisted.lock() {
                                if let Some(bookmarks) = state
                                    .bookmarks
                                    .get_mut(&crate::persistence::workspace_key(&root))
                                {
                                    for bookmark in bookmarks {
                                        bookmark
                                            .rename_prefix(plan.old.as_path(), plan.new.as_path());
                                    }
                                }
                            }
                            this.dismiss_modal(window, cx);
                            this.refresh_workspace_sync(cx);
                            this.save_session_state(cx);
                            this.open_note(plan.new.clone(), true, window, cx);
                            this.push_toast(
                                ToastKind::Success,
                                format!("Renamed note and updated {} links", plan.link_count()),
                                cx,
                            );
                        }
                        Err(error) => this.push_toast(ToastKind::Error, error.to_string(), cx),
                    }
                    cx.notify();
                });
            });
        })
        .detach();
    }
}
