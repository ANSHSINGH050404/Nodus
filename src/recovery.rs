//! Durable unsaved drafts and recoverable deleted workspace entries.

use crate::{
    notes::{NoteId, is_safe_file_name},
    workspace::atomic_write,
};
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Write,
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

static NEXT_ID: AtomicU64 = AtomicU64::new(0);
static DRAFT_WRITES: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct DraftInfo {
    pub id: String,
    pub note: NoteId,
    pub captured_at: u64,
    pub bytes: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct DraftContents {
    pub contents: String,
    pub base_disk_contents: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct DraftRecord {
    info: DraftInfo,
    text: DraftContents,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct TrashInfo {
    pub id: String,
    pub relative: PathBuf,
    pub deleted_at: u64,
    pub is_folder: bool,
}

#[derive(Clone, Debug)]
pub struct RecoveryStore {
    workspace: PathBuf,
    root: PathBuf,
    session: String,
}

impl RecoveryStore {
    pub fn for_workspace(workspace: &Path) -> Result<Self> {
        let workspace =
            fs::canonicalize(workspace).context("could not resolve recovery workspace")?;
        let mut key = workspace.to_string_lossy().replace('\\', "/");
        if cfg!(windows) {
            key.make_ascii_lowercase();
        }
        let key = format!("{:x}", Sha256::digest(key.as_bytes()));
        let root = dirs::data_local_dir()
            .context("this system has no local-data directory")?
            .join("Nodus")
            .join("recovery")
            .join(key);
        Self::at(&workspace, &root)
    }

    /// An explicit storage root also allows isolated fixture tests.
    pub fn at(workspace: &Path, storage: &Path) -> Result<Self> {
        let workspace =
            fs::canonicalize(workspace).context("could not resolve recovery workspace")?;
        if !workspace.is_dir() {
            bail!("recovery workspace is not a folder");
        }
        fs::create_dir_all(storage).context("could not create recovery storage")?;
        let root = fs::canonicalize(storage).context("could not resolve recovery storage")?;
        if root.starts_with(&workspace) {
            bail!("recovery storage must be outside the workspace");
        }
        reject_link(&root)?;
        for folder in ["drafts", "trash"] {
            let path = root.join(folder);
            fs::create_dir_all(&path)?;
            reject_link(&path)?;
        }
        static SESSION: std::sync::OnceLock<String> = std::sync::OnceLock::new();
        let session = SESSION
            .get_or_init(|| {
                format!(
                    "{}-{}",
                    std::process::id(),
                    SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_nanos()
                )
            })
            .clone();
        Ok(Self {
            workspace,
            root,
            session,
        })
    }

    pub fn capture_current_draft(&self, note: &NoteId, contents: &str) -> Result<DraftInfo> {
        let base = if let Some(existing) = self.read_note_draft(note)? {
            existing.base_disk_contents
        } else {
            let path = checked_join(&self.workspace, note.as_path())?;
            match fs::read_to_string(&path) {
                Ok(text) => text,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
                Err(error) => {
                    return Err(error).context("could not read the draft's original file");
                }
            }
        };
        self.capture_draft(note, contents, &base)
    }

    pub fn capture_draft(
        &self,
        note: &NoteId,
        contents: &str,
        base_disk_contents: &str,
    ) -> Result<DraftInfo> {
        self.write_draft(
            note,
            contents,
            base_disk_contents,
            self.draft_id(note),
            false,
        )
    }

    /// A closed missing note must outlive the next editing session at this path.
    /// Repeated saves of identical text share one retained copy.
    pub(crate) fn retain_missing_draft(&self, note: &NoteId, contents: &str) -> Result<()> {
        let base = self
            .read_note_draft(note)?
            .map(|draft| draft.base_disk_contents)
            .unwrap_or_default();
        let mut hash = Sha256::new();
        hash.update(self.draft_id(note));
        hash.update([0]);
        hash.update(contents);
        let id = format!("{:x}", hash.finalize());
        self.write_draft(note, contents, &base, id, true)?;
        Ok(())
    }

    fn write_draft(
        &self,
        note: &NoteId,
        contents: &str,
        base_disk_contents: &str,
        id: String,
        retain: bool,
    ) -> Result<DraftInfo> {
        let _guard = DRAFT_WRITES
            .lock()
            .map_err(|_| anyhow::anyhow!("draft journal lock unavailable"))?;
        validate_relative(note.as_path())?;
        let info = DraftInfo {
            id: id.clone(),
            note: note.clone(),
            captured_at: timestamp()?,
            bytes: contents.len(),
        };
        let record = DraftRecord {
            info: info.clone(),
            text: DraftContents {
                contents: contents.into(),
                base_disk_contents: base_disk_contents.into(),
            },
        };
        let path = self.record_path("drafts", &id)?;
        if !retain || !path.try_exists()? {
            atomic_write(&path, &serde_json::to_string(&record)?)?;
        } else {
            let existing = self.draft_record(&id)?;
            if existing.info.note != *note || existing.text.contents != contents {
                bail!("retained draft does not match the missing note");
            }
        }
        if retain {
            // Never remove the working copy until the retained copy is durable.
            let current = self.record_path("drafts", &self.draft_id(note))?;
            if current.try_exists()? {
                fs::remove_file(current)?;
            }
        }
        Ok(info)
    }

    pub fn list_drafts(&self) -> Result<Vec<DraftInfo>> {
        let mut records = Vec::new();
        for id in self.record_ids("drafts")? {
            let record = self.draft_record(&id)?;
            records.push(record.info);
        }
        records.sort_by(|a, b| {
            b.captured_at
                .cmp(&a.captured_at)
                .then_with(|| a.note.cmp(&b.note))
        });
        Ok(records)
    }

    pub fn read_draft(&self, id: &str) -> Result<DraftContents> {
        Ok(self.draft_record(id)?.text)
    }

    pub fn read_note_draft(&self, note: &NoteId) -> Result<Option<DraftContents>> {
        validate_relative(note.as_path())?;
        let id = self.draft_id(note);
        let path = self.record_path("drafts", &id)?;
        if !path.try_exists()? {
            return Ok(None);
        }
        self.read_draft(&id).map(Some)
    }

    pub fn recover_draft(&self, id: &str) -> Result<NoteId> {
        let _guard = DRAFT_WRITES
            .lock()
            .map_err(|_| anyhow::anyhow!("draft journal lock unavailable"))?;
        let record = self.draft_record(id)?;
        let parent = record.info.note.parent().unwrap_or_default();
        let parent = match checked_join(&self.workspace, &parent) {
            Ok(path) if path.is_dir() => path,
            _ => self.workspace.clone(),
        };
        let title = format!("{} (recovered)", record.info.note.title());
        let extension = record
            .info
            .note
            .as_path()
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("md");
        let file_name = format!("{title}.{extension}");
        let path = write_unique_file(&parent, &file_name, record.text.contents.as_bytes())?;
        let note = NoteId::from_absolute(&self.workspace, &path)
            .context("recovered note escaped workspace")?;
        fs::remove_file(self.record_path("drafts", id)?)?;
        Ok(note)
    }

    pub fn discard_note_draft(&self, note: &NoteId) -> Result<()> {
        validate_relative(note.as_path())?;
        self.discard_draft(&self.draft_id(note))
    }

    pub fn discard_draft(&self, id: &str) -> Result<()> {
        let _guard = DRAFT_WRITES
            .lock()
            .map_err(|_| anyhow::anyhow!("draft journal lock unavailable"))?;
        let path = self.record_path("drafts", id)?;
        match fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.into()),
        }
    }

    /// Commit a complete backup before asking the OS to remove the original.
    /// If OS trash fails, the original and the recovery copy both remain.
    pub fn trash_entry(&self, relative: &Path) -> Result<TrashInfo> {
        validate_relative(relative)?;
        let source = checked_join(&self.workspace, relative)?;
        let is_folder = fs::symlink_metadata(&source)?.is_dir();
        let deleted_at = timestamp()?;
        let id = format!("{deleted_at}-{}", NEXT_ID.fetch_add(1, Ordering::Relaxed));
        let trash_root = self.folder("trash")?;
        let staging = tempfile::Builder::new()
            .prefix("pending-")
            .tempdir_in(&trash_root)?;
        copy_tree(&source, &staging.path().join("payload"))?;
        let info = TrashInfo {
            id: id.clone(),
            relative: relative.to_path_buf(),
            deleted_at,
            is_folder,
        };
        atomic_write(
            &staging.path().join("info.json"),
            &serde_json::to_string(&info)?,
        )?;
        let committed = trash_root.join(&id);
        if committed.exists() {
            bail!("recovery identifier collision; original is unchanged");
        }
        fs::rename(staging.path(), &committed)
            .context("could not commit recovery copy; original is unchanged")?;
        crate::workspace::move_to_os_trash(&source).context(
            "could not move original to OS trash; original and Nodus recovery copy were retained",
        )?;
        Ok(info)
    }

    pub fn list_trash(&self) -> Result<Vec<TrashInfo>> {
        let mut records = Vec::new();
        for entry in fs::read_dir(self.folder("trash")?)? {
            let entry = entry?;
            let id = entry.file_name().to_string_lossy().into_owned();
            if id.starts_with("pending-") {
                continue;
            }
            records.push(self.trash_info(&id)?);
        }
        records.sort_by(|a, b| {
            b.deleted_at
                .cmp(&a.deleted_at)
                .then_with(|| a.id.cmp(&b.id))
        });
        Ok(records)
    }

    pub fn restore_trash(&self, id: &str) -> Result<PathBuf> {
        let info = self.trash_info(id)?;
        let source = self.trash_path(id)?.join("payload");
        let parent_relative = info.relative.parent().unwrap_or(Path::new(""));
        let parent = match checked_join(&self.workspace, parent_relative) {
            Ok(path) if path.is_dir() => path,
            _ => self.workspace.clone(),
        };
        let name = info
            .relative
            .file_name()
            .context("missing deleted filename")?
            .to_str()
            .context("deleted filename is not UTF-8")?;
        let target = if info.is_folder {
            let target = reserve_unique_directory(&parent, name)?;
            if let Err(error) = copy_directory_contents(&source, &target) {
                // Keep the original recovery copy when a restore is interrupted.
                return Err(error).context("restore incomplete; recovery copy is retained");
            }
            target
        } else {
            write_unique_file(&parent, name, &fs::read(&source)?)?
        };
        let relative = target.strip_prefix(&self.workspace)?.to_path_buf();
        self.delete_trash(id)?;
        Ok(relative)
    }

    pub fn delete_trash(&self, id: &str) -> Result<()> {
        let path = self.trash_path(id)?;
        check_tree(&path)?;
        fs::remove_dir_all(&path).context("could not remove deleted recovery entry")
    }

    pub fn empty_trash(&self) -> Result<()> {
        for info in self.list_trash()? {
            self.delete_trash(&info.id)?;
        }
        Ok(())
    }

    fn draft_id(&self, note: &NoteId) -> String {
        format!(
            "{:x}-{}",
            Sha256::digest(note.to_string().as_bytes()),
            self.session
        )
    }

    fn draft_record(&self, id: &str) -> Result<DraftRecord> {
        let record: DraftRecord =
            serde_json::from_str(&fs::read_to_string(self.record_path("drafts", id)?)?)?;
        validate_relative(record.info.note.as_path())?;
        if record.info.id != id {
            bail!("draft identifier mismatch");
        }
        Ok(record)
    }

    fn trash_info(&self, id: &str) -> Result<TrashInfo> {
        let path = self.trash_path(id)?.join("info.json");
        reject_link(&path)?;
        let info: TrashInfo = serde_json::from_str(&fs::read_to_string(path)?)?;
        validate_relative(&info.relative)?;
        if info.id != id {
            bail!("trash identifier mismatch");
        }
        let payload = self.trash_path(id)?.join("payload");
        reject_link(&payload)?;
        if fs::metadata(payload)?.is_dir() != info.is_folder {
            bail!("trash payload type mismatch");
        }
        Ok(info)
    }

    fn folder(&self, folder: &str) -> Result<PathBuf> {
        reject_link(&self.root)?;
        let path = self.root.join(folder);
        reject_link(&path)?;
        Ok(path)
    }

    fn record_path(&self, folder: &str, id: &str) -> Result<PathBuf> {
        validate_id(id)?;
        let path = self.folder(folder)?.join(format!("{id}.json"));
        if path.exists() {
            reject_link(&path)?;
        }
        Ok(path)
    }

    fn trash_path(&self, id: &str) -> Result<PathBuf> {
        validate_id(id)?;
        let path = self.folder("trash")?.join(id);
        reject_link(&path)?;
        Ok(path)
    }

    fn record_ids(&self, folder: &str) -> Result<Vec<String>> {
        let mut ids = Vec::new();
        for entry in fs::read_dir(self.folder(folder)?)? {
            let entry = entry?;
            reject_link(&entry.path())?;
            if entry.path().extension().is_some_and(|e| e == "json") {
                if let Some(id) = entry.path().file_stem().and_then(|s| s.to_str()) {
                    validate_id(id)?;
                    ids.push(id.into());
                }
            }
        }
        Ok(ids)
    }
}

fn timestamp() -> Result<u64> {
    Ok(SystemTime::now()
        .duration_since(UNIX_EPOCH)?
        .as_millis()
        .try_into()?)
}
fn validate_id(id: &str) -> Result<()> {
    if id.is_empty() || id.len() > 100 || !id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-') {
        bail!("invalid recovery identifier");
    }
    Ok(())
}
fn validate_relative(path: &Path) -> Result<()> {
    if path.as_os_str().is_empty()
        || !path.components().all(|c| match c {
            Component::Normal(s) => s.to_str().is_some_and(is_safe_file_name),
            _ => false,
        })
    {
        bail!("invalid workspace-relative recovery path");
    }
    Ok(())
}
fn checked_join(root: &Path, relative: &Path) -> Result<PathBuf> {
    reject_link(root)?;
    let mut path = root.to_path_buf();
    for component in relative.components() {
        let Component::Normal(name) = component else {
            bail!("recovery path escaped workspace");
        };
        if !name.to_str().is_some_and(is_safe_file_name) {
            bail!("invalid recovery path component");
        }
        path.push(name);
        if fs::symlink_metadata(&path).is_ok() {
            reject_link(&path)?;
        }
    }
    Ok(path)
}
fn reject_link(path: &Path) -> Result<()> {
    let metadata = fs::symlink_metadata(path)
        .with_context(|| format!("could not inspect {}", path.display()))?;
    if metadata.file_type().is_symlink() {
        bail!("recovery does not follow symbolic links");
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & 0x400 != 0 {
            bail!("recovery does not follow reparse points");
        }
    }
    if !metadata.is_file() && !metadata.is_dir() {
        bail!("unsupported recovery entry");
    }
    Ok(())
}
fn check_tree(path: &Path) -> Result<()> {
    reject_link(path)?;
    if path.is_dir() {
        for entry in fs::read_dir(path)? {
            check_tree(&entry?.path())?;
        }
    }
    Ok(())
}
fn copy_tree(source: &Path, target: &Path) -> Result<()> {
    reject_link(source)?;
    if source.is_dir() {
        fs::create_dir(target)?;
        copy_directory_contents(source, target)?;
    } else {
        let bytes = fs::read(source)?;
        write_new_file(target, &bytes)?;
    }
    Ok(())
}
fn copy_directory_contents(source: &Path, target: &Path) -> Result<()> {
    reject_link(source)?;
    reject_link(target)?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        copy_tree(&entry.path(), &target.join(entry.file_name()))?;
    }
    Ok(())
}
fn write_new_file(path: &Path, contents: &[u8]) -> Result<()> {
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    file.write_all(contents)?;
    file.sync_all()?;
    Ok(())
}
fn candidate(parent: &Path, name: &str, index: usize) -> PathBuf {
    if index == 0 {
        return parent.join(name);
    }
    let path = Path::new(name);
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let extension = path
        .extension()
        .map(|s| format!(".{}", s.to_string_lossy()))
        .unwrap_or_default();
    parent.join(format!("{stem} ({index}){extension}"))
}
fn write_unique_file(parent: &Path, name: &str, contents: &[u8]) -> Result<PathBuf> {
    reject_link(parent)?;
    for index in 0..10_000 {
        let path = candidate(parent, name, index);
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut file) => {
                file.write_all(contents)?;
                file.sync_all()?;
                return Ok(path);
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error.into()),
        }
    }
    bail!("too many recovered entries with the same name")
}
fn reserve_unique_directory(parent: &Path, name: &str) -> Result<PathBuf> {
    reject_link(parent)?;
    for index in 0..10_000 {
        let path = candidate(parent, name, index);
        match fs::create_dir(&path) {
            Ok(()) => return Ok(path),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    }
    bail!("too many recovered folders with the same name")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (tempfile::TempDir, tempfile::TempDir, RecoveryStore) {
        let workspace = tempfile::tempdir().unwrap();
        let storage = tempfile::tempdir().unwrap();
        let store = RecoveryStore::at(workspace.path(), storage.path()).unwrap();
        (workspace, storage, store)
    }

    #[test]
    fn first_edit_after_external_deletion_survives_journal_reopen() {
        let (workspace, storage, store) = fixture();
        let note = NoteId::parse("Deleted.md").unwrap();
        fs::write(workspace.path().join("Deleted.md"), "old file").unwrap();
        fs::remove_file(workspace.path().join("Deleted.md")).unwrap();
        let draft = store
            .capture_current_draft(&note, "new unsaved text")
            .unwrap();
        drop(store);
        let reopened = RecoveryStore::at(workspace.path(), storage.path()).unwrap();
        assert_eq!(
            reopened.read_draft(&draft.id).unwrap().contents,
            "new unsaved text"
        );
        let restored = reopened.recover_draft(&draft.id).unwrap();
        assert_eq!(
            fs::read_to_string(restored.to_absolute(workspace.path())).unwrap(),
            "new unsaved text"
        );
        assert!(!workspace.path().join("Deleted.md").exists());
    }

    #[test]
    fn current_draft_preserves_its_original_base_and_rejects_other_read_failures() {
        let (workspace, _storage, store) = fixture();
        let note = NoteId::parse("A.md").unwrap();
        fs::write(workspace.path().join("A.md"), "original").unwrap();
        let draft = store.capture_current_draft(&note, "first edit").unwrap();
        fs::write(workspace.path().join("A.md"), "external").unwrap();
        store.capture_current_draft(&note, "second edit").unwrap();
        let text = store.read_draft(&draft.id).unwrap();
        assert_eq!(text.base_disk_contents, "original");
        assert_eq!(text.contents, "second edit");
        fs::create_dir(workspace.path().join("NotAFile.md")).unwrap();
        assert!(
            store
                .capture_current_draft(&NoteId::parse("NotAFile.md").unwrap(), "unsaved")
                .is_err()
        );
        assert_eq!(store.list_drafts().unwrap().len(), 1);
    }

    #[test]
    fn editing_a_new_session_preserves_unrecovered_crash_draft() {
        let (workspace, _storage, store) = fixture();
        let note = NoteId::parse("Idea.md").unwrap();
        fs::write(workspace.path().join("Idea.md"), "saved").unwrap();
        let old = store
            .capture_draft(&note, "precious unsaved work", "saved")
            .unwrap();
        let mut restarted = store.clone();
        restarted.session = "123-456".into();
        let new = restarted
            .capture_draft(&note, "new typing", "saved")
            .unwrap();
        assert_ne!(old.id, new.id);
        restarted.discard_note_draft(&note).unwrap();
        assert_eq!(
            restarted.read_draft(&old.id).unwrap().contents,
            "precious unsaved work"
        );
        assert_eq!(restarted.list_drafts().unwrap().len(), 1);
    }

    #[test]
    fn drafts_survive_reopen_and_recovery_never_overwrites_current_note() {
        let (workspace, storage, store) = fixture();
        let note = NoteId::parse("Idea.md").unwrap();
        fs::write(workspace.path().join("Idea.md"), "changed externally").unwrap();
        let info = store
            .capture_draft(&note, "unsaved text", "base text")
            .unwrap();
        let store = RecoveryStore::at(workspace.path(), storage.path()).unwrap();
        assert_eq!(store.list_drafts().unwrap(), vec![info.clone()]);
        assert_eq!(
            store.read_draft(&info.id).unwrap().base_disk_contents,
            "base text"
        );
        let recovered = store.recover_draft(&info.id).unwrap();
        assert_eq!(recovered.to_string(), "Idea (recovered).md");
        assert_eq!(
            fs::read_to_string(workspace.path().join("Idea.md")).unwrap(),
            "changed externally"
        );
        assert_eq!(
            fs::read_to_string(recovered.to_absolute(workspace.path())).unwrap(),
            "unsaved text"
        );
        assert!(store.list_drafts().unwrap().is_empty());
    }

    #[test]
    fn captures_replace_one_draft_per_note_and_discard_is_idempotent() {
        let (_workspace, _storage, store) = fixture();
        let note = NoteId::parse("A.md").unwrap();
        store.capture_draft(&note, "first", "base").unwrap();
        let info = store.capture_draft(&note, "second", "base").unwrap();
        assert_eq!(store.list_drafts().unwrap().len(), 1);
        assert_eq!(store.read_draft(&info.id).unwrap().contents, "second");
        store.discard_note_draft(&note).unwrap();
        store.discard_note_draft(&note).unwrap();
        assert!(store.list_drafts().unwrap().is_empty());
    }

    #[test]
    fn trash_folder_restore_uses_unique_path_and_keeps_all_content() {
        let (workspace, _storage, store) = fixture();
        let source = workspace.path().join("Folder");
        fs::create_dir(&source).unwrap();
        fs::write(source.join("A.md"), "note").unwrap();
        fs::write(source.join("image.bin"), [0, 1, 255]).unwrap();
        // Exercise the durable committed backup without changing the OS trash.
        let id = "123-4";
        let entry = store.folder("trash").unwrap().join(id);
        fs::create_dir(&entry).unwrap();
        copy_tree(&source, &entry.join("payload")).unwrap();
        let info = TrashInfo {
            id: id.into(),
            relative: PathBuf::from("Folder"),
            deleted_at: 123,
            is_folder: true,
        };
        atomic_write(
            &entry.join("info.json"),
            &serde_json::to_string(&info).unwrap(),
        )
        .unwrap();
        let restored = store.restore_trash(id).unwrap();
        assert_eq!(restored, PathBuf::from("Folder (1)"));
        assert_eq!(
            fs::read(workspace.path().join(restored).join("image.bin")).unwrap(),
            [0, 1, 255]
        );
        assert_eq!(fs::read_to_string(source.join("A.md")).unwrap(), "note");
        assert!(store.list_trash().unwrap().is_empty());
    }

    #[cfg(windows)]
    #[test]
    fn renamed_unicode_note_can_be_trashed_from_an_mta_worker_and_restored() {
        // GPUI may have already initialized pooled workers as MTA. Shell trash
        // must own a different thread rather than trying to change that worker.
        #[link(name = "ole32")]
        unsafe extern "system" {
            fn CoInitializeEx(reserved: *const std::ffi::c_void, mode: u32) -> i32;
            fn CoUninitialize();
        }
        std::thread::spawn(|| {
            let initialized = unsafe { CoInitializeEx(std::ptr::null(), 0) };
            assert!(initialized >= 0);
            struct Apartment;
            impl Drop for Apartment {
                fn drop(&mut self) {
                    unsafe { CoUninitialize() };
                }
            }
            let _apartment = Apartment;
            let root = tempfile::tempdir().unwrap();
            let storage = tempfile::tempdir().unwrap();
            let store = RecoveryStore::at(root.path(), storage.path()).unwrap();
            let original =
                crate::workspace::create_note(root.path(), Path::new(""), "QA é 東京").unwrap();
            let duplicate =
                crate::workspace::create_note(root.path(), Path::new(""), "QA é 東京").unwrap();
            let renamed =
                crate::workspace::rename_entry(root.path(), duplicate.as_path(), "QA Renamed")
                    .unwrap();
            let entry = store.trash_entry(&renamed).unwrap();
            assert!(!root.path().join(&renamed).exists());
            assert!(root.path().join(original.as_path()).exists());
            let restored = store.restore_trash(&entry.id).unwrap();
            assert_eq!(std::fs::read(root.path().join(restored)).unwrap(), b"");
            assert!(store.list_trash().unwrap().is_empty());
        })
        .join()
        .unwrap();
    }

    #[test]
    fn rejects_path_traversal_and_corrupt_metadata_without_touching_workspace() {
        let (workspace, _storage, store) = fixture();
        assert!(store.trash_entry(Path::new("../outside")).is_err());
        assert!(store.trash_entry(Path::new("")).is_err());
        assert!(store.read_draft("../../outside").is_err());
        let path = store.record_path("drafts", "abc").unwrap();
        fs::write(path,r#"{"info":{"id":"abc","note":"../outside","captured_at":1,"bytes":1},"text":{"contents":"a","base_disk_contents":"b"}}"#).unwrap();
        assert!(store.read_draft("abc").is_err());
        assert!(fs::read_dir(workspace.path()).unwrap().next().is_none());
    }

    #[cfg(unix)]
    #[test]
    fn rejects_symlinked_source_and_restore_parent() {
        use std::os::unix::fs::symlink;
        let (workspace, _storage, store) = fixture();
        let outside = tempfile::tempdir().unwrap();
        fs::write(outside.path().join("A.md"), "external").unwrap();
        symlink(outside.path(), workspace.path().join("Linked")).unwrap();
        assert!(store.trash_entry(Path::new("Linked/A.md")).is_err());
        let note = NoteId::parse("Linked/A.md").unwrap();
        let draft = store.capture_draft(&note, "recovered", "base").unwrap();
        let recovered = store.recover_draft(&draft.id).unwrap();
        assert_eq!(recovered.to_string(), "A (recovered).md");
        assert_eq!(
            fs::read_to_string(outside.path().join("A.md")).unwrap(),
            "external"
        );
    }
}
