use super::*;
use crate::backup::{BackupPreview, create_backup, preview_backup, restore_backup};

impl NodusRoot {
    pub(super) fn show_backups(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if self.runtime.is_some() {
            self.modal = Some(ModalKind::Backups);
            cx.notify();
        }
    }
    pub(super) fn render_backups(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut panel=self.panel_shell("Workspace backups","Copy notes and attachments to another folder. Restore always creates a new workspace.".into(),cx)
            .child(div().text_sm().text_color(self.theme.muted).child("Backups exclude hidden application files, Git data, node_modules, and target. Choose a separate drive for protection against device loss."))
            .child(secondary_button("create-workspace-backup",if self.backup_busy{"Working..."}else{"Create backup..."},self.theme).on_click(cx.listener(|this,_,window,cx|this.choose_backup_location(false,window,cx))))
            .child(secondary_button("restore-workspace-backup","Preview a backup to restore...",self.theme).on_click(cx.listener(|this,_,window,cx|this.choose_backup_location(true,window,cx))));
        if let Some(path) = &self.backup_last_path {
            let open = path.clone();
            panel = panel
                .child(
                    div()
                        .text_xs()
                        .text_color(self.theme.muted)
                        .child(path.display().to_string()),
                )
                .child(
                    secondary_button("reveal-backup-folder", "Open folder", self.theme).on_click(
                        cx.listener(move |this, _, _, cx| {
                            if let Err(error) = open_external(&open) {
                                this.push_toast(ToastKind::Error, error.to_string(), cx);
                            }
                        }),
                    ),
                );
        }
        panel.into_any_element()
    }
    fn choose_backup_location(
        &mut self,
        restore: bool,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.backup_busy {
            return;
        }
        let Some(root) = self
            .runtime
            .as_ref()
            .map(|r| r.workspace.root().to_path_buf())
        else {
            return;
        };
        if !restore {
            let dirty: Vec<_> = self
                .open_tabs
                .iter()
                .filter_map(|tab| {
                    tab.note()
                        .filter(|_| tab.is_dirty(cx))
                        .map(|tab| tab.note.clone())
                })
                .collect();
            for note in dirty {
                if !self.save_note(&note, cx) {
                    return;
                }
            }
        }
        self.backup_generation = self.backup_generation.wrapping_add(1);
        let generation = self.backup_generation;
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(
                if restore {
                    "Select a Nodus backup folder"
                } else {
                    "Choose an external backup location"
                }
                .into(),
            ),
        });
        cx.spawn(async move |weak, cx| match rx.await {
            Ok(Ok(Some(paths))) => {
                if let Some(folder) = paths.into_iter().next() {
                    let ready = weak
                        .update(cx, |this, cx| {
                            if this.backup_generation != generation
                                || this.backup_busy
                                || this
                                    .runtime
                                    .as_ref()
                                    .is_none_or(|r| r.workspace.root() != root)
                            {
                                return false;
                            }
                            this.backup_busy = true;
                            cx.notify();
                            true
                        })
                        .unwrap_or(false);
                    if !ready {
                        return;
                    }
                    let workroot = root.clone();
                    let result = cx
                        .background_executor()
                        .spawn(async move {
                            if restore {
                                preview_backup(&folder, &workroot).map(BackupOutcome::Preview)
                            } else {
                                create_backup(&workroot, &folder).map(BackupOutcome::Created)
                            }
                        })
                        .await;
                    let _ = weak.update(cx, |this, cx| {
                        if this.backup_generation != generation
                            || this
                                .runtime
                                .as_ref()
                                .is_none_or(|r| r.workspace.root() != root)
                        {
                            return;
                        }
                        this.backup_busy = false;
                        match result {
                            Ok(BackupOutcome::Created(path)) => {
                                this.backup_last_path = Some(path);
                                this.push_toast(
                                    ToastKind::Success,
                                    "Workspace backup created and verified",
                                    cx,
                                );
                            }
                            Ok(BackupOutcome::Preview(preview)) => {
                                this.modal = Some(ModalKind::BackupRestorePreview { preview })
                            }
                            Err(error) => this.push_toast(
                                ToastKind::Error,
                                format!("Backup failed: {error}"),
                                cx,
                            ),
                        }
                        cx.notify();
                    });
                }
            }
            Ok(Err(error)) => {
                let _ = weak.update(cx, |this, cx| {
                    this.push_toast(
                        ToastKind::Error,
                        format!("Could not choose folder: {error}"),
                        cx,
                    )
                });
            }
            _ => {}
        })
        .detach();
    }
    pub(super) fn render_backup_restore_preview(
        &self,
        preview: &BackupPreview,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let selected = preview.clone();
        let files = preview.manifest.files.len();
        let bytes: u64 = preview.manifest.files.iter().map(|f| f.bytes).sum();
        self.panel_shell("Restore backup",format!("{files} files, {bytes} bytes. All payload checksums verified."),cx)
            .child(div().text_sm().text_color(self.theme.fg).child(format!("Compared with this workspace: {} missing files and {} changed files.",preview.missing,preview.changed)))
            .child(div().text_xs().text_color(self.theme.muted).child(preview.backup.display().to_string()))
            .child(div().text_sm().text_color(self.theme.muted).child("Restore into a new recovered-workspace folder. The current workspace and existing destination files are preserved."))
            .children(preview.manifest.files.iter().take(20).map(|file|div().text_xs().text_color(self.theme.muted).child(file.relative.display().to_string())))
            .child(primary_button("restore-backup-new-workspace",if self.backup_busy{"Restoring..."}else{"Choose destination and restore..."},self.theme).on_click(cx.listener(move|this,_,_,cx|this.choose_restore_destination(selected.clone(),cx))))
            .into_any_element()
    }
    fn choose_restore_destination(&mut self, preview: BackupPreview, cx: &mut Context<Self>) {
        if self.backup_busy {
            return;
        }
        let Some(root) = self
            .runtime
            .as_ref()
            .map(|r| r.workspace.root().to_path_buf())
        else {
            return;
        };
        self.backup_generation = self.backup_generation.wrapping_add(1);
        let generation = self.backup_generation;
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Choose parent folder for recovered workspace".into()),
        });
        cx.spawn(async move |weak, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                if let Some(parent) = paths.into_iter().next() {
                    let ready = weak
                        .update(cx, |this, cx| {
                            if this.backup_generation != generation
                                || this.backup_busy
                                || this
                                    .runtime
                                    .as_ref()
                                    .is_none_or(|r| r.workspace.root() != root)
                            {
                                return false;
                            }
                            this.backup_busy = true;
                            cx.notify();
                            true
                        })
                        .unwrap_or(false);
                    if !ready {
                        return;
                    }
                    let result = cx
                        .background_executor()
                        .spawn(async move { restore_backup(&preview.backup, &parent) })
                        .await;
                    let _ = weak.update(cx, |this, cx| {
                        if this.backup_generation != generation
                            || this
                                .runtime
                                .as_ref()
                                .is_none_or(|r| r.workspace.root() != root)
                        {
                            return;
                        }
                        this.backup_busy = false;
                        match result {
                            Ok(path) => {
                                this.backup_last_path = Some(path.clone());
                                this.modal = Some(ModalKind::Backups);
                                this.push_toast(
                                    ToastKind::Success,
                                    format!("Recovered workspace created at {}", path.display()),
                                    cx,
                                );
                            }
                            Err(error) => this.push_toast(
                                ToastKind::Error,
                                format!("Restore failed: {error}"),
                                cx,
                            ),
                        }
                        cx.notify();
                    });
                }
            }
        })
        .detach();
    }
}
enum BackupOutcome {
    Created(PathBuf),
    Preview(BackupPreview),
}
