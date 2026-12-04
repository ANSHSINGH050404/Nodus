//! Portable, checksum-verified workspace snapshots. Restores never overwrite a vault.

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};

const MAX_FILES: usize = 100_000;
const MAX_MANIFEST: u64 = 32 * 1024 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BackupFile {
    #[serde(rename = "relative", alias = "path")]
    pub path: String,
    pub bytes: u64,
    pub sha256: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BackupManifest {
    #[serde(rename = "version", alias = "format")]
    pub format: u32,
    #[serde(default)]
    pub created_at: u64,
    #[serde(default = "default_workspace_name")]
    pub workspace_name: String,
    pub files: Vec<BackupFile>,
    #[serde(default)]
    pub directories: Vec<String>,
}

fn default_workspace_name() -> String {
    "Recovered workspace".into()
}

#[derive(Clone, Debug)]
pub struct BackupPreview {
    pub backup: PathBuf,
    pub manifest: BackupManifest,
    pub missing: usize,
    pub changed: usize,
}

pub fn create_backup(workspace: &Path, destination_parent: &Path) -> Result<PathBuf> {
    reject_link(workspace)?;
    reject_link(destination_parent)?;
    let workspace = fs::canonicalize(workspace).context("could not resolve workspace")?;
    let destination =
        fs::canonicalize(destination_parent).context("could not resolve backup destination")?;
    if !workspace.is_dir() || !destination.is_dir() || destination.starts_with(&workspace) {
        bail!("choose a backup destination outside the workspace");
    }
    let staging = tempfile::Builder::new()
        .prefix("Nodus-backup-")
        .tempdir_in(destination)?;
    let payload = staging.path().join("files");
    fs::create_dir(&payload)?;
    let mut manifest = BackupManifest {
        format: 1,
        created_at: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_secs(),
        workspace_name: workspace
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        files: Vec::new(),
        directories: Vec::new(),
    };
    snapshot_tree(&workspace, Path::new(""), &payload, &mut manifest, 0)?;
    let bytes = serde_json::to_vec_pretty(&manifest)?;
    if bytes.len() as u64 > MAX_MANIFEST {
        bail!("backup manifest is too large");
    }
    let mut output = fs::File::create(staging.path().join("manifest.json"))?;
    output.write_all(&bytes)?;
    output.sync_all()?;
    verify_backup(staging.path())?;
    Ok(staging.keep())
}

fn snapshot_tree(
    root: &Path,
    relative: &Path,
    payload: &Path,
    manifest: &mut BackupManifest,
    depth: usize,
) -> Result<()> {
    if depth > 64 {
        bail!("workspace nesting exceeds backup safety limit");
    }
    let mut entries = fs::read_dir(root.join(relative))?.collect::<std::io::Result<Vec<_>>>()?;
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        if entry
            .file_name()
            .to_str()
            .is_some_and(|name| name.starts_with('.') || matches!(name, "node_modules" | "target"))
        {
            continue;
        }
        if manifest.files.len() + manifest.directories.len() >= MAX_FILES {
            bail!("workspace exceeds backup entry limit");
        }
        let path = relative.join(entry.file_name());
        let portable = path
            .to_str()
            .context("backup requires UTF-8 filenames")?
            .replace('\\', "/");
        validate_relative(&portable)?;
        let metadata = fs::symlink_metadata(entry.path())?;
        reject_link(&entry.path())?;
        if metadata.is_dir() {
            fs::create_dir(payload.join(&path))?;
            manifest.directories.push(portable);
            snapshot_tree(root, &path, payload, manifest, depth + 1)?;
        } else if metadata.is_file() {
            let (bytes, sha256) = copy_and_hash(&entry.path(), &payload.join(&path))?;
            let after = fs::symlink_metadata(entry.path())?;
            if bytes != metadata.len()
                || after.len() != metadata.len()
                || after.modified()? != metadata.modified()?
                || hash_reader(fs::File::open(entry.path())?, std::io::sink())?
                    != (bytes, sha256.clone())
            {
                bail!("workspace changed during backup; retry after saving: {portable}");
            }
            manifest.files.push(BackupFile {
                path: portable,
                bytes,
                sha256,
            });
        } else {
            bail!("unsupported workspace entry: {portable}");
        }
    }
    Ok(())
}

pub fn verify_backup(backup: &Path) -> Result<BackupManifest> {
    let manifest_path = checked_path(backup, "manifest.json")?;
    if fs::metadata(&manifest_path)?.len() > MAX_MANIFEST {
        bail!("backup manifest is too large");
    }
    let manifest: BackupManifest =
        serde_json::from_reader(fs::File::open(manifest_path)?.take(MAX_MANIFEST + 1))
            .context("invalid backup manifest")?;
    if manifest.format != 1 || manifest.files.len() + manifest.directories.len() > MAX_FILES {
        bail!("unsupported backup format or too many entries");
    }
    let payload = checked_path(backup, "files")?;
    if !payload.is_dir() {
        bail!("backup payload is not a directory");
    }
    let mut paths = HashSet::new();
    for directory in &manifest.directories {
        validate_relative(directory)?;
        if !paths.insert(directory.to_lowercase()) || !checked_path(&payload, directory)?.is_dir() {
            bail!("invalid or duplicate backup directory: {directory}");
        }
    }
    for file in &manifest.files {
        validate_relative(&file.path)?;
        if !paths.insert(file.path.to_lowercase())
            || file.sha256.len() != 64
            || !file.sha256.bytes().all(|byte| byte.is_ascii_hexdigit())
        {
            bail!("invalid or duplicate backup file: {}", file.path);
        }
        let path = checked_path(&payload, &file.path)?;
        let metadata = fs::metadata(&path)?;
        if !metadata.is_file() || metadata.len() != file.bytes {
            bail!("backup file size mismatch: {}", file.path);
        }
        let (bytes, checksum) = hash_reader(fs::File::open(path)?, std::io::sink())?;
        if bytes != file.bytes || checksum != file.sha256 {
            bail!("backup checksum mismatch: {}", file.path);
        }
    }
    Ok(manifest)
}

pub fn restore_backup(backup: &Path, destination_parent: &Path) -> Result<PathBuf> {
    let manifest = verify_backup(backup)?;
    reject_link(destination_parent)?;
    let destination =
        fs::canonicalize(destination_parent).context("could not resolve restore destination")?;
    let backup_root = fs::canonicalize(backup)?;
    if !destination.is_dir() || destination.starts_with(&backup_root) {
        bail!("choose a restore destination outside the backup");
    }
    let staging = tempfile::Builder::new()
        .prefix("Nodus-Recovered-")
        .tempdir_in(destination)?;
    for directory in &manifest.directories {
        fs::create_dir_all(staging.path().join(directory))?;
    }
    let payload = backup.join("files");
    for file in &manifest.files {
        let target = staging.path().join(&file.path);
        fs::create_dir_all(target.parent().context("backup file has no parent")?)?;
        let (bytes, checksum) = copy_and_hash(&checked_path(&payload, &file.path)?, &target)?;
        if bytes != file.bytes || checksum != file.sha256 {
            bail!("backup changed while restoring: {}", file.path);
        }
    }
    Ok(staging.keep())
}

fn validate_relative(path: &str) -> Result<()> {
    if path.is_empty()
        || path.chars().any(|ch| {
            ch.is_control() || matches!(ch, '\\' | ':' | '<' | '>' | '"' | '|' | '?' | '*')
        })
        || path.split('/').any(|part| {
            part.is_empty() || part == "." || part == ".." || part.ends_with(['.', ' ']) || {
                let stem = part
                    .split('.')
                    .next()
                    .unwrap_or_default()
                    .to_ascii_uppercase();
                matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
                    || (stem.len() == 4
                        && (stem.starts_with("COM") || stem.starts_with("LPT"))
                        && matches!(stem.as_bytes()[3], b'1'..=b'9'))
            }
        })
    {
        bail!("unsafe or non-portable backup path: {path}");
    }
    if path.split('/').count() > 65 {
        bail!("backup path is too deeply nested");
    }
    Ok(())
}

fn checked_path(root: &Path, relative: &str) -> Result<PathBuf> {
    validate_relative(relative)?;
    let mut path = root.to_path_buf();
    reject_link(&path)?;
    for part in relative.split('/') {
        path.push(part);
        reject_link(&path)?;
    }
    Ok(path)
}

fn reject_link(path: &Path) -> Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    if metadata.file_type().is_symlink() {
        bail!("symbolic links are not allowed in backups");
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & 0x400 != 0 {
            bail!("linked folders are not allowed in backups");
        }
    }
    Ok(())
}

pub fn preview_backup(backup: &Path, current_workspace: &Path) -> Result<BackupPreview> {
    let manifest = verify_backup(backup)?;
    let current = fs::canonicalize(current_workspace)?;
    let mut missing = 0;
    let mut changed = 0;
    for file in &manifest.files {
        let path = current.join(&file.path);
        match fs::symlink_metadata(&path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => missing += 1,
            Err(error) => return Err(error.into()),
            Ok(_) => {
                let path = checked_path(&current, &file.path)?;
                if !path.is_file()
                    || hash_reader(fs::File::open(path)?, std::io::sink())?
                        != (file.bytes, file.sha256.clone())
                {
                    changed += 1;
                }
            }
        }
    }
    Ok(BackupPreview {
        backup: backup.to_path_buf(),
        manifest,
        missing,
        changed,
    })
}

fn copy_and_hash(source: &Path, destination: &Path) -> Result<(u64, String)> {
    let mut output = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(destination)?;
    let result = hash_reader(fs::File::open(source)?, &mut output)?;
    output.sync_all()?;
    Ok(result)
}

fn hash_reader(mut input: impl Read, mut output: impl Write) -> Result<(u64, String)> {
    let mut digest = Sha256::new();
    let mut bytes = 0;
    let mut buffer = [0; 64 * 1024];
    loop {
        let read = input.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        output.write_all(&buffer[..read])?;
        digest.update(&buffer[..read]);
        bytes += read as u64;
    }
    Ok((bytes, format!("{:x}", digest.finalize())))
}
