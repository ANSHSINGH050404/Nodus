use gpui::{AnyElement, Context, PathPromptOptions, Window, div, prelude::*, px};
use std::path::PathBuf;

use super::{
    NodusRoot,
    components::{primary_button, secondary_button},
    state::{ModalKind, TabItem, ToastKind},
};

impl NodusRoot {
    pub(super) fn show_backups(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.dismiss_modal(window, cx);
        self.modal = Some(ModalKind::Backups);
        cx.notify();
    }

    pub(super) fn save_all_for_backup(&mut self, cx: &mut Context<Self>) -> bool {
        let notes: Vec<_> = self
            .open_tabs
            .iter()
            .filter_map(|tab| match tab {
                TabItem::Note(tab) => Some(tab.note.clone()),
                _ => None,
            })
            .collect();
        notes.into_iter().all(|note| self.save_note(&note, cx))
    }

    fn choose_backup_destination(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if self.backup_busy || !self.save_all_for_backup(cx) {
            return;
        }
        let Some(runtime) = &self.runtime else {
            self.push_toast(ToastKind::Info, "Open a workspace to create a backup", cx);
            return;
        };
        let root = runtime.workspace.root().to_path_buf();
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Choose a Backup Destination Outside Your Workspace".into()),
        });
        cx.spawn(async move |weak, cx| {
            let destination = match receiver.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                Ok(Ok(None)) => None,
                outcome => {
                    let _ = weak.update(cx, |this, cx| {
                        this.finish_backup_job(
                            Err(anyhow::anyhow!(
                                "Could not select a backup destination: {outcome:?}"
                            )),
                            "Backup verified",
                            cx,
                        );
                    });
                    None
                }
            };
            if let Some(destination) = destination {
                let _ = weak.update(cx, |this, cx| {
                    if this.backup_busy
                        || this
                            .runtime
                            .as_ref()
                            .is_none_or(|runtime| runtime.workspace.root() != root)
                        || !this.save_all_for_backup(cx)
                    {
                        return;
                    }
                    this.backup_busy = true;
                    this.backup_status = "Creating and verifying backup...".into();
                    this.backup_result = None;
                    let lease = this.runtime.as_ref().unwrap().lease.clone();
                    cx.spawn(async move |weak, cx| {
                        let result = cx
                            .background_executor()
                            .spawn(async move {
                                let _lease = lease;
                                crate::backup::create_backup(&root, &destination)
                            })
                            .await;
                        let _ = weak.update(cx, |this, cx| {
                            this.finish_backup_job(result, "Backup verified", cx)
                        });
                    })
                    .detach();
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn choose_backup_to_restore(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if self.backup_busy {
            return;
        }
        let current_workspace = self
            .runtime
            .as_ref()
            .map(|runtime| runtime.workspace.root().to_path_buf());
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Choose a Nodus Backup Folder Containing manifest.json".into()),
        });
        cx.spawn(async move |weak, cx| {
            if let Ok(Ok(Some(paths))) = receiver.await
                && let Some(source) = paths.into_iter().next()
            {
                let started = weak
                    .update(cx, |this, cx| {
                        if this.backup_busy {
                            return false;
                        }
                        this.backup_busy = true;
                        this.backup_status = "Verifying backup before restore...".into();
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);
                if !started {
                    return;
                }
                let checked = source.clone();
                let compared_workspace = current_workspace.clone();
                let result = cx
                    .background_executor()
                    .spawn(async move {
                        if let Some(current) = current_workspace {
                            let preview = crate::backup::preview_backup(&checked, &current)?;
                            Ok((preview.manifest, Some((preview.missing, preview.changed))))
                        } else {
                            crate::backup::verify_backup(&checked).map(|manifest| (manifest, None))
                        }
                    })
                    .await;
                let _ = weak.update(cx, |this, cx| {
                    this.backup_busy = false;
                    match result {
                        Ok((manifest, comparison)) => {
                            this.backup_status = "Backup verified. Restore into a separate folder to keep existing notes safe.".into();
                            if !matches!(this.modal, Some(ModalKind::Backups)) { return; }
                            this.modal = Some(ModalKind::BackupPreview {
                                source,
                                name: manifest.workspace_name,
                                files: manifest.files.len(),
                                bytes: manifest.files.iter().map(|file| file.bytes).sum(),
                                comparison: if this.runtime.as_ref().map(|runtime| runtime.workspace.root().to_path_buf()) == compared_workspace { comparison } else { None },
                            });
                        }
                        Err(error) => {
                            this.backup_status = format!("Cannot restore backup: {error:#}")
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn restore_backup_to_new_folder(
        &mut self,
        source: PathBuf,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.backup_busy {
            return;
        }
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Choose Parent Folder for a New Recovered Workspace".into()),
        });
        cx.spawn(async move |weak, cx| {
            if let Ok(Ok(Some(paths))) = receiver.await
                && let Some(destination) = paths.into_iter().next()
            {
                let started = weak
                    .update(cx, |this, cx| {
                        if this.backup_busy {
                            return false;
                        }
                        this.backup_busy = true;
                        this.backup_status = "Restoring into a new workspace...".into();
                        this.backup_result = None;
                        this.modal = Some(ModalKind::Backups);
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);
                if !started {
                    return;
                }
                let result = cx
                    .background_executor()
                    .spawn(async move { crate::backup::restore_backup(&source, &destination) })
                    .await;
                let _ = weak.update(cx, |this, cx| {
                    this.finish_backup_job(
                        result,
                        "Restored into a new workspace. Choose Open Workspace to open it",
                        cx,
                    )
                });
            }
        })
        .detach();
    }

    fn finish_backup_job(
        &mut self,
        result: anyhow::Result<PathBuf>,
        message: &str,
        cx: &mut Context<Self>,
    ) {
        self.backup_busy = false;
        match result {
            Ok(path) => {
                self.backup_status = format!("{message}: {}", path.display());
                self.backup_result = Some(path);
                self.push_toast(ToastKind::Success, message, cx);
            }
            Err(error) => {
                self.backup_status = format!("Backup operation failed: {error:#}");
                self.push_toast(
                    ToastKind::Error,
                    "Backup operation failed. Open Workspace Backups for details.",
                    cx,
                );
            }
        }
        cx.notify();
    }

    pub(super) fn render_backups(&self, cx: &mut Context<Self>) -> AnyElement {
        div().w(px(540.0)).p(px(18.0)).rounded(px(crate::app::theme::PANEL_RADIUS)).bg(self.theme.overlay)
            .border_1().border_color(self.theme.border_strong).flex().flex_col().gap(px(12.0))
            .child(div().text_base().child("Workspace Backups"))
            .child(div().text_sm().child("Backups include notes, attachments, and empty folders. Hidden files, Git metadata, node_modules, and target are excluded. Save a copy on another disk or device to protect against drive loss. Restores create a separate workspace."))
            .when(!self.backup_status.is_empty(), |el| el.child(div().text_sm().child(self.backup_status.clone())))
            .when(!self.backup_busy, |el| el.child(
                primary_button("create-workspace-backup", "Create backup", self.theme)
                    .on_click(cx.listener(|this, _, window, cx| this.choose_backup_destination(window, cx)))
            ).child(secondary_button("restore-workspace-backup", "Verify and restore a backup", self.theme)
                .on_click(cx.listener(|this, _, window, cx| this.choose_backup_to_restore(window, cx)))))
            .when_some(self.backup_result.clone(), |el, path| el.child(
                secondary_button("reveal-backup-result", "Show result in file manager", self.theme)
                    .on_click(cx.listener(move |_, _, _, cx| cx.reveal_path(&path)))
            ))
            .child(secondary_button("close-workspace-backups", "Close", self.theme).on_click(cx.listener(|this, _, window, cx| this.dismiss_modal(window, cx))))
            .into_any_element()
    }

    pub(super) fn render_backup_preview(
        &self,
        source: PathBuf,
        name: String,
        files: usize,
        bytes: u64,
        comparison: Option<(usize, usize)>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div().w(px(500.0)).p(px(18.0)).rounded(px(crate::app::theme::PANEL_RADIUS)).bg(self.theme.overlay).flex().flex_col().gap(px(12.0))
            .child(div().text_base().child("Restore verified backup?"))
            .child(div().text_sm().child(format!("{name}: {files} files, {bytes} bytes. Source: {}", source.display())))
            .when_some(comparison, |el, (missing, changed)| el.child(div().text_sm().child(format!("Compared with the current workspace: {missing} missing files, {changed} changed files."))))
            .child(div().text_sm().child("Choose a destination parent folder. Nodus creates a new recovered workspace and leaves your current workspace unchanged. The backup is verified again during restoration."))
            .child(primary_button("confirm-backup-restore", "Choose destination", self.theme).on_click(cx.listener(move |this, _, window, cx| this.restore_backup_to_new_folder(source.clone(), window, cx))))
            .child(secondary_button("cancel-backup-restore", "Cancel", self.theme).on_click(cx.listener(|this, _, window, cx| this.show_backups(window, cx))))
            .into_any_element()
    }
}
