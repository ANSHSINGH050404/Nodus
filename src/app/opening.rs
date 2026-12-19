//! Read and prepare new notes away from the foreground. Only the latest
//! navigation request may publish an editor or run its reveal continuation.
use super::*;
use std::time::SystemTime;

pub(super) struct LoadedNote {
    pub prepared: editor::PreparedEditor,
    pub mtime: Option<SystemTime>,
    pub revision: [u8; 32],
}

impl LoadedNote {
    pub(super) fn read(path: &Path) -> anyhow::Result<Self> {
        let started = Instant::now();
        let text = read_note(path)?;
        crate::diagnostics::record_timing("note_read", started.elapsed(), None);
        let mtime = modified_time(path);
        let revision = content_revision(&text);
        Ok(Self {
            prepared: editor::PreparedEditor::new(text),
            mtime,
            revision,
        })
    }
}

impl NodusRoot {
    pub(super) fn open_note_then(
        &mut self,
        note: NoteId,
        reading: bool,
        record_history: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
        after: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) {
        if record_history {
            self.remember_navigation_position(cx);
        }
        self.hide_sidebar_overlay();
        self.plugins.leave_market();
        self.graph_open = false;
        self.note_open_request = self.note_open_request.wrapping_add(1);
        if self
            .open_tabs
            .iter()
            .any(|tab| tab.key() == TabKey::Note(note.clone()))
        {
            self.open_note_internal(note, reading, record_history, cx);
            after(self, window, cx);
            self.focus_active_editor(window, cx);
            self.save_session_state(cx);
            cx.notify();
            return;
        }
        let Some(runtime) = &self.runtime else {
            return;
        };
        let path = runtime.workspace.note_path(&note);
        let root = runtime.workspace.root().to_path_buf();
        let lease = runtime.lease.clone();
        let load_request = self.load_request;
        let request = self.note_open_request;
        let pane = self.pane_tabs.focused();
        let active = self.active_tab_key().cloned();
        let window_handle = window.window_handle();
        cx.spawn(async move |weak, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let _lease = lease;
                    LoadedNote::read(&path)
                })
                .await;
            let _ = window_handle.update(cx, |_, window, cx| {
                let _ = weak.update(cx, |this, cx| {
                    if this.modal.is_some()
                        || this.graph_open
                        || this.plugins.market
                        || request != this.note_open_request
                        || load_request != this.load_request
                        || this
                            .runtime
                            .as_ref()
                            .is_none_or(|r| r.workspace.root() != root)
                        || this.pane_tabs.focused() != pane
                        || this.active_tab_key() != active.as_ref()
                    {
                        cx.background_executor()
                            .spawn(async move {
                                drop(result);
                            })
                            .detach();
                        return;
                    }
                    match result {
                        Ok(loaded) => {
                            this.prepared_note = Some((note.clone(), loaded));
                            this.open_note_internal(note, reading, record_history, cx);
                            after(this, window, cx);
                            this.focus_active_editor(window, cx);
                            this.save_session_state(cx);
                            cx.notify();
                        }
                        Err(error) => this.push_toast(
                            ToastKind::Error,
                            format!("Cannot open {note}: {error}"),
                            cx,
                        ),
                    }
                });
            });
        })
        .detach();
    }
}
