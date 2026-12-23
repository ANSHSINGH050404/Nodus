//! Image import and paste coordination. The note is edited only after a durable write.
use super::*;

impl NodusRoot {
    pub(super) fn attach_images(
        &mut self,
        note: &NoteId,
        editor: &Entity<NoteEditor>,
        paths: Vec<PathBuf>,
        clipboard: Option<gpui::Image>,
        cx: &mut Context<Self>,
    ) {
        if !self.editor_can_write(note) || editor.read(cx).is_composing() {
            self.push_toast(
                ToastKind::Info,
                "Open an editable note to attach an image",
                cx,
            );
            return;
        }
        if self.writing_job == Some(self.load_request) {
            self.push_toast(
                ToastKind::Info,
                "Wait for the current file operation to finish",
                cx,
            );
            return;
        }
        let Some(runtime) = &self.runtime else { return };
        let root = runtime.workspace.root().to_path_buf();
        let lease = runtime.lease.clone();
        let note = note.clone();
        let revision = editor.read(cx).revision();
        let selection = editor.read(cx).selection();
        let newline = if editor.read(cx).text().contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        let editor = editor.downgrade();
        let load = self.load_request;
        self.writing_job = Some(load);
        let work = self.spawn_writing(cx, async move {
            let _lease = lease;
            let mut imported = Vec::new();
            let mut error = None;
            if let Some(image) = clipboard {
                let extension = match image.format {
                    gpui::ImageFormat::Png => "png",
                    gpui::ImageFormat::Jpeg => "jpg",
                    gpui::ImageFormat::Webp => "webp",
                    gpui::ImageFormat::Gif => "gif",
                    gpui::ImageFormat::Svg => "svg",
                    gpui::ImageFormat::Bmp => "bmp",
                    gpui::ImageFormat::Tiff => "tiff",
                };
                match crate::workspace::attachments::create_image(
                    &root,
                    &format!("Image.{extension}"),
                    &image.bytes,
                ) {
                    Ok(path) => imported.push(path),
                    Err(err) => error = Some(err.to_string()),
                }
            }
            for path in paths {
                match crate::workspace::attachments::import_image(&root, &path) {
                    Ok(path) => imported.push(path),
                    Err(err) => {
                        error = Some(err.to_string());
                        break;
                    }
                }
            }
            (imported, error)
        });
        cx.spawn(async move |weak,cx| {
            let result = work.await;
            let _ = weak.update(cx, |this,cx| {
                if this.writing_job == Some(load) { this.writing_job = None; }
                if this.load_request != load { return; }
                let (paths,error) = result;
                if !paths.is_empty() {
                    let embeds = paths.iter().map(|path| crate::workspace::attachments::markdown_embed(&note,path)).collect::<Vec<_>>().join(newline);
                    let applied = this.editor_can_write(&note) && editor.update(cx, |editor,cx| editor.replace_if_current(revision,selection,&embeds,cx)).unwrap_or(false);
                    if !applied { this.push_toast(ToastKind::Info,"Images saved in Attachments. The note or selection changed, so its text was kept.",cx); }
                    this.refresh_workspace_sync(cx);
                }
                if let Some(error) = error { this.push_toast(ToastKind::Error,format!("Could not attach image: {error}"),cx); }
            });
        }).detach();
    }

    pub(super) fn attach_image_action(
        &mut self,
        _: &AttachImage,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(note) = self
            .active_note()
            .cloned()
            .filter(|note| self.editor_can_write(note))
        else {
            self.push_toast(
                ToastKind::Info,
                "Open an editable note to attach an image",
                cx,
            );
            return;
        };
        let Some(editor) = self.editor_for_tab_key(&TabKey::Note(note.clone())) else {
            return;
        };
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Choose images to attach".into()),
        });
        let load = self.load_request;
        let handle = window.window_handle();
        cx.spawn(async move |weak, cx| {
            if let Ok(Ok(Some(paths))) = paths.await {
                let _ = handle.update(cx, |_, _, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        if this.load_request == load {
                            this.attach_images(&note, &editor, paths, None, cx);
                        }
                    });
                });
            }
        })
        .detach();
    }

    pub(super) fn submit_quick_capture(
        &mut self,
        body: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(runtime) = &self.runtime else { return };
        if self.writing_job == Some(self.load_request) {
            return;
        }
        let root = runtime.workspace.root().to_path_buf();
        let lease = runtime.lease.clone();
        let load = self.load_request;
        self.writing_job = Some(load);
        let submitted_body = body.clone();
        let capture_field = self.modal_field.clone();
        // Retain the text in the modal until the write succeeds, including failures.
        let handle = window.window_handle();
        let work = self.spawn_writing(cx, async move {
            let _lease = lease;
            let title = super::writing::capture_title(&body);
            let contents = format!("# {title}\n\n{body}\n");
            let recovery = crate::recovery::RecoveryStore::for_workspace(&root).ok();
            let note =
                crate::workspace::capture::write(&root, &title, &contents, recovery.as_ref())?;
            Ok::<_, anyhow::Error>((note, contents))
        });
        cx.spawn(async move |weak, cx| {
            let result = work.await;
            let _ = handle.update(cx, |_, window, cx| {
                let _ = weak.update(cx, |this, cx| {
                    if this.writing_job == Some(load) {
                        this.writing_job = None;
                    }
                    if this.load_request != load {
                        return;
                    }
                    match result {
                        Ok((note, contents)) => {
                            if let Some(runtime) = &mut this.runtime {
                                runtime.add_note(note.clone(), &contents);
                            }
                            if matches!(this.modal, Some(ModalKind::QuickCapture))
                                && this.modal_field == capture_field
                                && this
                                    .modal_field
                                    .as_ref()
                                    .is_some_and(|field| field.read(cx).text() == submitted_body)
                            {
                                this.dismiss_modal(window, cx);
                            }
                            this.refresh_workspace_sync(cx);
                            this.push_toast(ToastKind::Success, format!("Captured to {note}"), cx);
                        }
                        Err(error) => this.push_toast(
                            ToastKind::Error,
                            format!("Could not capture note: {error}"),
                            cx,
                        ),
                    }
                });
            });
        })
        .detach();
    }
}
