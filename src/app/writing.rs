//! Coordinate editor requests with the workspace and its revision checks.
use super::*;

#[derive(Clone, Debug)]
pub struct Selection {
    pub note: NoteId,
    pub revision: u64,
    pub range: std::ops::Range<usize>,
    pub text: String,
}

pub(super) struct ClosedTab {
    pub load: u64,
    pub key: TabKey,
    pub position: Option<crate::persistence::NotePosition>,
    pub live_preview: bool,
}

impl NodusRoot {
    /// Post the worker immediately so shutdown can wait without polling a UI
    /// future. Workers never depend on foreground completion callbacks.
    pub(super) fn spawn_writing<T: Send + 'static>(
        &mut self,
        cx: &Context<Self>,
        work: impl std::future::Future<Output = T> + Send + 'static,
    ) -> gpui::Task<T> {
        self.writing_barriers.retain(|barrier| !barrier.is_closed());
        let (done, barrier) = async_channel::bounded::<()>(1);
        self.writing_barriers.push(barrier);
        cx.background_executor().spawn(async move {
            let _done = done;
            work.await
        })
    }

    pub(super) fn insert_template_action(
        &mut self,
        _: &InsertTemplate,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(selection) = self.writing_selection(cx) else {
            self.push_toast(
                ToastKind::Info,
                "Open an editable note to insert a template",
                cx,
            );
            return;
        };
        self.modal_field = None;
        self.modal_subscription = None;
        self.modal = Some(ModalKind::InsertTemplate { selection });
        window.focus(&self.modal_focus);
        cx.notify();
    }

    pub(super) fn insert_selected_template(
        &mut self,
        selection: Selection,
        template: &LoadedTemplate,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let applied = self.editor_can_write(&selection.note)
            && self
                .editor_for_tab_key(&TabKey::Note(selection.note.clone()))
                .is_some_and(|editor| {
                    editor.update(cx, |editor, cx| {
                        editor.replace_if_current(
                            selection.revision,
                            selection.range,
                            &template.contents,
                            cx,
                        )
                    })
                });
        self.dismiss_modal(window, cx);
        if !applied {
            self.push_toast(
                ToastKind::Info,
                "The note or selection changed. Choose the insertion point again.",
                cx,
            );
        }
    }

    pub(super) fn edit_reading_block(
        &mut self,
        note: &NoteId,
        block: usize,
        pane: usize,
        revision: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let pane = if pane == 0 {
            SplitPane::Primary
        } else {
            SplitPane::Secondary
        };
        if self.pane_tabs.active(pane).and_then(TabKey::note) != Some(note) {
            return;
        }
        let Some(editor) = self.editor_for_tab_key(&TabKey::Note(note.clone())) else {
            return;
        };
        if editor.read(cx).revision() != revision {
            return;
        }
        let Some(offset) = editor
            .read(cx)
            .reading_document()
            .source_offsets
            .get(block)
            .copied()
        else {
            return;
        };
        let view = if editor.read(cx).is_live_preview() {
            EditorMode::LivePreview
        } else {
            EditorMode::Source
        };
        self.pane_tabs.focus_pane(pane);
        self.select_document_view(view, window, cx);
        editor.update(cx, |editor, cx| editor.reveal_source_offset(offset, cx));
        self.focus_active_editor(window, cx);
    }

    pub(super) fn handle_editor_event(
        &mut self,
        note: &NoteId,
        editor: &Entity<NoteEditor>,
        event: &EditorEvent,
        cx: &mut Context<Self>,
    ) {
        match event {
            EditorEvent::Edited => self.schedule_autosave(note.clone(), cx),
            EditorEvent::Suggest(request) => {
                let Some(runtime) = &self.runtime else { return };
                let index = runtime.index.clone();
                let note = note.clone();
                let request = request.clone();
                let revision = editor.read(cx).revision();
                let editor = editor.downgrade();
                let load = self.load_request;
                let live_source = request.query.split_once('#').and_then(|(target, _)| {
                    let destination = if target.is_empty() {
                        Some(note.clone())
                    } else {
                        match index.resolve(target) {
                            crate::backlinks::LinkResolution::Note(note) => Some(note),
                            _ => None,
                        }
                    }?;
                    self.editor_for_tab_key(&TabKey::Note(destination))
                        .map(|editor| editor.read(cx).source_snapshot())
                });
                cx.spawn(async move |weak, cx| {
                    let task_request = request.clone();
                    let suggestions = cx
                        .background_executor()
                        .spawn(async move {
                            let live_source = live_source.map(|lines| {
                                lines
                                    .iter()
                                    .map(|line| line.as_str())
                                    .collect::<Vec<_>>()
                                    .join("\n")
                            });
                            crate::notes::link_completion::suggestions(
                                &index,
                                &note,
                                &task_request,
                                live_source.as_deref(),
                            )
                        })
                        .await;
                    let _ = weak.update(cx, |this, cx| {
                        if this.load_request == load {
                            let _ = editor.update(cx, |editor, cx| {
                                editor.set_writing_suggestions(revision, request, suggestions, cx)
                            });
                        }
                    });
                })
                .detach();
            }
            EditorEvent::CreateLinkedNote {
                title,
                request,
                revision,
            } => {
                let Some((parent, title)) = crate::notes::link_completion::new_destination(title)
                else {
                    return;
                };
                if !self.editor_can_write(note) {
                    return;
                }
                let Some(runtime) = &self.runtime else { return };
                let root = runtime.workspace.root().to_path_buf();
                let lease = runtime.lease.clone();
                let load = self.load_request;
                let source_note = note.clone();
                let request = request.clone();
                let revision = *revision;
                let editor = editor.downgrade();
                let work = self.spawn_writing(cx, async move {
                    let _lease = lease;
                    let contents = format!("# {}\n\n", title.trim_end_matches(".md"));
                    let note = create_note_with_contents(&root, &parent, &title, &contents)?;
                    Ok::<_, anyhow::Error>((note, contents))
                });
                cx.spawn(async move |weak,cx| {
                    let result = work.await;
                    let _ = weak.update(cx, |this,cx| {
                        if this.load_request != load { return; }
                        match result {
                            Ok((note,contents)) => {
                                if let Some(runtime) = &mut this.runtime { runtime.add_note(note.clone(), &contents); }
                                let target = this.runtime.as_ref().map(|runtime| crate::notes::link_completion::resolved_target(&runtime.index,&note)).unwrap_or_else(|| note.to_string());
                                let applied = this.editor_can_write(&source_note) && editor.update(cx, |editor,cx| editor.complete_created_link(revision,&request,&target,cx)).unwrap_or(false);
                                if !applied { this.push_toast(ToastKind::Info,format!("Created {note}. The source changed, so its text was kept."),cx); }
                                this.refresh_workspace_sync(cx);
                            }
                            Err(error) => this.push_toast(ToastKind::Error, format!("Could not create linked note: {error}"),cx),
                        }
                    });
                }).detach();
            }
            EditorEvent::PasteImage(image) => {
                self.attach_images(note, editor, Vec::new(), Some(image.clone()), cx)
            }
            EditorEvent::ContextMenu(position) => {
                if self.modal.is_none() && self.editor_can_write(note) {
                    self.pane_tabs.focus_key(&TabKey::Note(note.clone()));
                    self.popup_menu = Some(PopupMenu::editor(note.clone(), *position));
                    cx.notify();
                }
            }
        }
    }

    pub(super) fn dispatch_writing_action(
        &mut self,
        action: Box<dyn gpui::Action>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .active_note()
            .is_some_and(|note| self.editor_can_write(note))
        {
            self.focus_active_editor(window, cx);
            window.dispatch_action(action, cx);
        } else {
            self.push_toast(ToastKind::Info, "Open an editable note first", cx);
        }
    }

    pub(super) fn editor_can_write(&self, note: &NoteId) -> bool {
        !self.scanning
            && self.open_tabs.iter().filter_map(TabItem::note).any(|tab| {
                &tab.note == note && !tab.reading && !tab.disk_missing && tab.conflict.is_none()
            })
    }

    fn writing_selection(&self, cx: &App) -> Option<Selection> {
        let note = self.active_note()?.clone();
        if !self.editor_can_write(&note) {
            return None;
        }
        let editor = self.editor_for_tab_key(&TabKey::Note(note.clone()))?;
        let editor = editor.read(cx);
        if editor.is_composing() {
            return None;
        }
        let range = editor.selection();
        Some(Selection {
            note,
            revision: editor.revision(),
            text: editor.text()[range.clone()].to_owned(),
            range,
        })
    }

    pub(super) fn insert_link_action(
        &mut self,
        _: &InsertLink,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(selection) = self.writing_selection(cx) else {
            self.push_toast(
                ToastKind::Info,
                "Open an editable note to insert a link",
                cx,
            );
            return;
        };
        self.open_text_modal(
            ModalKind::InsertLink { selection },
            "URL or local Markdown path…",
            "",
            false,
            window,
            cx,
        );
    }

    pub(super) fn extract_selection_action(
        &mut self,
        _: &ExtractSelection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(selection) = self
            .writing_selection(cx)
            .filter(|selection| !selection.text.trim().is_empty())
        else {
            self.push_toast(ToastKind::Info, "Select text in an editable note first", cx);
            return;
        };
        let title = capture_title(&selection.text);
        self.open_text_modal(
            ModalKind::ExtractNote { selection },
            "Title for the new note…",
            &title,
            true,
            window,
            cx,
        );
    }

    pub(super) fn submit_insert_link(
        &mut self,
        selection: Selection,
        destination: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(link) = crate::notes::writing::markdown_link(&selection.text, destination) else {
            self.push_toast(ToastKind::Info, "Enter a URL or a local Markdown path", cx);
            return;
        };
        let applied = self.editor_can_write(&selection.note)
            && self
                .editor_for_tab_key(&TabKey::Note(selection.note.clone()))
                .is_some_and(|editor| {
                    editor.update(cx, |editor, cx| {
                        editor.replace_if_current(selection.revision, selection.range, &link, cx)
                    })
                });
        self.dismiss_modal(window, cx);
        if !applied {
            self.push_toast(
                ToastKind::Info,
                "The note or selection changed. Select the text again.",
                cx,
            );
        }
    }

    pub(super) fn submit_extract_note(
        &mut self,
        selection: Selection,
        title: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !crate::notes::link_completion::valid_new_title(title) {
            self.push_toast(
                ToastKind::Info,
                "Enter a note title without link delimiters or path separators",
                cx,
            );
            return;
        }
        if !self.editor_can_write(&selection.note) {
            return;
        }
        let Some(editor) = self.editor_for_tab_key(&TabKey::Note(selection.note.clone())) else {
            return;
        };
        if editor.read(cx).revision() != selection.revision
            || editor.read(cx).selection() != selection.range
        {
            self.dismiss_modal(window, cx);
            self.push_toast(
                ToastKind::Info,
                "The note or selection changed. Select the text again.",
                cx,
            );
            return;
        }
        let Some(runtime) = &self.runtime else { return };
        let root = runtime.workspace.root().to_path_buf();
        let lease = runtime.lease.clone();
        let load = self.load_request;
        let title = title.trim().to_owned();
        let parent = selection.note.parent().unwrap_or_default();
        let editor = editor.downgrade();
        self.dismiss_modal(window, cx);
        let text = selection.text;
        let work = self.spawn_writing(cx, async move {
            let _lease = lease;
            let note = create_note_with_contents(&root, &parent, &title, &text)?;
            Ok::<_, anyhow::Error>((note, text))
        });
        cx.spawn(async move |weak,cx| {
            let result = work.await;
            let _ = weak.update(cx, |this,cx| {
                if this.load_request != load { return; }
                match result {
                    Ok((note,text)) => {
                        if let Some(runtime) = &mut this.runtime { runtime.add_note(note.clone(),&text); }
                        let target = this.runtime.as_ref().map(|runtime| crate::notes::link_completion::resolved_target(&runtime.index,&note)).unwrap_or_else(|| note.to_string());
                        let link = format!("[[{target}]]");
                        let applied = this.editor_can_write(&selection.note) && editor.update(cx, |editor,cx| editor.replace_if_current(selection.revision,selection.range,&link,cx)).unwrap_or(false);
                        this.refresh_workspace_sync(cx);
                        this.push_toast(ToastKind::Success,if applied { format!("Extracted into {note}. Undo restores the selected text and keeps the new note.") }
                            else { format!("Created {note}. The source changed, so its text was kept.") },cx);
                    }
                    Err(error) => this.push_toast(ToastKind::Error,format!("Could not extract note: {error}"),cx),
                }
            });
        }).detach();
    }

    pub(super) fn reopen_closed_tab(
        &mut self,
        _: &ReopenClosedTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        while let Some(closed) = self.closed_tabs.pop() {
            if closed.load != self.load_request {
                continue;
            }
            match closed.key {
                TabKey::Note(note) => {
                    let reading = closed
                        .position
                        .is_some_and(|position| position.mode == Some(EditorMode::Reading));
                    self.open_note_then(
                        note.clone(),
                        reading,
                        true,
                        window,
                        cx,
                        move |this, _, cx| {
                            if let Some(editor) =
                                this.editor_for_tab_key(&TabKey::Note(note.clone()))
                            {
                                editor.update(cx, |editor, cx| {
                                    editor.set_live_preview(closed.live_preview, cx)
                                });
                            }
                            if let Some(position) = closed.position {
                                this.restore_editor_positions(
                                    std::collections::BTreeMap::from([(note, position)]),
                                    cx,
                                );
                            }
                        },
                    );
                }
                TabKey::Image(path) => self.open_image(&path, window, cx),
            }
            return;
        }
        self.push_toast(
            ToastKind::Info,
            "No recently closed tabs in this workspace",
            cx,
        );
    }
}

/// A short portable title, used only for newly created captures and extracts.
pub(super) fn capture_title(text: &str) -> String {
    let title: String = text
        .lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("Capture")
        .trim_start_matches(['#', ' ', '-', '>'])
        .chars()
        .filter(|ch| {
            !ch.is_control()
                && !['<', '>', ':', '"', '/', '\\', '|', '?', '*', '[', ']', '#'].contains(ch)
        })
        .take(64)
        .collect();
    let title = title.trim().trim_end_matches(['.', ' ']);
    if crate::notes::link_completion::valid_new_title(title) {
        title.into()
    } else {
        "Capture".into()
    }
}
