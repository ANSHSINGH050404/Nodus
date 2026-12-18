//! Serialize recovery writes without queueing a full copy on every keystroke.
use crate::{
    notes::{BufferEpoch, NoteId, TextChanges},
    recovery::{DraftInfo, RecoveryStore, TrashInfo},
    workspace::WorkspaceLease,
};
use anyhow::{Context, Result};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    sync::{Arc, Mutex, Weak, mpsc},
};

// Enqueue without waiting under sustained disk stalls. A full queue is an
// explicit failure, including for a close that requires a durable copy.
const CAPACITY: usize = 32;

struct Pending {
    lease: Arc<WorkspaceLease>,
    workspace: PathBuf,
    note: NoteId,
    mirror: Arc<Mirror>,
    pending: AtomicBool,
}

struct Mirror {
    lease: Weak<WorkspaceLease>,
    state: Mutex<MirrorState>,
}

struct MirrorState {
    text: String,
    epoch: Option<BufferEpoch>,
    revision: u64,
}

impl Pending {
    fn take(&self) -> Option<String> {
        if !self.pending.swap(false, Ordering::SeqCst) {
            return None;
        }
        Some(self.mirror.state.lock().ok()?.text.clone())
    }
}

enum Job {
    Capture(Arc<Pending>),
    Retain {
        lease: Arc<WorkspaceLease>,
        workspace: PathBuf,
        note: NoteId,
        contents: String,
        reply: mpsc::Sender<Result<()>>,
    },
    Clear {
        lease: Arc<WorkspaceLease>,
        workspace: PathBuf,
        note: NoteId,
    },
    List {
        workspace: PathBuf,
        reply: mpsc::Sender<Result<(Vec<DraftInfo>, Vec<TrashInfo>)>>,
    },
}

pub(super) struct Journal {
    jobs: mpsc::SyncSender<Job>,
    last: Weak<Pending>,
    mirrors: HashMap<(PathBuf, NoteId), Arc<Mirror>>,
}

impl Journal {
    pub(super) fn start() -> (Self, async_channel::Receiver<String>) {
        Self::start_with(RecoveryStore::for_workspace)
    }

    fn channel() -> (Self, mpsc::Receiver<Job>) {
        let (jobs, receiver) = mpsc::sync_channel(CAPACITY);
        (
            Self {
                jobs,
                last: Weak::new(),
                mirrors: HashMap::new(),
            },
            receiver,
        )
    }

    fn start_with(
        open: impl Fn(&Path) -> Result<RecoveryStore> + Send + 'static,
    ) -> (Self, async_channel::Receiver<String>) {
        let (journal, receiver) = Self::channel();
        let (errors, failures) = async_channel::bounded(1);
        let startup = errors.clone();
        let worker = std::thread::Builder::new()
            .name("nodus-recovery".into())
            .spawn(move || {
                for job in receiver {
                    let result = match job {
                        Job::Capture(pending) => {
                            // Seal before I/O. A later edit must enqueue a new capture.
                            let Some(contents) = pending.take() else {
                                let _ = errors.try_send("Recovery draft unavailable. Save your notes explicitly.".into());
                                continue;
                            };
                            open(&pending.workspace)
                                .and_then(|store| store.capture_current_draft(&pending.note, &contents))
                                .map(|_| ())
                                .context("Could not save a recovery draft. Save your open notes explicitly")
                        }
                        Job::Clear { lease: _lease, workspace, note } => open(&workspace)
                            .and_then(|store| store.discard_note_draft(&note))
                            .context("Could not clear a saved draft. Recovery may show an older copy"),
                        Job::Retain { lease: _lease, workspace, note, contents, reply } => {
                            let result = open(&workspace)
                                .and_then(|store| store.retain_missing_draft(&note, &contents));
                            let _ = reply.send(result);
                            continue;
                        }
                        Job::List { workspace, reply } => {
                            let result = open(&workspace)
                                .and_then(|store| Ok((store.list_drafts()?, store.list_trash()?)));
                            let _ = reply.send(result);
                            continue;
                        }
                    };
                    if let Err(error) = result {
                        // Never wait on the foreground thread, even during close.
                        let _ = errors.try_send(format!("{error:#}"));
                    }
                }
            });
        if let Err(error) = worker {
            let _ = startup.try_send(format!("Could not start recovery journal: {error}"));
        }
        (journal, failures)
    }

    fn enqueue(&mut self, job: Job) -> Result<()> {
        self.last = Weak::new();
        self.jobs.try_send(job).map_err(|error| match error {
            mpsc::TrySendError::Full(_) => {
                anyhow::anyhow!("Recovery is busy. Save your notes and retry.")
            }
            mpsc::TrySendError::Disconnected(_) => {
                anyhow::anyhow!("Recovery is unavailable. Save your notes explicitly.")
            }
        })
    }

    #[cfg(test)]
    pub(super) fn capture(
        &mut self,
        lease: Arc<WorkspaceLease>,
        workspace: PathBuf,
        note: NoteId,
        text: &str,
    ) -> Result<()> {
        self.capture_snapshot(lease, workspace, note, text, None)
    }

    pub(super) fn capture_changes(
        &mut self,
        lease: Arc<WorkspaceLease>,
        workspace: PathBuf,
        note: NoteId,
        text: &str,
        changes: &TextChanges,
    ) -> Result<()> {
        let key = (workspace.clone(), note.clone());
        let mirror = self
            .mirrors
            .get(&key)
            .filter(|mirror| {
                mirror
                    .lease
                    .upgrade()
                    .is_some_and(|held| Arc::ptr_eq(&held, &lease))
            })
            .cloned();
        if let Some(mirror) = mirror
            && let Some(patches) = changes.patches()
        {
            let mut state = mirror.state.lock().map_err(|_| {
                anyhow::anyhow!("Recovery mirror unavailable. Save your notes explicitly.")
            })?;
            if state.epoch.as_ref() == Some(changes.epoch())
                && state.revision == changes.before_revision()
            {
                let mut valid = true;
                for patch in patches {
                    if patch.range.start > patch.range.end
                        || patch.range.end > state.text.len()
                        || !state.text.is_char_boundary(patch.range.start)
                        || !state.text.is_char_boundary(patch.range.end)
                    {
                        valid = false;
                        break;
                    }
                    state
                        .text
                        .replace_range(patch.range.clone(), &patch.inserted);
                }
                if !valid || state.text.len() != text.len() {
                    text.clone_into(&mut state.text);
                }
                state.revision = changes.after_revision();
                drop(state);
                return self.queue_capture(lease, workspace, note, mirror);
            }
        }
        // A new incarnation or discontinuity gets a new mirror. Older queued
        // jobs keep their own text, including a note closed and reopened at the
        // same path while a retained recovery snapshot is still pending.
        self.capture_snapshot(
            lease,
            workspace,
            note,
            text,
            Some((changes.epoch().clone(), changes.after_revision())),
        )
    }

    fn capture_snapshot(
        &mut self,
        lease: Arc<WorkspaceLease>,
        workspace: PathBuf,
        note: NoteId,
        text: &str,
        stamp: Option<(BufferEpoch, u64)>,
    ) -> Result<()> {
        let adjacent = if stamp.is_none() {
            self.last
                .upgrade()
                .filter(|last| {
                    Arc::ptr_eq(&last.lease, &lease)
                        && last.workspace == workspace
                        && last.note == note
                })
                .map(|last| last.mirror.clone())
        } else {
            None
        };
        let mirror = if let Some(mirror) = adjacent {
            {
                let mut state = mirror.state.lock().map_err(|_| {
                    anyhow::anyhow!("Recovery mirror unavailable. Save your notes explicitly.")
                })?;
                text.clone_into(&mut state.text);
                state.epoch = None;
                state.revision = 0;
            }
            mirror
        } else {
            let (epoch, revision) =
                stamp.map_or((None, 0), |(epoch, revision)| (Some(epoch), revision));
            Arc::new(Mirror {
                lease: Arc::downgrade(&lease),
                state: Mutex::new(MirrorState {
                    text: text.to_owned(),
                    epoch,
                    revision,
                }),
            })
        };
        self.mirrors
            .insert((workspace.clone(), note.clone()), mirror.clone());
        self.queue_capture(lease, workspace, note, mirror)
    }

    fn queue_capture(
        &mut self,
        lease: Arc<WorkspaceLease>,
        workspace: PathBuf,
        note: NoteId,
        mirror: Arc<Mirror>,
    ) -> Result<()> {
        // Check after updating the mirror. The worker seals before copying it,
        // so an edit either joins that snapshot or queues a later write.
        if self.last.upgrade().is_some_and(|last| {
            Arc::ptr_eq(&last.mirror, &mirror) && last.pending.load(Ordering::SeqCst)
        }) {
            return Ok(());
        }
        let pending = Arc::new(Pending {
            lease,
            workspace,
            note,
            mirror,
            pending: AtomicBool::new(true),
        });
        self.enqueue(Job::Capture(pending.clone()))?;
        self.last = Arc::downgrade(&pending);
        Ok(())
    }

    pub(super) fn forget(&mut self, workspace: &Path, note: &NoteId) {
        self.mirrors
            .remove(&(workspace.to_path_buf(), note.clone()));
        if self
            .last
            .upgrade()
            .is_some_and(|last| last.workspace == workspace && &last.note == note)
        {
            self.last = Weak::new();
        }
    }

    pub(super) fn forget_all(&mut self) {
        self.mirrors.clear();
        self.last = Weak::new();
    }

    pub(super) fn retain_open_notes(&mut self, workspace: &Path, notes: &[NoteId]) {
        self.mirrors
            .retain(|(root, note), _| root == workspace && notes.contains(note));
        if self
            .last
            .upgrade()
            .is_some_and(|last| last.workspace != workspace || !notes.contains(&last.note))
        {
            self.last = Weak::new();
        }
    }

    pub(super) fn clear(
        &mut self,
        lease: Arc<WorkspaceLease>,
        workspace: PathBuf,
        note: NoteId,
    ) -> Result<()> {
        let key = (workspace.clone(), note.clone());
        if let Some(mirror) = self.mirrors.get(&key) {
            let state = mirror.state.lock().map_err(|_| {
                anyhow::anyhow!("Recovery mirror unavailable. Save your notes explicitly.")
            })?;
            // Freeze every older capture at the save barrier. Make the next
            // replay baseline here, once per save, rather than on a keystroke.
            let next = Arc::new(Mirror {
                lease: mirror.lease.clone(),
                state: Mutex::new(MirrorState {
                    text: state.text.clone(),
                    epoch: state.epoch.clone(),
                    revision: state.revision,
                }),
            });
            drop(state);
            self.mirrors.insert(key, next);
        }
        self.enqueue(Job::Clear {
            lease,
            workspace,
            note,
        })
    }

    pub(super) fn list(
        &mut self,
        workspace: PathBuf,
        reply: mpsc::Sender<Result<(Vec<DraftInfo>, Vec<TrashInfo>)>>,
    ) -> Result<()> {
        self.enqueue(Job::List { workspace, reply })
    }

    pub(super) fn retain(
        &mut self,
        lease: Arc<WorkspaceLease>,
        workspace: PathBuf,
        note: NoteId,
        contents: String,
    ) -> Result<()> {
        let (reply, result) = mpsc::channel();
        self.enqueue(Job::Retain {
            lease,
            workspace,
            note,
            contents,
            reply,
        })?;
        result
            .recv_timeout(std::time::Duration::from_secs(2))
            .context("Recovery did not confirm the save. Keep the note open and retry.")?
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replay_save_barrier_freezes_earlier_captures_before_later_edits() {
        let root = tempfile::tempdir().unwrap();
        let storage = tempfile::tempdir().unwrap();
        let lease = Arc::new(WorkspaceLease::at(root.path(), storage.path()).unwrap());
        let path = root.path().to_path_buf();
        let note = NoteId::parse("A.md").unwrap();
        let (mut journal, jobs) = Journal::channel();
        let mut buffer = crate::notes::NoteBuffer::new("base");
        buffer.insert_text(" saved");
        let changes = buffer.take_changes();
        journal
            .capture_changes(
                lease.clone(),
                path.clone(),
                note.clone(),
                buffer.text(),
                &changes,
            )
            .unwrap();
        let saved = buffer.text().to_string();
        journal
            .clear(lease.clone(), path.clone(), note.clone())
            .unwrap();
        buffer.insert_text(" later edit");
        let changes = buffer.take_changes();
        journal
            .capture_changes(lease, path, note, buffer.text(), &changes)
            .unwrap();
        let Job::Capture(before_save) = jobs.try_recv().unwrap() else {
            panic!("capture before save");
        };
        assert_eq!(before_save.take().unwrap(), saved);
        assert!(matches!(jobs.try_recv().unwrap(), Job::Clear { .. }));
        let Job::Capture(after_save) = jobs.try_recv().unwrap() else {
            panic!("capture after save");
        };
        assert_eq!(after_save.take().unwrap(), buffer.text());
    }

    #[test]
    fn replay_mirror_survives_fast_workers_without_full_foreground_snapshots() {
        let root = tempfile::tempdir().unwrap();
        let storage = tempfile::tempdir().unwrap();
        let lease = Arc::new(WorkspaceLease::at(root.path(), storage.path()).unwrap());
        let path = root.path().to_path_buf();
        let note = NoteId::parse("A.md").unwrap();
        let (mut journal, jobs) = Journal::channel();
        let mut buffer = crate::notes::NoteBuffer::new("line with words\n".repeat(4096));
        let changes = buffer.take_changes();
        journal
            .capture_changes(
                lease.clone(),
                path.clone(),
                note.clone(),
                buffer.text(),
                &changes,
            )
            .unwrap();
        let Job::Capture(first) = jobs.try_recv().unwrap() else {
            panic!("capture");
        };
        let mirror = first.mirror.clone();
        for _ in 0..300 {
            buffer.set_cursor(buffer.len() / 2);
            buffer.insert_text("x");
            let changes = buffer.take_changes();
            journal
                .capture_changes(
                    lease.clone(),
                    path.clone(),
                    note.clone(),
                    buffer.text(),
                    &changes,
                )
                .unwrap();
            assert!(Arc::ptr_eq(
                &mirror,
                &journal.mirrors[&(path.clone(), note.clone())]
            ));
            assert!(jobs.try_recv().is_err(), "unsealed write coalesces");
        }
        let saved = first.take().unwrap();
        assert_eq!(saved, buffer.text());
        buffer.insert_text("é");
        let changes = buffer.take_changes();
        journal
            .capture_changes(lease, path, note, buffer.text(), &changes)
            .unwrap();
        let Job::Capture(next) = jobs.try_recv().unwrap() else {
            panic!("capture");
        };
        assert!(
            Arc::ptr_eq(&mirror, &next.mirror),
            "sealed writes keep the replay mirror"
        );
        assert_eq!(next.take().unwrap(), buffer.text());
        assert_ne!(saved, buffer.text());
        assert!(first.take().is_none());
    }

    #[test]
    fn replay_incarnations_and_reload_freeze_older_pending_captures() {
        let root = tempfile::tempdir().unwrap();
        let storage = tempfile::tempdir().unwrap();
        let lease = Arc::new(WorkspaceLease::at(root.path(), storage.path()).unwrap());
        let path = root.path().to_path_buf();
        let note = NoteId::parse("A.md").unwrap();
        let (mut journal, jobs) = Journal::channel();
        let mut old = crate::notes::NoteBuffer::new("old");
        old.insert_text(" unsaved");
        let changes = old.take_changes();
        journal
            .capture_changes(
                lease.clone(),
                path.clone(),
                note.clone(),
                old.text(),
                &changes,
            )
            .unwrap();
        let (reply, _) = mpsc::channel();
        journal
            .enqueue(Job::Retain {
                lease: lease.clone(),
                workspace: path.clone(),
                note: note.clone(),
                contents: old.text().into(),
                reply,
            })
            .unwrap();
        let mut fresh = crate::notes::NoteBuffer::new("new incarnation");
        fresh.insert_text(" edited");
        let changes = fresh.take_changes();
        journal
            .capture_changes(
                lease.clone(),
                path.clone(),
                note.clone(),
                fresh.text(),
                &changes,
            )
            .unwrap();
        let Job::Capture(first) = jobs.try_recv().unwrap() else {
            panic!("capture");
        };
        assert_eq!(first.take().unwrap(), old.text());
        let Job::Retain { contents, .. } = jobs.try_recv().unwrap() else {
            panic!("retained snapshot");
        };
        assert_eq!(contents, old.text());
        let Job::Capture(second) = jobs.try_recv().unwrap() else {
            panic!("capture");
        };
        let before_reload = fresh.text().to_string();
        fresh.reload("externally reloaded");
        fresh.insert_text(" plus edit");
        let changes = fresh.take_changes();
        journal
            .capture_changes(lease, path.clone(), note.clone(), fresh.text(), &changes)
            .unwrap();
        assert_eq!(second.take().unwrap(), before_reload);
        let Job::Capture(third) = jobs.try_recv().unwrap() else {
            panic!("capture");
        };
        assert!(!Arc::ptr_eq(&second.mirror, &third.mirror));
        assert_eq!(third.take().unwrap(), fresh.text());
        journal.retain_open_notes(&path, &[]);
        assert!(journal.mirrors.is_empty());
    }

    #[test]
    fn replay_writes_survive_clear_and_rebase_on_the_saved_file() {
        let root = tempfile::tempdir().unwrap();
        let storage = tempfile::tempdir().unwrap();
        let path = root.path().to_path_buf();
        crate::workspace::atomic_write(&path.join("A.md"), "base").unwrap();
        let lease = Arc::new(WorkspaceLease::at(root.path(), storage.path()).unwrap());
        let note = NoteId::parse("A.md").unwrap();
        let store = RecoveryStore::at(root.path(), storage.path()).unwrap();
        let worker = store.clone();
        let (mut journal, _errors) = Journal::start_with(move |_| Ok(worker.clone()));
        let barrier = |journal: &mut Journal| {
            let (reply, result) = mpsc::channel();
            journal.list(path.clone(), reply).unwrap();
            result
                .recv_timeout(std::time::Duration::from_secs(5))
                .unwrap()
                .unwrap();
        };
        let mut buffer = crate::notes::NoteBuffer::new("base");
        for word in [" updated", " later"] {
            buffer.insert_text(word);
            let changes = buffer.take_changes();
            journal
                .capture_changes(
                    lease.clone(),
                    path.clone(),
                    note.clone(),
                    buffer.text(),
                    &changes,
                )
                .unwrap();
            barrier(&mut journal);
            assert_eq!(
                store.read_note_draft(&note).unwrap().unwrap().contents,
                buffer.text()
            );
        }
        crate::workspace::atomic_write(&path.join("A.md"), buffer.text()).unwrap();
        buffer.mark_saved();
        journal
            .clear(lease.clone(), path.clone(), note.clone())
            .unwrap();
        barrier(&mut journal);
        assert!(store.read_note_draft(&note).unwrap().is_none());
        buffer.insert_text(" again");
        let changes = buffer.take_changes();
        journal
            .capture_changes(lease, path.clone(), note.clone(), buffer.text(), &changes)
            .unwrap();
        barrier(&mut journal);
        assert_eq!(
            store.read_note_draft(&note).unwrap().unwrap().contents,
            buffer.text()
        );
    }

    #[test]
    fn replay_queue_overflow_reports_failure_and_retirement_drops_cached_text() {
        let root = tempfile::tempdir().unwrap();
        let storage = tempfile::tempdir().unwrap();
        let lease = Arc::new(WorkspaceLease::at(root.path(), storage.path()).unwrap());
        let path = root.path().to_path_buf();
        let (mut journal, _jobs) = Journal::channel();
        let mut buffer = crate::notes::NoteBuffer::new("source");
        let changes = buffer.take_changes();
        for i in 0..CAPACITY {
            journal
                .capture_changes(
                    lease.clone(),
                    path.clone(),
                    NoteId::parse(format!("{i}.md")).unwrap(),
                    buffer.text(),
                    &changes,
                )
                .unwrap();
        }
        assert!(
            journal
                .capture_changes(
                    lease,
                    path,
                    NoteId::parse("Overflow.md").unwrap(),
                    buffer.text(),
                    &changes
                )
                .is_err()
        );
        journal.forget_all();
        assert!(journal.mirrors.is_empty());
    }

    #[test]
    fn stalled_writes_coalesce_only_adjacent_edits_before_the_worker_takes_them() {
        let root = tempfile::tempdir().unwrap();
        let storage = tempfile::tempdir().unwrap();
        let lease = Arc::new(WorkspaceLease::at(root.path(), storage.path()).unwrap());
        let path = root.path().to_path_buf();
        let note = NoteId::parse("A.md").unwrap();
        let (mut journal, jobs) = Journal::channel();
        for i in 0..10_000 {
            journal
                .capture(lease.clone(), path.clone(), note.clone(), &i.to_string())
                .unwrap();
        }
        let (reply, _list) = mpsc::channel();
        journal.list(path.clone(), reply).unwrap();
        journal
            .capture(lease.clone(), path.clone(), note.clone(), "after list")
            .unwrap();
        journal
            .clear(lease.clone(), path.clone(), note.clone())
            .unwrap();
        journal
            .capture(lease.clone(), path.clone(), note.clone(), "after clear")
            .unwrap();
        let next = || {
            let Job::Capture(pending) = jobs.try_recv().unwrap() else {
                panic!("expected capture")
            };
            pending
        };
        assert_eq!(next().take().unwrap(), "9999");
        assert!(matches!(jobs.try_recv(), Ok(Job::List { .. })));
        assert_eq!(next().take().unwrap(), "after list");
        assert!(matches!(jobs.try_recv(), Ok(Job::Clear { .. })));
        let in_flight = next();
        assert_eq!(in_flight.take().unwrap(), "after clear");
        journal
            .capture(lease.clone(), path.clone(), note.clone(), "next")
            .unwrap();
        assert_eq!(next().take().unwrap(), "next");
        assert!(jobs.try_recv().is_err());
        for i in 0..CAPACITY {
            let other = NoteId::parse(format!("{i}.md")).unwrap();
            journal
                .capture(lease.clone(), path.clone(), other, "queued")
                .unwrap();
        }
        assert!(
            journal
                .capture(lease.clone(), path.clone(), note.clone(), "overflow")
                .is_err()
        );
        assert!(
            journal
                .retain(lease, path, note, "unconfirmed".into())
                .is_err()
        );
    }

    #[test]
    fn background_failures_reach_the_foreground() {
        let workspace = tempfile::tempdir().unwrap();
        let storage = tempfile::tempdir().unwrap();
        let path = workspace.path().to_path_buf();
        let lease = Arc::new(WorkspaceLease::at(&path, storage.path()).unwrap());
        let note = NoteId::parse("A.md").unwrap();
        let (mut journal, errors) = Journal::start_with(|_| anyhow::bail!("disk full"));
        journal
            .capture(lease.clone(), path.clone(), note.clone(), "unsaved")
            .unwrap();
        // List is a FIFO barrier so a missing notification fails instead of hanging.
        let check_error = |journal: &mut Journal, expected: &str| {
            let (reply, result) = mpsc::channel();
            journal.list(path.clone(), reply).unwrap();
            assert!(
                result
                    .recv_timeout(std::time::Duration::from_secs(5))
                    .unwrap()
                    .is_err()
            );
            assert!(errors.try_recv().unwrap().contains(expected));
        };
        check_error(&mut journal, "disk full");
        journal
            .clear(lease.clone(), path.clone(), note.clone())
            .unwrap();
        check_error(&mut journal, "clear");
        assert!(journal.retain(lease, path, note, "latest".into()).is_err());
    }

    #[test]
    fn review_missing_note_rolling_write_failure_reaches_the_ui_channel() {
        let workspace = tempfile::tempdir().unwrap();
        let storage = tempfile::tempdir().unwrap();
        let root = workspace.path();
        let lease = Arc::new(WorkspaceLease::at(root, storage.path()).unwrap());
        let note = NoteId::parse("Missing.md").unwrap();
        let store = RecoveryStore::at(root, storage.path()).unwrap();
        store.capture_current_draft(&note, "previous").unwrap();
        let worker = store.clone();
        let (mut journal, errors) = Journal::start_with(move |_| Ok(worker.clone()));
        let drafts = storage.path().join("drafts");
        let offline = storage.path().join("offline");
        std::fs::rename(&drafts, &offline).unwrap();
        journal
            .capture(lease, root.into(), note.clone(), "new edit")
            .unwrap();
        // Wait for earlier work without issuing a save, close, or retained snapshot.
        let (reply, result) = mpsc::channel();
        journal.list(root.into(), reply).unwrap();
        assert!(
            result
                .recv_timeout(std::time::Duration::from_secs(5))
                .unwrap()
                .is_err()
        );
        let message = errors.try_recv().unwrap();
        assert!(message.contains("Could not save a recovery draft"));
        std::fs::rename(&offline, &drafts).unwrap();
        assert_eq!(
            store.read_note_draft(&note).unwrap().unwrap().contents,
            "previous"
        );
    }

    #[test]
    fn missing_note_close_survives_queued_jobs_and_reuse_of_its_path() {
        let workspace = tempfile::tempdir().unwrap();
        let storage = tempfile::tempdir().unwrap();
        let root = workspace.path();
        let lease = Arc::new(WorkspaceLease::at(root, storage.path()).unwrap());
        let note = NoteId::parse("Missing.md").unwrap();
        let store = RecoveryStore::at(root, storage.path()).unwrap();
        let worker = store.clone();
        let (mut journal, _errors) = Journal::start_with(move |_| Ok(worker.clone()));
        journal
            .capture(lease.clone(), root.into(), note.clone(), "previous")
            .unwrap();
        journal
            .clear(lease.clone(), root.into(), note.clone())
            .unwrap();
        for _ in 0..2 {
            journal
                .retain(lease.clone(), root.into(), note.clone(), "only copy".into())
                .unwrap();
        }
        crate::workspace::create_note_with_contents(root, Path::new(""), "Missing", "new").unwrap();
        journal
            .capture(lease.clone(), root.into(), note.clone(), "new edit")
            .unwrap();
        journal.clear(lease, root.into(), note).unwrap();
        let (reply, result) = mpsc::channel();
        journal.list(root.into(), reply).unwrap();
        let (drafts, _) = result
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap()
            .unwrap();
        assert_eq!(drafts.len(), 1);
        assert_eq!(
            store.read_draft(&drafts[0].id).unwrap().contents,
            "only copy"
        );
    }
}
