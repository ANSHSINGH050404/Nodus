//! Serialize recovery writes without queueing a full copy on every keystroke.
use crate::{
    notes::NoteId,
    recovery::{DraftInfo, RecoveryStore, TrashInfo},
    workspace::WorkspaceLease,
};
use anyhow::{Context, Result};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex, Weak, mpsc},
};

// Enqueue without waiting under sustained disk stalls. A full queue is an
// explicit failure, including for a close that requires a durable copy.
const CAPACITY: usize = 32;

struct Pending {
    lease: Arc<WorkspaceLease>,
    workspace: PathBuf,
    note: NoteId,
    text: Mutex<Option<String>>,
}

impl Pending {
    fn take(&self) -> Option<String> {
        self.text.lock().ok()?.take()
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

    pub(super) fn capture(
        &mut self,
        lease: Arc<WorkspaceLease>,
        workspace: PathBuf,
        note: NoteId,
        text: &str,
    ) -> Result<()> {
        if let Some(last) = self.last.upgrade()
            && Arc::ptr_eq(&last.lease, &lease)
            && last.workspace == workspace
            && last.note == note
            && let Ok(mut slot) = last.text.lock()
            && let Some(contents) = slot.as_mut()
        {
            text.clone_into(contents);
            return Ok(());
        }
        let pending = Arc::new(Pending {
            lease,
            workspace,
            note,
            text: Mutex::new(Some(text.to_owned())),
        });
        self.enqueue(Job::Capture(pending.clone()))?;
        self.last = Arc::downgrade(&pending);
        Ok(())
    }

    pub(super) fn clear(
        &mut self,
        lease: Arc<WorkspaceLease>,
        workspace: PathBuf,
        note: NoteId,
    ) -> Result<()> {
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
