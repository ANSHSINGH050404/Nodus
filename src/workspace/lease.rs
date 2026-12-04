use anyhow::{Context, Result};
use fs2::FileExt;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    path::Path,
};

/// An OS-owned lock outside the vault. Process exit releases it, including crashes.
pub struct WorkspaceLease {
    _file: File,
}

impl WorkspaceLease {
    pub fn acquire(workspace: &Path) -> Result<Self> {
        let storage = dirs::data_local_dir()
            .context("this system has no local-data directory")?
            .join("Nodus")
            .join("workspace-locks");
        Self::at(workspace, &storage)
    }

    pub fn at(workspace: &Path, storage: &Path) -> Result<Self> {
        let canonical = fs::canonicalize(workspace).context("could not resolve workspace lock")?;
        let mut key = canonical.to_string_lossy().replace('\\', "/");
        if cfg!(windows) {
            key.make_ascii_lowercase();
        }
        fs::create_dir_all(storage).context("could not create workspace lock directory")?;
        let path = storage.join(format!("{:x}.lock", Sha256::digest(key.as_bytes())));
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)
            .context("could not open workspace lock")?;
        file.try_lock_exclusive().context("This workspace is already open in another Nodus window. Close it there before opening it here.")?;
        Ok(Self { _file: file })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_writer_can_hold_a_workspace_and_drop_releases_it() {
        let vault = tempfile::tempdir().unwrap();
        let storage = tempfile::tempdir().unwrap();
        let first = WorkspaceLease::at(vault.path(), storage.path()).unwrap();
        assert!(WorkspaceLease::at(&vault.path().join("."), storage.path()).is_err());
        drop(first);
        let reopened = WorkspaceLease::at(vault.path(), storage.path()).unwrap();
        assert_eq!(fs::read_dir(vault.path()).unwrap().count(), 0);
        drop(reopened);
    }

    #[test]
    fn distinct_workspaces_can_be_open_together() {
        let first = tempfile::tempdir().unwrap();
        let second = tempfile::tempdir().unwrap();
        let storage = tempfile::tempdir().unwrap();
        let _a = WorkspaceLease::at(first.path(), storage.path()).unwrap();
        let _b = WorkspaceLease::at(second.path(), storage.path()).unwrap();
    }
}
