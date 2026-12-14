use super::*;
use crate::persistence::workspace_key;
use crate::preferences::Bookmark;

impl NodusRoot {
    pub(super) fn show_bookmarks(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if self.runtime.is_none() {
            self.push_toast(ToastKind::Info, "Open a workspace to use bookmarks", cx);
            return;
        }
        self.modal = Some(ModalKind::Bookmarks);
        self.modal_field = None;
        cx.notify();
    }

    fn workspace_bookmarks(&self) -> Vec<Bookmark> {
        let Some(runtime) = &self.runtime else {
            return Vec::new();
        };
        self.persisted
            .lock()
            .ok()
            .and_then(|state| {
                state
                    .bookmarks
                    .get(&workspace_key(runtime.workspace.root()))
                    .cloned()
            })
            .unwrap_or_default()
    }

    fn add_bookmark(&mut self, bookmark: Bookmark, cx: &mut Context<Self>) {
        if let Err(error) = bookmark.validate() {
            self.push_toast(ToastKind::Error, error.to_string(), cx);
            return;
        }
        let Some(runtime) = &self.runtime else {
            return;
        };
        let key = workspace_key(runtime.workspace.root());
        let result = self
            .persisted
            .lock()
            .map_err(|_| anyhow::anyhow!("Bookmarks lock unavailable"))
            .and_then(|mut state| {
                let previous = state.bookmarks.get(&key).cloned();
                let entries = state.bookmarks.entry(key.clone()).or_default();
                if entries.contains(&bookmark) {
                    return Ok(false);
                }
                entries.push(bookmark);
                if let Err(error) = state.save() {
                    if let Some(previous) = previous {
                        state.bookmarks.insert(key, previous);
                    } else {
                        state.bookmarks.remove(&key);
                    }
                    return Err(error);
                }
                Ok(true)
            });
        match result {
            Ok(true) => self.push_toast(ToastKind::Success, "Bookmark saved", cx),
            Ok(false) => self.push_toast(ToastKind::Info, "Already bookmarked", cx),
            Err(error) => self.push_toast(
                ToastKind::Error,
                format!("Could not save bookmark: {error}"),
                cx,
            ),
        }
    }

    fn remove_bookmark(&mut self, bookmark: Bookmark, cx: &mut Context<Self>) {
        let Some(runtime) = &self.runtime else {
            return;
        };
        let key = workspace_key(runtime.workspace.root());
        let result = self
            .persisted
            .lock()
            .map_err(|_| anyhow::anyhow!("Bookmarks lock unavailable"))
            .and_then(|mut state| {
                let previous = state.bookmarks.get(&key).cloned().unwrap_or_default();
                state
                    .bookmarks
                    .entry(key.clone())
                    .or_default()
                    .retain(|entry| entry != &bookmark);
                if let Err(error) = state.save() {
                    state.bookmarks.insert(key, previous);
                    return Err(error);
                }
                Ok(())
            });
        if let Err(error) = result {
            self.push_toast(
                ToastKind::Error,
                format!("Could not remove bookmark: {error}"),
                cx,
            );
        }
        cx.notify();
    }

    fn bookmark_selected_folder(&mut self, cx: &mut Context<Self>) {
        let Some(runtime) = &self.runtime else {
            return;
        };
        let Some(path) = self.selected_entry.clone() else {
            self.push_toast(ToastKind::Info, "Select a folder in the explorer first", cx);
            return;
        };
        match crate::workspace::safe_join(runtime.workspace.root(), &path) {
            Ok(absolute) if absolute.is_dir() => self.add_bookmark(Bookmark::Folder { path }, cx),
            _ => self.push_toast(ToastKind::Info, "Select a folder in the explorer first", cx),
        }
    }

    fn activate_bookmark(
        &mut self,
        bookmark: Bookmark,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Err(error) = bookmark.validate() {
            self.push_toast(ToastKind::Error, error.to_string(), cx);
            return;
        }
        match bookmark {
            Bookmark::Note { note } => {
                self.dismiss_modal(window, cx);
                self.graph_open = false;
                self.open_note(note, true, window, cx);
            }
            Bookmark::Folder { path } => {
                let exists = self
                    .runtime
                    .as_ref()
                    .and_then(|runtime| {
                        crate::workspace::safe_join(runtime.workspace.root(), &path).ok()
                    })
                    .is_some_and(|absolute| absolute.is_dir());
                if !exists {
                    self.push_toast(
                        ToastKind::Error,
                        "This bookmarked folder no longer exists",
                        cx,
                    );
                    return;
                }
                *self
                    .sidebar_overlay
                    .as_mut()
                    .unwrap_or(&mut self.sidebar_open) = true;
                self.sidebar_mode = SidebarMode::Files;
                let mut ancestor = Some(path.as_path());
                while let Some(folder) = ancestor {
                    if folder.as_os_str().is_empty() {
                        break;
                    }
                    self.expanded_folders.insert(folder.to_path_buf());
                    ancestor = folder.parent();
                }
                self.selected_entry = Some(path.clone());
                self.file_filter = path.to_string_lossy().into_owned();
                let filter = self.file_filter.clone();
                self.file_filter_field
                    .update(cx, |field, cx| field.set_text(filter, false, cx));
                self.dismiss_modal(window, cx);
                cx.notify();
            }
            Bookmark::Search { query } => {
                self.open_search_panel(&FindInWorkspace, window, cx);
                if let Some(field) = &self.modal_field {
                    field.update(cx, |field, cx| {
                        field.set_text(query.clone(), false, cx);
                        cx.emit(TextFieldEvent::Changed(query));
                    });
                }
            }
        }
    }

    pub(super) fn render_bookmarks(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme;
        let mut panel = self
            .panel_shell(
                "Bookmarks",
                "Pinned notes, folders, and saved searches for this workspace".into(),
                cx,
            )
            .child(
                secondary_button("bookmark-active-note", "Bookmark active note", theme).on_click(
                    cx.listener(|this, _, _, cx| {
                        if let Some(note) = this.active_note().cloned() {
                            this.add_bookmark(Bookmark::Note { note }, cx);
                        } else {
                            this.push_toast(ToastKind::Info, "Open a note first", cx);
                        }
                    }),
                ),
            )
            .child(
                secondary_button(
                    "bookmark-selected-folder",
                    "Bookmark selected folder",
                    theme,
                )
                .on_click(cx.listener(|this, _, _, cx| this.bookmark_selected_folder(cx))),
            )
            .child(
                secondary_button("bookmark-current-search", "Save current search", theme).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.add_bookmark(
                            Bookmark::Search {
                                query: this.search_query.trim().to_string(),
                            },
                            cx,
                        )
                    }),
                ),
            );
        let bookmarks = self.workspace_bookmarks();
        if bookmarks.is_empty() {
            panel=panel.child(div().text_sm().text_color(theme.muted).child("No bookmarks yet. Open a note, select a folder, or run a workspace search, then save it here."));
        }
        for (index, bookmark) in bookmarks.into_iter().enumerate() {
            let open = bookmark.clone();
            let remove = bookmark.clone();
            panel = panel.child(
                div()
                    .flex()
                    .gap(px(6.0))
                    .items_center()
                    .child(
                        div().flex_1().min_w_0().child(
                            secondary_button(("bookmark-open", index), bookmark.label(), theme)
                                .w_full()
                                .truncate()
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.activate_bookmark(open.clone(), window, cx)
                                })),
                        ),
                    )
                    .child(
                        secondary_button(("bookmark-remove", index), "Remove", theme).on_click(
                            cx.listener(move |this, _, _, cx| {
                                this.remove_bookmark(remove.clone(), cx)
                            }),
                        ),
                    ),
            );
        }
        panel.into_any_element()
    }
}
