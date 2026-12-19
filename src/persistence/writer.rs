//! One serialized writer, with at most one waiting snapshot. Foreground callers
//! only replace the mailbox; durability barriers wait for the worker's reply.
use std::sync::{Arc, Mutex, mpsc};

type Reply = async_channel::Sender<Result<(), String>>;
struct Job<T> {
    value: T,
    replies: Vec<Reply>,
}

pub(super) struct Writer<T> {
    wake: mpsc::SyncSender<()>,
    pending: Arc<Mutex<Option<Job<T>>>>,
}

impl<T> std::fmt::Debug for Writer<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Writer").finish_non_exhaustive()
    }
}

impl<T: Send + 'static> Writer<T> {
    pub(super) fn start(
        write: impl Fn(T) -> Result<(), String> + Send + 'static,
    ) -> Result<Self, String> {
        let (wake, receiver) = mpsc::sync_channel(1);
        let pending = Arc::new(Mutex::new(None::<Job<T>>));
        let mailbox = pending.clone();
        std::thread::Builder::new()
            .name("nodus-state".into())
            .spawn(move || {
                while receiver.recv().is_ok() {
                    let job = mailbox.lock().unwrap().take();
                    if let Some(job) = job {
                        let result = write(job.value);
                        for reply in job.replies {
                            let _ = reply.try_send(result.clone());
                        }
                    }
                }
            })
            .map_err(|error| format!("Could not start session writer: {error}"))?;
        Ok(Self { wake, pending })
    }

    pub(super) fn submit(
        &self,
        value: T,
    ) -> Result<async_channel::Receiver<Result<(), String>>, String> {
        let (reply, receiver) = async_channel::bounded(1);
        let mut pending = self.pending.lock().unwrap();
        let mut replies = pending.take().map_or_else(Vec::new, |job| job.replies);
        replies.push(reply);
        *pending = Some(Job { value, replies });
        match self.wake.try_send(()) {
            Ok(()) | Err(mpsc::TrySendError::Full(())) => Ok(receiver),
            Err(mpsc::TrySendError::Disconnected(())) => {
                pending.take();
                Err("Session writer stopped. Restart Nodus before closing.".into())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn stalled_write_does_not_block_submission_and_latest_snapshot_wins() {
        let (started, start) = mpsc::channel();
        let (release, resume) = mpsc::channel();
        let writes = Arc::new(Mutex::new(Vec::new()));
        let recorded = writes.clone();
        let writer = Writer::start(move |value| {
            if value == 1 {
                started.send(()).unwrap();
                resume.recv().unwrap();
            }
            recorded.lock().unwrap().push(value);
            Ok(())
        })
        .unwrap();
        let first = writer.submit(1).unwrap();
        start.recv_timeout(Duration::from_secs(5)).unwrap();
        let second = writer.submit(2).unwrap();
        let last = writer.submit(3).unwrap();
        assert!(second.try_recv().is_err());
        release.send(()).unwrap();
        first.recv_blocking().unwrap().unwrap();
        second.recv_blocking().unwrap().unwrap();
        last.recv_blocking().unwrap().unwrap();
        assert_eq!(*writes.lock().unwrap(), [1, 3]);
    }

    #[test]
    fn failed_write_is_reported_and_worker_can_retry() {
        let writer = Writer::start(|value| {
            if value {
                Ok(())
            } else {
                Err("disk full".into())
            }
        })
        .unwrap();
        assert_eq!(
            writer.submit(false).unwrap().recv_blocking().unwrap(),
            Err("disk full".into())
        );
        writer
            .submit(true)
            .unwrap()
            .recv_blocking()
            .unwrap()
            .unwrap();
    }
}
