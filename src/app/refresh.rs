use super::*;

/// One full turn of the refresh glyph. Also the shortest visible spin, so a
/// fast rescan still reads as deliberate motion rather than a flicker.
const REFRESH_SPIN_PERIOD: Duration = Duration::from_millis(800);

/// How long the glyph should keep spinning so it stops on a whole turn. At
/// least one turn, so even an instant refresh animates.
fn spin_settle_time(elapsed: Duration) -> Duration {
    let period = REFRESH_SPIN_PERIOD;
    let turns = elapsed.as_nanos().div_ceil(period.as_nanos()).max(1);
    period.saturating_mul(u32::try_from(turns).unwrap_or(u32::MAX))
}

impl NodusRoot {
    /// Rebuild on the executor; only the latest snapshot of this workspace may apply.
    pub fn refresh_workspace_sync(&mut self, cx: &mut Context<Self>) {
        // A scan that overlaps a write must not publish the pre-save disk view.
        if self.pending_save.is_some() {
            self.refresh_after_save = true;
            return;
        }
        let save_generation = self.save_generation;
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
        self.sidebar_search_has_more = false;
        self.sidebar_search_pending = !self.sidebar_search_query.trim().is_empty();
        self.begin_refresh_spin();
        cx.notify();
        cx.spawn(async move |weak, cx| {
            let _lease = lease;
            let work_root = root.clone();
            let result = cx.background_executor().spawn(async move {
                let workspace = Workspace::open(&work_root)?;
                let (notes, unreadable) = workspace.read_all_notes();
                let times: HashMap<_, _> = notes.iter().map(|(note, _)|
                    (note.clone(), modified_time(&workspace.note_path(note)))).collect();
                let (index, references) = NoteIndex::build_with_code_references(notes);
                let developer = DeveloperWorkspace::from_references(references);
                Ok::<_, anyhow::Error>((workspace, index, developer, unreadable, times))
            }).await;
            let _ = weak.update(cx, |this, cx| {
                if request != this.refresh_request || load_request != this.load_request
                    || this.runtime.as_ref().is_none_or(|r| r.workspace.root() != root) {
                    // A newer refresh owns the spin. If the workspace itself
                    // moved on, nothing else will finish this one.
                    if request == this.refresh_request {
                        this.finish_refresh_spin();
                        cx.notify();
                    }
                    return;
                }
                if this.save_generation != save_generation || this.pending_save.is_some()
                    || this.runtime.as_ref().is_some_and(|r| r.index.links_revision() != revision) {
                    this.refresh_workspace_sync(cx);
                    return;
                }
                let (workspace, index, developer, unreadable, times) = match result {
                    Ok(snapshot) => snapshot,
                    Err(error) => {
                        this.finish_refresh_spin();
                        this.push_toast(ToastKind::Error, format!("Refresh failed: {error}"), cx);
                        cx.notify();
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
                this.refresh_repository_async(cx);
                this.graph_cache = None;
                for note in &missing { this.journal_draft(note.clone(), cx); }
                if !missing.is_empty() {
                    this.push_toast(ToastKind::Error, "Open notes are missing on disk. Text is still open. Check Recovery and Trash before closing.", cx);
                }
                this.rebuild_tree_rows();
                this.schedule_sidebar_search(this.sidebar_search_query.clone(), cx);
                this.finish_refresh_spin();
                cx.notify();
            });
        }).detach();
    }

    fn begin_refresh_spin(&mut self) {
        self.refresh_in_flight = true;
        if self.refresh_spin_started.is_none() {
            self.refresh_spin_started = Some(Instant::now());
        }
        self.refresh_spin_until = None;
    }

    /// Keep spinning until the current turn completes, so the glyph lands
    /// back at twelve o'clock instead of snapping from an arbitrary angle.
    fn finish_refresh_spin(&mut self) {
        self.refresh_in_flight = false;
        let Some(started) = self.refresh_spin_started else {
            return;
        };
        if self.refresh_spin_until.is_some() {
            return;
        }
        self.refresh_spin_until = Some(started + spin_settle_time(started.elapsed()));
    }

    /// Rotation of the refresh glyph in radians while a refresh is visible.
    pub fn refresh_spin_angle(&self) -> Option<f32> {
        if !self.graph_motion {
            return None;
        }
        let started = self.refresh_spin_started?;
        let turns = started.elapsed().as_secs_f32() / REFRESH_SPIN_PERIOD.as_secs_f32();
        Some(turns.fract() * std::f32::consts::TAU)
    }

    /// Request frames until the spin reaches its stopping point, then clear it
    /// so an idle window schedules no animation work.
    pub fn advance_refresh_spin(&mut self, window: &mut Window) {
        if !self.graph_motion {
            self.refresh_spin_started = None;
            self.refresh_spin_until = None;
            return;
        }
        if self.refresh_spin_started.is_none() {
            self.refresh_spin_until = None;
            return;
        }
        if self.refresh_in_flight {
            window.request_animation_frame();
            return;
        }
        match self.refresh_spin_until {
            Some(until) if Instant::now() < until => window.request_animation_frame(),
            _ => {
                self.refresh_spin_started = None;
                self.refresh_spin_until = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refresh_spin_settles_on_a_whole_turn() {
        assert_eq!(spin_settle_time(Duration::ZERO), REFRESH_SPIN_PERIOD);
        assert_eq!(
            spin_settle_time(Duration::from_millis(1)),
            REFRESH_SPIN_PERIOD
        );
        assert_eq!(spin_settle_time(REFRESH_SPIN_PERIOD), REFRESH_SPIN_PERIOD);
        assert_eq!(
            spin_settle_time(Duration::from_millis(801)),
            REFRESH_SPIN_PERIOD * 2
        );
        assert_eq!(
            spin_settle_time(Duration::from_millis(3300)),
            REFRESH_SPIN_PERIOD * 5
        );
        assert_eq!(
            spin_settle_time(REFRESH_SPIN_PERIOD * 4),
            REFRESH_SPIN_PERIOD * 4
        );
    }
}
