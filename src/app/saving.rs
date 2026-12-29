//! Foreground ownership of a serialized background autosave.
use super::*;
use crate::workspace::save::{SaveError, SaveRequest, SavedNote};
use std::sync::mpsc;

pub(super) struct PendingSave {
    note: NoteId,
    root: PathBuf,
    load_request: u64,
    editor: Entity<NoteEditor>,
    editor_revision: u64,
    expected_revision: [u8; 32],
    reply: mpsc::Receiver<Result<SavedNote, SaveError>>,
}

impl NodusRoot {
    pub(super) fn start_autosave(&mut self, note: &NoteId, cx: &mut Context<Self>) {
        if self.pending_save.is_some() || self.syncing {
            return;
        }
        let Some(tab) = self
            .open_tabs
            .iter()
            .filter_map(TabItem::note)
            .find(|t| &t.note == note)
        else {
            return;
        };
        let Some(editor) = &tab.editor else {
            return;
        };
        if !editor.read(cx).is_dirty() || editor.read(cx).is_composing() || tab.disk_missing {
            return;
        }
        if tab.conflict.is_some() {
            // Reuse the existing explicit conflict presentation; no I/O here.
            self.save_note(note, cx);
            return;
        }
        let Some(runtime) = &self.runtime else {
            return;
        };
        let request = SaveRequest {
            root: runtime.workspace.root().to_path_buf(),
            note: note.clone(),
            text: editor.read(cx).text().to_owned(),
            expected_revision: tab.disk_revision,
            history: runtime.history.clone(),
            index: runtime.index.clone(),
        };
        let (send, reply) = mpsc::channel();
        let lease = runtime.lease.clone();
        self.pending_save = Some(PendingSave {
            note: note.clone(),
            root: runtime.workspace.root().to_path_buf(),
            load_request: self.load_request,
            editor: editor.clone(),
            editor_revision: editor.read(cx).revision(),
            expected_revision: tab.disk_revision,
            reply,
        });
        self.save_generation = self.save_generation.wrapping_add(1);
        // Start immediately, before publishing a foreground completion task.
        // A synchronous close can join this job even before that task is polled.
        let work = cx.background_executor().spawn(async move {
            let _lease = lease;
            let _ = send.send(request.run());
        });
        cx.spawn(async move |weak, cx| {
            work.await;
            let _ = weak.update(cx, |this, cx| {
                this.finish_pending_save(false, cx);
            });
        })
        .detach();
    }

    pub(super) fn finish_pending_save(&mut self, wait: bool, cx: &mut Context<Self>) -> bool {
        let Some(pending) = &self.pending_save else {
            return true;
        };
        let result = if wait {
            pending
                .reply
                .recv()
                .unwrap_or_else(|_| Err(SaveError::Storage(anyhow::anyhow!("Save worker stopped"))))
        } else {
            match pending.reply.try_recv() {
                Ok(result) => result,
                Err(mpsc::TryRecvError::Empty) => return true,
                Err(mpsc::TryRecvError::Disconnected) => {
                    Err(SaveError::Storage(anyhow::anyhow!("Save worker stopped")))
                }
            }
        };
        let pending = self.pending_save.take().unwrap();
        self.save_generation = self.save_generation.wrapping_add(1);
        if pending.load_request != self.load_request
            || self
                .runtime
                .as_ref()
                .is_none_or(|r| r.workspace.root() != pending.root)
        {
            cx.background_executor()
                .spawn(async move {
                    drop(result);
                })
                .detach();
            return true;
        }
        let success = self.apply_autosave(pending, result, cx);
        if std::mem::take(&mut self.refresh_after_save) {
            self.refresh_workspace_sync(cx);
        }
        cx.notify();
        success
    }

    fn apply_autosave(
        &mut self,
        pending: PendingSave,
        result: Result<SavedNote, SaveError>,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(tab) = self
            .open_tabs
            .iter_mut()
            .filter_map(TabItem::note_mut)
            .find(|t| {
                t.note == pending.note
                    && t.editor
                        .as_ref()
                        .is_some_and(|e| e.entity_id() == pending.editor.entity_id())
            })
        else {
            return false;
        };
        match result {
            Ok(saved) => {
                // Never overwrite state installed by an external reload or restore.
                if tab.disk_revision != pending.expected_revision || tab.disk_missing {
                    cx.background_executor()
                        .spawn(async move {
                            drop(saved);
                        })
                        .detach();
                    self.refresh_after_save = true;
                    return false;
                }
                tab.disk_revision = saved.revision;
                tab.disk_mtime = saved.mtime;
                tab.conflict = None;
                let unchanged = pending.editor.update(cx, |editor, cx| {
                    let saved = editor.mark_saved_if_revision(pending.editor_revision);
                    cx.notify();
                    saved
                });
                if unchanged {
                    tab.last_edit_at = None;
                }
                let runtime = self.runtime.as_mut().unwrap();
                if runtime.index.revision_token() == saved.base_index {
                    runtime.developer.update_links(&pending.note, &saved.links);
                    let old = std::mem::replace(&mut runtime.index, saved.index);
                    cx.background_executor()
                        .spawn(async move {
                            drop(old);
                        })
                        .detach();
                } else {
                    // Another edit/add/refresh won while the worker retained its
                    // snapshot. Rebuild from disk rather than lose its changes.
                    self.refresh_after_save = true;
                    cx.background_executor()
                        .spawn(async move {
                            drop(saved);
                        })
                        .detach();
                }
                if unchanged {
                    self.clear_journal_draft(&pending.note, cx);
                }
                true
            }
            Err(SaveError::Conflict(disk_text)) => {
                tab.conflict = Some(ConflictState {
                    disk_text: disk_text.clone(),
                });
                self.modal = Some(ModalKind::ExternalConflict {
                    note: pending.note,
                    disk_text,
                    local_text: pending.editor.read(cx).text().to_owned(),
                });
                false
            }
            Err(SaveError::Storage(error)) => {
                self.push_toast(
                    ToastKind::Error,
                    format!("Could not save {}: {error}", pending.note),
                    cx,
                );
                false
            }
        }
    }
}
