//! Local recovery snapshots for notes, stored outside the workspace.

use anyhow::{Context, Result, bail};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::notes::{NoteId, is_safe_file_name};
use crate::workspace::atomic_write;

static NEXT_ID: AtomicU64 = AtomicU64::new(0);
const APP_DIR: &str = "Nodus";

/// Metadata for a saved copy of a note's previous contents.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SnapshotInfo {
    pub id: String,
    pub note: NoteId,
    pub captured_at: SystemTime,
    pub bytes: usize,
}

/// Stores note snapshots under the operating system's local-data directory.
#[derive(Clone, Debug)]
pub struct HistoryStore {
    root: PathBuf,
}

/// Moves are reversible until the note rename has committed.
pub(crate) struct HistoryMove {
    moved: Vec<(PathBuf, PathBuf)>,
    committed: bool,
}

impl HistoryMove {
    pub(crate) fn commit(mut self) {
        self.committed = true;
    }
}

impl Drop for HistoryMove {
    fn drop(&mut self) {
        if !self.committed {
            for (source, destination) in self.moved.iter().rev() {
                // Do not replace a snapshot created while the rename was running.
                if !source.exists() {
                    let _ = fs::rename(destination, source);
                }
            }
        }
    }
}

impl HistoryStore {
    /// Merge the old note's snapshots into its new identity without replacing
    /// any history from an earlier note at the destination. Failure rolls back.
    pub(crate) fn move_note(&self, old: &NoteId, new: &NoteId) -> Result<HistoryMove> {
        validate_note(old)?;
        validate_note(new)?;
        let mut transaction = HistoryMove {
            moved: Vec::new(),
            committed: false,
        };
        let snapshots = self.list(old)?;
        if snapshots.is_empty() {
            return Ok(transaction);
        }
        let source = self.note_directory(old).join("snapshots");
        let destination = self.note_directory(new).join("snapshots");
        fs::create_dir_all(&destination)?;
        // On case-insensitive filesystems both identities may already refer
        // to the same directory; no migration is needed in that case.
        if fs::canonicalize(&source)? == fs::canonicalize(&destination)? {
            return Ok(transaction);
        }
        for snapshot in &snapshots {
            let name = format!("{}.md", snapshot.id);
            if destination.join(&name).try_exists()? {
                bail!(
                    "Destination history already contains snapshot {}; nothing was renamed",
                    snapshot.id
                );
            }
        }
        for snapshot in snapshots {
            let name = format!("{}.md", snapshot.id);
            let from = source.join(&name);
            let to = destination.join(&name);
            fs::rename(&from, &to).context("Could not transfer note history")?;
            transaction.moved.push((from, to));
        }
        Ok(transaction)
    }

    #[cfg(test)]
    pub(crate) fn at(root: PathBuf) -> Self {
        Self { root }
    }

    /// Open the history area associated with an absolute workspace path.
    pub fn for_workspace(workspace: &Path) -> Result<Self> {
        let absolute = std::path::absolute(workspace)
            .with_context(|| format!("could not make {} absolute", workspace.display()))?;
        let key = workspace_key(&absolute);
        let base = dirs::data_local_dir().context("this system has no local-data directory")?;
        let root = base.join(APP_DIR).join("history").join(key);
        fs::create_dir_all(&root)
            .with_context(|| format!("could not create history directory {}", root.display()))?;
        Ok(Self { root })
    }

    /// Save the previous contents before a note is written, unless the latest
    /// snapshot already contains exactly the same text.
    pub fn capture_before_write(
        &self,
        note: &NoteId,
        old_contents: &str,
    ) -> Result<Option<SnapshotInfo>> {
        validate_note(note)?;
        if let Some(latest) = self.list(note)?.first()
            && self.read(latest)? == old_contents
        {
            return Ok(None);
        }

        let captured_at = SystemTime::now();
        let nanos = captured_at
            .duration_since(UNIX_EPOCH)
            .context("system clock is before the Unix epoch")?
            .as_nanos();
        let sequence = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let id = format!("{nanos:039}-{sequence:020}");
        let directory = self.note_directory(note).join("snapshots");
        fs::create_dir_all(&directory)
            .with_context(|| format!("could not create {}", directory.display()))?;
        atomic_write(&directory.join(format!("{id}.md")), old_contents)?;

        Ok(Some(SnapshotInfo {
            id,
            note: note.clone(),
            captured_at,
            bytes: old_contents.len(),
        }))
    }

    /// List snapshots for a note, newest first.
    pub fn list(&self, note: &NoteId) -> Result<Vec<SnapshotInfo>> {
        validate_note(note)?;
        let directory = self.note_directory(note).join("snapshots");
        let entries = match fs::read_dir(&directory) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => {
                return Err(error)
                    .with_context(|| format!("could not read {}", directory.display()));
            }
        };

        let mut snapshots = Vec::new();
        for entry in entries {
            let entry = entry.with_context(|| format!("could not read {}", directory.display()))?;
            if !entry
                .file_type()
                .with_context(|| format!("could not inspect {}", entry.path().display()))?
                .is_file()
            {
                continue;
            }
            let Some(id) = entry
                .path()
                .file_stem()
                .and_then(|stem| stem.to_str())
                .filter(|id| valid_snapshot_id(id))
                .map(str::to_owned)
            else {
                continue;
            };
            let Some(nanos) = id
                .split_once('-')
                .and_then(|(nanos, _)| nanos.parse::<u128>().ok())
            else {
                continue;
            };
            let captured_at = UNIX_EPOCH
                .checked_add(std::time::Duration::new(
                    (nanos / 1_000_000_000) as u64,
                    (nanos % 1_000_000_000) as u32,
                ))
                .context("snapshot timestamp is out of range")?;
            let bytes = usize::try_from(
                entry
                    .metadata()
                    .with_context(|| format!("could not inspect {}", entry.path().display()))?
                    .len(),
            )
            .context("snapshot is too large for this platform")?;
            snapshots.push(SnapshotInfo {
                id,
                note: note.clone(),
                captured_at,
                bytes,
            });
        }
        snapshots.sort_by(|left, right| right.id.cmp(&left.id));
        Ok(snapshots)
    }

    /// Read snapshot contents after verifying that its identifier is a safe
    /// filename and that its note path is a valid workspace-relative path.
    pub fn read(&self, snapshot: &SnapshotInfo) -> Result<String> {
        validate_note(&snapshot.note)?;
        if !valid_snapshot_id(&snapshot.id) {
            bail!("invalid snapshot identifier");
        }
        let path = self
            .note_directory(&snapshot.note)
            .join("snapshots")
            .join(format!("{}.md", snapshot.id));
        fs::read_to_string(&path)
            .with_context(|| format!("could not read snapshot {}", path.display()))
    }

    fn note_directory(&self, note: &NoteId) -> PathBuf {
        self.root.join("notes").join(note.as_path())
    }
}

fn validate_note(note: &NoteId) -> Result<()> {
    if NoteId::parse(note.as_path()).as_ref() != Some(note)
        || !note.as_path().components().all(|component| {
            component
                .as_os_str()
                .to_str()
                .is_some_and(is_safe_file_name)
        })
    {
        bail!("note path is not a safe workspace-relative path");
    }
    Ok(())
}

fn valid_snapshot_id(id: &str) -> bool {
    let Some((timestamp, sequence)) = id.split_once('-') else {
        return false;
    };
    timestamp.len() == 39
        && sequence.len() == 20
        && timestamp.bytes().all(|byte| byte.is_ascii_digit())
        && sequence.bytes().all(|byte| byte.is_ascii_digit())
}

/// Stable FNV-1a key of a normalized absolute workspace path.
fn workspace_key(path: &Path) -> String {
    let mut normalized = path.to_string_lossy().replace('\\', "/");
    if cfg!(windows) {
        normalized.make_ascii_lowercase();
    }
    let hash = normalized
        .bytes()
        .fold(0xcbf29ce484222325u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
        });
    format!("{hash:016x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn note_history_move_merges_existing_history_and_rolls_back_until_committed() {
        let storage = tempfile::tempdir().unwrap();
        let history = HistoryStore::at(storage.path().into());
        let old = NoteId::parse("Old.md").unwrap();
        let new = NoteId::parse("New.md").unwrap();
        history.capture_before_write(&old, "old version").unwrap();
        history
            .capture_before_write(&new, "previous destination")
            .unwrap();
        {
            let _uncommitted = history.move_note(&old, &new).unwrap();
            assert!(history.list(&old).unwrap().is_empty());
            assert_eq!(history.list(&new).unwrap().len(), 2);
        }
        assert_eq!(history.list(&old).unwrap().len(), 1);
        assert_eq!(history.list(&new).unwrap().len(), 1);
        history.move_note(&old, &new).unwrap().commit();
        assert!(history.list(&old).unwrap().is_empty());
        let contents: Vec<_> = history
            .list(&new)
            .unwrap()
            .iter()
            .map(|snapshot| history.read(snapshot).unwrap())
            .collect();
        assert!(contents.contains(&"old version".to_string()));
        assert!(contents.contains(&"previous destination".to_string()));
    }

    #[test]
    fn colliding_history_snapshot_is_never_overwritten() {
        let storage = tempfile::tempdir().unwrap();
        let history = HistoryStore::at(storage.path().into());
        let old = NoteId::parse("Old.md").unwrap();
        let new = NoteId::parse("New.md").unwrap();
        let snapshot = history.capture_before_write(&old, "old").unwrap().unwrap();
        let destination = history.note_directory(&new).join("snapshots");
        fs::create_dir_all(&destination).unwrap();
        atomic_write(
            &destination.join(format!("{}.md", snapshot.id)),
            "destination",
        )
        .unwrap();
        assert!(history.move_note(&old, &new).is_err());
        assert_eq!(history.read(&snapshot).unwrap(), "old");
        assert_eq!(
            history.read(&history.list(&new).unwrap()[0]).unwrap(),
            "destination"
        );
    }

    #[test]
    fn captures_deduplicates_lists_and_reads_previous_versions() {
        let workspace = tempfile::tempdir().unwrap();
        // Keep the test self-contained instead of writing to the user's OS
        // data directory (which may be unavailable in CI or sandboxed runs).
        let history = HistoryStore {
            root: workspace.path().join("history"),
        };
        let note = NoteId::parse("Inbox/Idea.md").unwrap();

        let first = history
            .capture_before_write(&note, "first version")
            .unwrap()
            .unwrap();
        assert!(
            history
                .capture_before_write(&note, "first version")
                .unwrap()
                .is_none()
        );
        let second = history
            .capture_before_write(&note, "second version")
            .unwrap()
            .unwrap();

        let versions = history.list(&note).unwrap();
        assert_eq!(versions.len(), 2);
        assert_eq!(versions[0].id, second.id);
        assert_eq!(history.read(&versions[1]).unwrap(), "first version");
        assert_eq!(history.read(&versions[0]).unwrap(), "second version");
        assert_eq!(first.note, note);
    }
}
