use super::*;
use crate::recovery::{DraftInfo, RecoveryStore, TrashInfo};
use std::sync::mpsc;

pub(crate) enum RecoveryJournalJob {
    Capture {
        lease: std::sync::Arc<WorkspaceLease>,
        workspace: PathBuf,
        note: NoteId,
        contents: String,
    },
    Clear {
        lease: std::sync::Arc<WorkspaceLease>,
        workspace: PathBuf,
        note: NoteId,
    },
    List {
        workspace: PathBuf,
        reply: mpsc::Sender<anyhow::Result<(Vec<DraftInfo>, Vec<TrashInfo>)>>,
    },
}

pub(super) fn start_journal_worker() -> mpsc::Sender<RecoveryJournalJob> {
    let (sender, receiver) = mpsc::channel();
    std::thread::Builder::new()
        .name("nodus-recovery".into())
        .spawn(move || {
            for job in receiver {
                let result: anyhow::Result<()> = (|| {
                    match job {
                        RecoveryJournalJob::Capture {
                            lease: _lease,
                            workspace,
                            note,
                            contents,
                        } => {
                            let store = RecoveryStore::for_workspace(&workspace)?;
                            store.capture_current_draft(&note, &contents)?;
                        }
                        RecoveryJournalJob::Clear {
                            lease: _lease,
                            workspace,
                            note,
                        } => RecoveryStore::for_workspace(&workspace)?.discard_note_draft(&note)?,
                        RecoveryJournalJob::List { workspace, reply } => {
                            let result = (|| {
                                let store = RecoveryStore::for_workspace(&workspace)?;
                                Ok((store.list_drafts()?, store.list_trash()?))
                            })();
                            let _ = reply.send(result);
                        }
                    }
                    Ok(())
                })();
                if let Err(error) = result {
                    eprintln!("Nodus recovery journal: {error:#}");
                }
            }
        })
        .expect("could not start recovery journal worker");
    sender
}

impl NodusRoot {
    pub(super) fn journal_draft(&mut self, note: NoteId, cx: &mut Context<Self>) {
        let Some(runtime) = self.runtime.as_ref() else {
            return;
        };
        let Some(editor) = self.open_tabs.iter().find_map(|tab| match tab {
            TabItem::Note(tab) if tab.note == note => tab.editor.as_ref(),
            _ => None,
        }) else {
            return;
        };
        let contents = editor.read(cx).text().to_owned();
        if self
            .recovery_journal
            .send(RecoveryJournalJob::Capture {
                lease: runtime.lease.clone(),
                workspace: runtime.workspace.root().to_path_buf(),
                note,
                contents,
            })
            .is_err()
        {
            self.push_toast(
                ToastKind::Error,
                "Recovery journal unavailable; save your note explicitly",
                cx,
            );
        }
    }

    pub(super) fn clear_journal_draft(&self, note: &NoteId) {
        if let Some(runtime) = self.runtime.as_ref() {
            let _ = self.recovery_journal.send(RecoveryJournalJob::Clear {
                lease: runtime.lease.clone(),
                workspace: runtime.workspace.root().to_path_buf(),
                note: note.clone(),
            });
        }
    }

    pub(super) fn notify_recovery_available(&mut self, cx: &mut Context<Self>) {
        let Some((root, lease)) = self
            .runtime
            .as_ref()
            .map(|r| (r.workspace.root().to_path_buf(), r.lease.clone()))
        else {
            return;
        };
        cx.spawn(async move |weak, cx| {
            let _lease = lease;
            let task_root = root.clone();
            let result = cx.background_executor().spawn(async move {
                RecoveryStore::for_workspace(&task_root)?.list_drafts()
            }).await;
            let _ = weak.update(cx, |this, cx| {
                if !this.recovery_workspace_matches(&root) { return; }
                match result {
                    Ok(drafts) if !drafts.is_empty() => this.push_toast(ToastKind::Info, format!("{} unsaved draft(s) available. Open Recovery and Trash from the command palette.", drafts.len()), cx),
                    Err(e) => this.push_toast(ToastKind::Error, format!("Could not check recovery drafts: {e}"), cx),
                    _ => {}
                }
            });
        }).detach();
    }

    pub(super) fn show_recovery(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.push_toast(ToastKind::Info, "Loading Recovery and Trash…", cx);
        self.reload_recovery(cx);
    }

    fn reload_recovery(&mut self, cx: &mut Context<Self>) {
        let Some((root, lease)) = self
            .runtime
            .as_ref()
            .map(|r| (r.workspace.root().to_path_buf(), r.lease.clone()))
        else {
            return;
        };
        let (reply, receiver) = mpsc::channel();
        if self
            .recovery_journal
            .send(RecoveryJournalJob::List {
                workspace: root.clone(),
                reply,
            })
            .is_err()
        {
            self.push_toast(ToastKind::Error, "Recovery journal unavailable", cx);
            return;
        }
        cx.spawn(async move |weak, cx| {
            let _lease = lease;
            let result = cx
                .background_executor()
                .spawn(async move { receiver.recv().map_err(anyhow::Error::from).and_then(|r| r) })
                .await;
            let _ = weak.update(cx, |this, cx| {
                if !this.recovery_workspace_matches(&root) {
                    return;
                }
                match result {
                    Ok((drafts, trash)) => {
                        this.modal = Some(ModalKind::Recovery { drafts, trash });
                        cx.notify();
                    }
                    Err(error) => this.push_toast(
                        ToastKind::Error,
                        format!("Could not load recovery: {error}"),
                        cx,
                    ),
                }
            });
        })
        .detach();
    }

    fn recovery_workspace_matches(&self, root: &Path) -> bool {
        self.runtime
            .as_ref()
            .is_some_and(|r| r.workspace.root() == root)
    }

    pub(super) fn render_recovery(
        &self,
        drafts: Vec<DraftInfo>,
        trash: Vec<TrashInfo>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = self.theme;
        let mut panel=self.panel_shell("Recovery and Trash","Unsaved drafts restore as separate notes. Deleted entries stay here until explicitly removed.".into(),cx);
        panel = panel.child(
            div()
                .text_sm()
                .text_color(theme.fg)
                .child(format!("Unsaved drafts ({})", drafts.len())),
        );
        if drafts.is_empty() {
            panel = panel.child(
                div()
                    .text_xs()
                    .text_color(theme.muted)
                    .child("No unsaved drafts."),
            );
        }
        for draft in drafts {
            let preview = draft.clone();
            let discard = draft.id.clone();
            panel = panel.child(
                div()
                    .flex()
                    .justify_between()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex_1()
                            .text_sm()
                            .text_color(theme.fg)
                            .child(draft.note.to_string()),
                    )
                    .child(
                        secondary_button(
                            SharedString::from(format!("preview-draft-{}", draft.id)),
                            "Preview",
                            theme,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.preview_recovery_draft(preview.clone(), cx)
                        })),
                    )
                    .child(
                        secondary_button(
                            SharedString::from(format!("discard-draft-{}", draft.id)),
                            "Discard draft",
                            theme,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.remove_recovery_entry(discard.clone(), true, cx)
                        })),
                    ),
            );
        }
        panel = panel.child(
            div()
                .mt(px(12.0))
                .text_sm()
                .text_color(theme.fg)
                .child(format!("Deleted entries ({})", trash.len())),
        );
        if trash.is_empty() {
            panel = panel.child(
                div()
                    .text_xs()
                    .text_color(theme.muted)
                    .child("Nodus Trash is empty."),
            );
        }
        for entry in trash {
            let restore = entry.id.clone();
            let remove = entry.id.clone();
            panel = panel.child(
                div()
                    .flex()
                    .justify_between()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex_1()
                            .text_sm()
                            .text_color(theme.fg)
                            .child(entry.relative.display().to_string()),
                    )
                    .child(
                        secondary_button(
                            SharedString::from(format!("restore-trash-{}", entry.id)),
                            "Restore",
                            theme,
                        )
                        .on_click(cx.listener(
                            move |this, _, window, cx| {
                                this.restore_recovery_entry(restore.clone(), false, window, cx)
                            },
                        )),
                    )
                    .child(
                        secondary_button(
                            SharedString::from(format!("remove-trash-{}", entry.id)),
                            "Remove permanently",
                            theme,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.remove_recovery_entry(remove.clone(), false, cx)
                        })),
                    ),
            );
        }
        panel.into_any_element()
    }

    fn preview_recovery_draft(&mut self, draft: DraftInfo, cx: &mut Context<Self>) {
        let Some((root, lease)) = self
            .runtime
            .as_ref()
            .map(|r| (r.workspace.root().to_path_buf(), r.lease.clone()))
        else {
            return;
        };
        cx.spawn(async move |weak, cx| {
            let _lease = lease;
            let task_root = root.clone();
            let id = draft.id.clone();
            let note = draft.note.clone();
            let result = cx
                .background_executor()
                .spawn(async move {
                    let text = RecoveryStore::for_workspace(&task_root)?.read_draft(&id)?;
                    let disk = match std::fs::read_to_string(note.to_absolute(&task_root)) {
                        Ok(text) => text,
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
                        Err(e) => return Err(e.into()),
                    };
                    Ok::<_, anyhow::Error>((text, disk))
                })
                .await;
            let _ = weak.update(cx, |this, cx| {
                if !this.recovery_workspace_matches(&root) {
                    return;
                }
                match result {
                    Ok((text, disk_text)) => {
                        this.modal = Some(ModalKind::RecoveryPreview {
                            draft,
                            local_text: text.contents,
                            disk_text,
                            base_text: text.base_disk_contents,
                        });
                        cx.notify();
                    }
                    Err(e) => this.push_toast(
                        ToastKind::Error,
                        format!("Could not preview draft: {e}"),
                        cx,
                    ),
                }
            });
        })
        .detach();
    }

    pub(super) fn render_recovery_preview(
        &self,
        draft: DraftInfo,
        local_text: String,
        disk_text: String,
        base_text: String,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = self.theme;
        let id = draft.id.clone();
        let conflict = disk_text != base_text;
        self.panel_shell(
            "Recover unsaved draft",
            format!(
                "{} · {}",
                draft.note,
                if conflict {
                    "Original note changed since this draft"
                } else {
                    "Original note matches the draft's starting version"
                }
            ),
            cx,
        )
        .child(
            div()
                .text_xs()
                .text_color(theme.muted)
                .child("Restore creates a separate recovered note and preserves the original."),
        )
        .child(div().text_sm().text_color(theme.fg).child("Unsaved draft"))
        .child(
            div()
                .text_xs()
                .text_color(theme.fg)
                .child(recovery_excerpt(&local_text)),
        )
        .child(
            div()
                .text_sm()
                .text_color(theme.fg)
                .child("Current note on disk"),
        )
        .child(
            div()
                .text_xs()
                .text_color(theme.muted)
                .child(recovery_excerpt(&disk_text)),
        )
        .child(
            primary_button("restore-draft-copy", "Restore as separate note", theme).on_click(
                cx.listener(move |this, _, window, cx| {
                    this.restore_recovery_entry(id.clone(), true, window, cx)
                }),
            ),
        )
        .into_any_element()
    }

    fn restore_recovery_entry(
        &mut self,
        id: String,
        draft: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((root, lease)) = self
            .runtime
            .as_ref()
            .map(|r| (r.workspace.root().to_path_buf(), r.lease.clone()))
        else {
            return;
        };
        let window_handle = window.window_handle();
        self.dismiss_modal(window, cx);
        cx.spawn(async move |weak, cx| {
            let _lease = lease;
            let task_root = root.clone();
            let result = cx
                .background_executor()
                .spawn(async move {
                    let store = RecoveryStore::for_workspace(&task_root)?;
                    if draft {
                        store
                            .recover_draft(&id)
                            .map(|note| note.as_path().to_path_buf())
                    } else {
                        store.restore_trash(&id)
                    }
                })
                .await;
            let _ = window_handle.update(cx, |_, window, cx| {
                let _ = weak.update(cx, |this, cx| {
                    if !this.recovery_workspace_matches(&root) {
                        return;
                    }
                    match result {
                        Ok(relative) => {
                            this.refresh_workspace_sync(cx);
                            if let Some(note) =
                                NoteId::parse(&relative).filter(|note| note.is_markdown())
                            {
                                this.open_note(note, true, window, cx);
                            }
                            this.push_toast(
                                ToastKind::Success,
                                format!("Recovered {}", relative.display()),
                                cx,
                            );
                        }
                        Err(e) => this.push_toast(
                            ToastKind::Error,
                            format!("Recovery failed; saved recovery copy is retained: {e}"),
                            cx,
                        ),
                    }
                });
            });
        })
        .detach();
    }

    fn remove_recovery_entry(&mut self, id: String, draft: bool, cx: &mut Context<Self>) {
        let Some((root, lease)) = self
            .runtime
            .as_ref()
            .map(|r| (r.workspace.root().to_path_buf(), r.lease.clone()))
        else {
            return;
        };
        cx.spawn(async move |weak, cx| {
            let _lease = lease;
            let task_root = root.clone();
            let result = cx
                .background_executor()
                .spawn(async move {
                    let store = RecoveryStore::for_workspace(&task_root)?;
                    if draft {
                        store.discard_draft(&id)
                    } else {
                        store.delete_trash(&id)
                    }
                })
                .await;
            let _ = weak.update(cx, |this, cx| {
                if !this.recovery_workspace_matches(&root) {
                    return;
                }
                match result {
                    Ok(()) => this.reload_recovery(cx),
                    Err(e) => this.push_toast(
                        ToastKind::Error,
                        format!("Could not remove recovery entry: {e}"),
                        cx,
                    ),
                }
            });
        })
        .detach();
    }

    pub(super) fn trash_workspace_entry(
        &mut self,
        relative: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((root, lease)) = self
            .runtime
            .as_ref()
            .map(|r| (r.workspace.root().to_path_buf(), r.lease.clone()))
        else {
            return;
        };
        let affected: Vec<_> = self
            .open_tabs
            .iter()
            .filter_map(|tab| tab.note().map(|tab| tab.note.clone()))
            .filter(|note| note.as_path() == relative || note.as_path().starts_with(&relative))
            .collect();
        for note in &affected {
            if self
                .open_tabs
                .iter()
                .any(|tab| tab.key() == TabKey::Note(note.clone()) && tab.is_dirty(cx))
                && !self.save_note(note, cx)
            {
                return;
            }
        }
        self.dismiss_modal(window, cx);
        cx.spawn(async move |weak, cx| {
            let _lease = lease;
            let task_root = root.clone();
            let task_relative = relative.clone();
            let result = cx
                .background_executor()
                .spawn(async move {
                    RecoveryStore::for_workspace(&task_root)?.trash_entry(&task_relative)
                })
                .await;
            let _ = weak.update(cx, |this, cx| {
                if !this.recovery_workspace_matches(&root) {
                    return;
                }
                match result {
                    Ok(_) => {
                        let dirty_keys: Vec<_> = this
                            .open_tabs
                            .iter()
                            .filter(|tab| tab.is_dirty(cx))
                            .map(TabItem::key)
                            .collect();
                        let retained_dirty = dirty_keys.iter().any(|key| {
                            key.note().is_some_and(|note| {
                                note.as_path() == relative || note.as_path().starts_with(&relative)
                            })
                        });
                        this.open_tabs.retain(|tab| {
                            if dirty_keys.contains(&tab.key()) {
                                return true;
                            }
                            let path = match tab {
                                TabItem::Note(tab) => tab.note.as_path(),
                                TabItem::Image(tab) => &tab.relative,
                            };
                            path != relative && !path.starts_with(&relative)
                        });
                        if this
                            .active_tab
                            .as_ref()
                            .is_some_and(|key| !this.open_tabs.iter().any(|tab| &tab.key() == key))
                        {
                            this.active_tab = this.open_tabs.first().map(TabItem::key);
                        }
                        this.refresh_workspace_sync(cx);
                        this.save_session_state(cx);
                        this.push_toast(
                            if retained_dirty { ToastKind::Info } else { ToastKind::Success },
                            if retained_dirty { "Moved to Trash. Edits made during removal remain open and in draft recovery." } else { "Moved to Nodus Recovery and Trash" },
                            cx,
                        );
                    }
                    Err(e) => this.push_toast(
                        ToastKind::Error,
                        format!("Could not move to trash: {e}"),
                        cx,
                    ),
                }
            });
        })
        .detach();
    }
}

fn recovery_excerpt(text: &str) -> String {
    if text.is_empty() {
        return "(empty or missing note)".into();
    }
    let excerpt: String = text.chars().take(1800).collect();
    if text.chars().count() > 1800 {
        format!("{excerpt}\n… preview truncated")
    } else {
        excerpt
    }
}
