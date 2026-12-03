//! Versioned workspace backups with integrity-checked restoration into a new folder.
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::{Component, Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BackupFile {
    pub relative: PathBuf,
    pub bytes: u64,
    pub sha256: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BackupManifest {
    pub version: u32,
    pub created_at: u64,
    pub files: Vec<BackupFile>,
}
#[derive(Clone, Debug)]
pub struct BackupPreview {
    pub backup: PathBuf,
    pub manifest: BackupManifest,
    pub missing: usize,
    pub changed: usize,
}

fn reject_link(path: &Path) -> Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    ensure!(
        !metadata.file_type().is_symlink(),
        "Symbolic links are excluded from backups: {}",
        path.display()
    );
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        ensure!(
            metadata.file_attributes() & 0x400 == 0,
            "Linked folders are excluded from backups"
        );
    }
    Ok(())
}
fn relative(path: &Path) -> Result<()> {
    ensure!(
        path.to_str().is_some_and(|path| !path.contains('\\')),
        "Backup paths must use portable forward slashes"
    );
    ensure!(
        !path.as_os_str().is_empty()
            && path.components().all(|c| matches!(c, Component::Normal(_))),
        "Invalid backup path"
    );
    Ok(())
}
fn checked(root: &Path, path: &Path) -> Result<PathBuf> {
    relative(path)?;
    let mut result = root.to_path_buf();
    for part in path.components() {
        result.push(part.as_os_str());
        reject_link(&result)?;
    }
    ensure!(result.starts_with(root), "Backup path escaped its root");
    Ok(result)
}
fn digest(path: &Path) -> Result<(u64, String)> {
    let mut input = fs::File::open(path)?;
    let mut hash = Sha256::new();
    let mut buffer = [0u8; 65536];
    let mut bytes = 0;
    loop {
        let count = input.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        hash.update(&buffer[..count]);
        bytes += count as u64;
    }
    Ok((bytes, format!("{:x}", hash.finalize())))
}
fn copy_verified(source: &Path, target: &Path) -> Result<(u64, String)> {
    let mut input = fs::File::open(source)?;
    let mut output = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(target)?;
    let mut hash = Sha256::new();
    let mut buffer = [0u8; 65536];
    let mut bytes = 0;
    loop {
        let count = input.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        output.write_all(&buffer[..count])?;
        hash.update(&buffer[..count]);
        bytes += count as u64;
    }
    output.sync_all()?;
    Ok((bytes, format!("{:x}", hash.finalize())))
}
fn excluded(name: &std::ffi::OsStr) -> bool {
    name.to_str()
        .is_some_and(|n| n.starts_with('.') || matches!(n, "node_modules" | "target"))
}
fn walk(root: &Path, folder: &Path, files: &mut Vec<PathBuf>) -> Result<()> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        if excluded(&entry.file_name()) {
            continue;
        }
        let path = entry.path();
        reject_link(&path)?;
        let metadata = entry.metadata()?;
        if metadata.is_dir() {
            walk(root, &path, files)?;
        } else if metadata.is_file() {
            let portable = path
                .strip_prefix(root)?
                .components()
                .map(|part| {
                    part.as_os_str()
                        .to_str()
                        .context("Backup filenames must be UTF-8")
                })
                .collect::<Result<Vec<_>>>()?
                .join("/");
            let portable = PathBuf::from(portable);
            relative(&portable)?;
            files.push(portable);
        } else {
            bail!("Unsupported workspace entry: {}", path.display());
        }
    }
    Ok(())
}

pub fn create_backup(workspace: &Path, destination_parent: &Path) -> Result<PathBuf> {
    reject_link(workspace)?;
    reject_link(destination_parent)?;
    let root = fs::canonicalize(workspace)?;
    let destination = fs::canonicalize(destination_parent)?;
    ensure!(
        root.is_dir() && destination.is_dir(),
        "Choose existing folders"
    );
    ensure!(
        !destination.starts_with(&root),
        "Choose a backup location outside the workspace"
    );
    let created_at = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
    let staging = tempfile::Builder::new()
        .prefix(&format!("Nodus-backup-{created_at}-"))
        .tempdir_in(destination)?;
    fs::create_dir(staging.path().join("files"))?;
    let mut paths = Vec::new();
    walk(&root, &root, &mut paths)?;
    paths.sort();
    let mut files = Vec::new();
    for relative in paths {
        let source = checked(&root, &relative)?;
        let target = staging.path().join("files").join(&relative);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        let (bytes, sha256) = copy_verified(&source, &target)?;
        ensure!(
            digest(&source)? == (bytes, sha256.clone()),
            "Workspace changed during backup; retry: {}",
            relative.display()
        );
        files.push(BackupFile {
            relative,
            bytes,
            sha256,
        });
    }
    let manifest = BackupManifest {
        version: 1,
        created_at,
        files,
    };
    crate::workspace::atomic_write(
        &staging.path().join("manifest.json"),
        &serde_json::to_string_pretty(&manifest)?,
    )?;
    Ok(staging.keep())
}
fn load(backup: &Path) -> Result<(PathBuf, BackupManifest)> {
    reject_link(backup)?;
    let root = fs::canonicalize(backup)?;
    reject_link(&root.join("manifest.json"))?;
    let manifest: BackupManifest = serde_json::from_slice(&fs::read(root.join("manifest.json"))?)
        .context("Invalid backup manifest")?;
    ensure!(manifest.version == 1, "Unsupported backup format");
    ensure!(
        manifest.files.len() <= 1_000_000,
        "Backup manifest is too large"
    );
    let payload = root.join("files");
    reject_link(&payload)?;
    let mut seen = std::collections::BTreeSet::new();
    for file in &manifest.files {
        relative(&file.relative)?;
        let identity = if cfg!(windows) {
            file.relative.to_string_lossy().to_lowercase()
        } else {
            file.relative.to_string_lossy().into_owned()
        };
        ensure!(seen.insert(identity), "Duplicate backup path");
        let source = checked(&payload, &file.relative)?;
        ensure!(source.is_file(), "Backup payload is not a file");
        ensure!(
            digest(&source)? == (file.bytes, file.sha256.clone()),
            "Backup checksum failed for {}",
            file.relative.display()
        );
    }
    Ok((root, manifest))
}
pub fn preview_backup(backup: &Path, current_workspace: &Path) -> Result<BackupPreview> {
    let (backup, manifest) = load(backup)?;
    let current = fs::canonicalize(current_workspace)?;
    let mut missing = 0;
    let mut changed = 0;
    for file in &manifest.files {
        let path = current.join(&file.relative);
        if !path.exists() {
            missing += 1;
        } else {
            let path = checked(&current, &file.relative)?;
            if !path.is_file() || digest(&path)? != (file.bytes, file.sha256.clone()) {
                changed += 1;
            }
        }
    }
    Ok(BackupPreview {
        backup,
        manifest,
        missing,
        changed,
    })
}
pub fn restore_backup(backup: &Path, destination_parent: &Path) -> Result<PathBuf> {
    let (backup, manifest) = load(backup)?;
    reject_link(destination_parent)?;
    let destination = fs::canonicalize(destination_parent)?;
    ensure!(
        destination.is_dir(),
        "Choose an existing destination folder"
    );
    ensure!(
        !destination.starts_with(&backup),
        "Restore outside the backup folder"
    );
    let staging = tempfile::Builder::new()
        .prefix("Nodus-recovered-workspace-")
        .tempdir_in(destination)?;
    for file in &manifest.files {
        let source = checked(&backup.join("files"), &file.relative)?;
        let target = staging.path().join(&file.relative);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        ensure!(
            copy_verified(&source, &target)? == (file.bytes, file.sha256.clone()),
            "Backup changed during restoration"
        );
    }
    Ok(staging.keep())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn backup_and_restore_preserve_notes_attachments_and_existing_workspace() {
        let workspace = tempfile::tempdir().unwrap();
        let external = tempfile::tempdir().unwrap();
        fs::create_dir(workspace.path().join("Attachments")).unwrap();
        fs::create_dir(workspace.path().join(".git")).unwrap();
        fs::write(workspace.path().join("A.md"), "original").unwrap();
        fs::write(workspace.path().join("Attachments/image.bin"), [0, 255, 8]).unwrap();
        fs::write(workspace.path().join(".git/secret"), "excluded").unwrap();
        let backup = create_backup(workspace.path(), external.path()).unwrap();
        fs::write(workspace.path().join("A.md"), "new").unwrap();
        let preview = preview_backup(&backup, workspace.path()).unwrap();
        assert_eq!(preview.manifest.files.len(), 2);
        assert_eq!(preview.changed, 1);
        let restored = restore_backup(&backup, external.path()).unwrap();
        assert_eq!(
            fs::read_to_string(restored.join("A.md")).unwrap(),
            "original"
        );
        assert_eq!(
            fs::read(restored.join("Attachments/image.bin")).unwrap(),
            [0, 255, 8]
        );
        assert_eq!(
            fs::read_to_string(workspace.path().join("A.md")).unwrap(),
            "new"
        );
        assert!(!restored.join(".git").exists());
    }
    #[cfg(unix)]
    #[test]
    fn rejects_linked_files_without_reading_outside_workspace() {
        use std::os::unix::fs::symlink;
        let workspace = tempfile::tempdir().unwrap();
        let external = tempfile::tempdir().unwrap();
        fs::write(external.path().join("Private.md"), "outside").unwrap();
        symlink(
            external.path().join("Private.md"),
            workspace.path().join("Linked.md"),
        )
        .unwrap();
        assert!(create_backup(workspace.path(), external.path()).is_err());
        assert_eq!(
            fs::read_to_string(external.path().join("Private.md")).unwrap(),
            "outside"
        );
    }

    #[test]
    fn corrupt_payload_and_traversal_are_rejected() {
        let workspace = tempfile::tempdir().unwrap();
        let external = tempfile::tempdir().unwrap();
        fs::write(workspace.path().join("A.md"), "saved").unwrap();
        assert!(create_backup(workspace.path(), workspace.path()).is_err());
        let backup = create_backup(workspace.path(), external.path()).unwrap();
        fs::write(backup.join("files/A.md"), "tampered").unwrap();
        assert!(restore_backup(&backup, external.path()).is_err());
        let manifest = BackupManifest {
            version: 1,
            created_at: 0,
            files: vec![BackupFile {
                relative: PathBuf::from("../escape"),
                bytes: 0,
                sha256: String::new(),
            }],
        };
        fs::write(
            backup.join("manifest.json"),
            serde_json::to_vec(&manifest).unwrap(),
        )
        .unwrap();
        assert!(preview_backup(&backup, workspace.path()).is_err());
    }
}
