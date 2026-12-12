use super::*;

impl NodusRoot {
    /// Rebuild on the executor; only the latest snapshot of this workspace may apply.
    pub fn refresh_workspace_sync(&mut self, cx: &mut Context<Self>) {
        let Some(runtime) = &self.runtime else {
            return;
        };
        let root = runtime.workspace.root().to_path_buf();
        let lease = runtime.lease.clone();
        let revision = runtime.index.links_revision();
        let load_request = self.load_request;
        self.refresh_request = self.refresh_request.wrapping_add(1);
        let request = self.refresh_request;
        self.sidebar_search_request = self.sidebar_search_request.wrapping_add(1);
        self.sidebar_search_results.clear();
        cx.spawn(async move |weak, cx| {
            let _lease = lease;
            let work_root = root.clone();
            let result = cx.background_executor().spawn(async move {
                let workspace = Workspace::open(&work_root)?;
                let (notes, unreadable) = workspace.read_all_notes();
                let developer = DeveloperWorkspace::build(&work_root, &notes);
                let times: HashMap<_, _> = notes.iter().map(|(note, _)|
                    (note.clone(), modified_time(&workspace.note_path(note)))).collect();
                let index = NoteIndex::build(notes);
                Ok::<_, anyhow::Error>((workspace, index, developer, unreadable, times))
            }).await;
            let _ = weak.update(cx, |this, cx| {
                if request != this.refresh_request || load_request != this.load_request
                    || this.runtime.as_ref().is_none_or(|r| r.workspace.root() != root) {
                    return;
                }
                if this.runtime.as_ref().is_some_and(|r| r.index.links_revision() != revision) {
                    this.refresh_workspace_sync(cx);
                    return;
                }
                let (workspace, index, developer, unreadable, times) = match result {
                    Ok(snapshot) => snapshot,
                    Err(error) => {
                        this.push_toast(ToastKind::Error, format!("Refresh failed: {error}"), cx);
                        return;
                    }
                };
                let mut missing = Vec::new();
                for tab in this.open_tabs.iter_mut().filter_map(TabItem::note_mut) {
                    let Some(text) = index.links().source(&tab.note) else {
                        // An unreadable file is not evidence of deletion.
                        if workspace.notes().contains(&tab.note) { continue; }
                        if !tab.disk_missing { missing.push(tab.note.clone()); }
                        tab.disk_missing = true;
                        continue;
                    };
                    tab.disk_missing = false;
                    let new_revision = content_revision(text);
                    if new_revision == tab.disk_revision {
                        tab.conflict = None;
                        continue;
                    }
                    if let Some(editor) = &tab.editor {
                        if editor.read(cx).is_dirty() || editor.read(cx).is_composing() {
                            tab.conflict = Some(ConflictState { disk_text: text.into() });
                        } else {
                            editor.update(cx, |editor, cx| {
                                editor.reload(text);
                                editor.mark_saved();
                                cx.notify();
                            });
                            tab.disk_mtime = times.get(&tab.note).copied().flatten();
                            tab.disk_revision = new_revision;
                            tab.conflict = None;
                        }
                    }
                }
                if let Some(runtime) = &mut this.runtime {
                    runtime.workspace = workspace;
                    runtime.index = index.into();
                    runtime.developer = developer;
                    runtime.unreadable = unreadable;
                }
                this.graph_cache = None;
                for note in &missing { this.journal_draft(note.clone(), cx); }
                if !missing.is_empty() {
                    this.push_toast(ToastKind::Error, "Open notes are missing on disk. Text is still open. Check Recovery and Trash before closing.", cx);
                }
                this.rebuild_tree_rows();
                this.schedule_sidebar_search(this.sidebar_search_query.clone(), cx);
                cx.notify();
            });
        }).detach();
    }
}
