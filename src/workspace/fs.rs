//! Safe filesystem operations for a workspace. Nothing in this module deletes
//! a user file permanently: deletion goes to the operating system's trash.

use anyhow::{Context, Result, bail};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::notes::{NoteId, is_markdown_path, is_safe_file_name, note_file_name};

/// Write a file atomically: a temporary file in the same directory is flushed
/// to disk, then renamed over the destination.
pub fn atomic_write(path: &Path, contents: &str) -> Result<()> {
    persist_note(path, contents, None, || Ok(()))
}

/// Recheck content after staging the write so history capture cannot hide an external edit.
pub fn atomic_write_if_unchanged(path: &Path, contents: &str, expected: [u8; 32]) -> Result<()> {
    persist_note(path, contents, Some(expected), || Ok(()))
}

/// Save a workspace note, rechecking its path before staging and committing.
pub fn write_note_if_unchanged(
    root: &Path,
    note: &NoteId,
    contents: &str,
    expected: [u8; 32],
) -> Result<()> {
    validate_workspace_root(root)?;
    let path = safe_join(root, note.as_path())?;
    persist_note(&path, contents, Some(expected), || {
        validate_workspace_root(root)?;
        safe_join(root, note.as_path()).map(|_| ())
    })
}

/// Workspace::open resolves roots canonically through [`resolve_root`].
/// Recheck their entire ancestry: a regular-looking root can be redirected
/// through a newly replaced parent.
pub(super) fn validate_workspace_root(root: &Path) -> Result<()> {
    for ancestor in root.ancestors().filter(|path| !path.as_os_str().is_empty()) {
        let metadata = fs::symlink_metadata(ancestor).with_context(|| {
            format!(
                "could not inspect workspace ancestor {}",
                ancestor.display()
            )
        })?;
        if is_link(&metadata) {
            bail!("symbolic links are not allowed in workspace root ancestry");
        }
    }
    Ok(())
}

/// Resolve a workspace root to its canonical form. Verbatim Windows prefixes
/// are dropped when the path still works without them, so session keys and
/// displayed paths keep their ordinary form.
pub(super) fn resolve_root(path: &Path) -> Result<PathBuf> {
    let resolved =
        fs::canonicalize(path).with_context(|| format!("could not resolve {}", path.display()))?;
    Ok(strip_verbatim(resolved))
}

#[cfg(windows)]
fn strip_verbatim(resolved: PathBuf) -> PathBuf {
    let Some(text) = resolved.to_str() else {
        return resolved;
    };
    let stripped = if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}").into()
    } else if let Some(rest) = text.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        return resolved;
    };
    // Keep the verbatim form only when the ordinary path cannot be used.
    if stripped.is_dir() {
        stripped
    } else {
        resolved
    }
}

#[cfg(not(windows))]
fn strip_verbatim(resolved: PathBuf) -> PathBuf {
    resolved
}

fn persist_note(
    path: &Path,
    contents: &str,
    expected: Option<[u8; 32]>,
    validate: impl Fn() -> Result<()>,
) -> Result<()> {
    validate()?;
    let parent = path
        .parent()
        .with_context(|| format!("{} has no parent directory", path.display()))?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)
        .with_context(|| format!("could not create a temporary file in {}", parent.display()))?;
    temp.write_all(contents.as_bytes())
        .context("could not write the temporary file")?;
    temp.flush().context("could not flush the temporary file")?;
    temp.as_file()
        .sync_all()
        .context("could not sync the temporary file")?;
    // Staging stays parallel. Keep the final revision check and replacement
    // together for guarded writers in this process, including rename jobs.
    // External editors do not participate in this lock.
    static COMMIT: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _commit = if let Some(expected) = expected {
        let guard = COMMIT
            .lock()
            .map_err(|_| anyhow::anyhow!("note save lock unavailable"))?;
        validate()?;
        let current = read_note(path)?;
        if content_revision(&current) != expected {
            bail!(
                "the note changed on disk before saving; your edits are still open, review the external version before retrying"
            );
        }
        Some(guard)
    } else {
        None
    };
    validate()?;
    temp.persist(path)
        .map_err(|error| error.error)
        .with_context(|| format!("could not replace {}", path.display()))?;
    Ok(())
}

pub fn content_revision(contents: &str) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    Sha256::digest(contents.as_bytes()).into()
}

pub fn read_note(path: &Path) -> Result<String> {
    let bytes = fs::read(path).with_context(|| format!("could not read {}", path.display()))?;
    String::from_utf8(bytes).with_context(|| format!("{} is not valid UTF-8", path.display()))
}

/// Create a new, empty Markdown note, choosing a unique name when one exists.
pub fn create_note(root: &Path, parent: &Path, title: &str) -> Result<NoteId> {
    super::ensure_visible_destination(
        &parent.join(note_file_name(title).context("Enter a valid note title")?),
    )?;
    let parent_abs = safe_join(root, parent)?;
    if !parent_abs.is_dir() {
        bail!("{} is not a folder", parent.display());
    }
    let file_name =
        note_file_name(title).with_context(|| format!("{title:?} is not a valid note title"))?;
    let path = unique_path(&parent_abs, &file_name);
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .with_context(|| format!("could not create {}", path.display()))?;
    NoteId::from_absolute(root, &path).context("created note escaped the workspace")
}

pub fn create_note_with_contents(
    root: &Path,
    parent: &Path,
    title: &str,
    contents: &str,
) -> Result<NoteId> {
    super::ensure_visible_destination(
        &parent.join(note_file_name(title).context("Enter a valid note title")?),
    )?;
    let parent_abs = safe_join(root, parent)?;
    if !parent_abs.is_dir() {
        bail!("{} is not a folder", parent.display());
    }
    let file_name =
        note_file_name(title).with_context(|| format!("{title:?} is not a valid note title"))?;
    let path = unique_path(&parent_abs, &file_name);
    write_new_note(&path, contents)?;
    NoteId::from_absolute(root, &path).context("created note escaped the workspace")
}

pub(super) fn write_new_note(path: &Path, contents: &str) -> Result<()> {
    let parent_abs = path.parent().context("missing note parent")?;
    let mut temp = tempfile::NamedTempFile::new_in(parent_abs).with_context(|| {
        format!(
            "could not create a temporary file in {}",
            parent_abs.display()
        )
    })?;
    temp.write_all(contents.as_bytes())
        .context("could not write the new note")?;
    temp.flush().context("could not flush the new note")?;
    temp.as_file()
        .sync_all()
        .context("could not sync the new note")?;
    temp.persist_noclobber(path)
        .map_err(|error| error.error)
        .with_context(|| format!("could not create {}", path.display()))?;
    Ok(())
}

/// Create a new folder, choosing a unique name when one exists.
pub fn create_folder(root: &Path, parent: &Path, name: &str) -> Result<PathBuf> {
    super::ensure_visible_destination(&parent.join(name.trim()))?;
    let parent_abs = safe_join(root, parent)?;
    if !parent_abs.is_dir() {
        bail!("{} is not a folder", parent.display());
    }
    let name = name.trim();
    if !is_safe_file_name(name) {
        bail!("{name:?} is not a valid folder name");
    }
    let path = unique_path(&parent_abs, name);
    fs::create_dir(&path).with_context(|| format!("could not create {}", path.display()))?;
    path.strip_prefix(root)
        .map(Path::to_path_buf)
        .context("created folder escaped the workspace")
}

/// Rename a note, folder, or attachment. A Markdown note keeps its extension
/// when the new title omits one.
pub fn rename_entry(root: &Path, relative: &Path, new_name: &str) -> Result<PathBuf> {
    let source = safe_join(root, relative)?;
    if !source.exists() {
        bail!("{} does not exist", relative.display());
    }
    if relative.as_os_str().is_empty() {
        bail!("the workspace root cannot be renamed");
    }
    let new_name = new_name.trim();
    if new_name.is_empty() {
        bail!("a name is required");
    }
    let target_name = if source.is_dir() {
        if !is_safe_file_name(new_name) {
            bail!("{new_name:?} is not a valid folder name");
        }
        new_name.to_string()
    } else if is_markdown_path(&source) {
        note_file_name(new_name)
            .with_context(|| format!("{new_name:?} is not a valid note title"))?
    } else if Path::new(new_name).extension().is_some() {
        if !is_safe_file_name(new_name) {
            bail!("{new_name:?} is not a valid file name");
        }
        new_name.to_string()
    } else {
        let extension = source
            .extension()
            .and_then(|extension| extension.to_str())
            .unwrap_or_default();
        let candidate = format!("{new_name}.{extension}");
        if !is_safe_file_name(&candidate) {
            bail!("{new_name:?} is not a valid file name");
        }
        candidate
    };

    let parent = source.parent().context("source has no parent")?;
    super::ensure_visible_destination(
        &relative
            .parent()
            .unwrap_or(Path::new(""))
            .join(&target_name),
    )?;
    let destination = parent.join(&target_name);
    if destination.exists() {
        bail!("{} already exists", target_name);
    }
    fs::rename(&source, &destination)
        .with_context(|| format!("could not rename {} to {}", relative.display(), target_name))?;
    destination
        .strip_prefix(root)
        .map(Path::to_path_buf)
        .context("renamed entry escaped the workspace")
}

/// Move an entry (note, folder, or attachment) to a different parent directory
/// inside the workspace. Returns the new relative path of the moved entry.
pub fn move_entry(root: &Path, relative: &Path, destination_parent: &Path) -> Result<PathBuf> {
    let source = safe_join(root, relative)?;
    if !source.exists() {
        bail!("{} does not exist", relative.display());
    }
    if relative.as_os_str().is_empty() {
        bail!("the workspace root cannot be moved");
    }
    let dest_dir = safe_join(root, destination_parent)?;
    if !dest_dir.is_dir() {
        bail!("{} is not a directory", destination_parent.display());
    }
    // Prevent moving a folder into itself or any of its descendants.
    let canonical_source = fs::canonicalize(&source)
        .with_context(|| format!("could not canonicalize {}", relative.display()))?;
    let canonical_dest = fs::canonicalize(&dest_dir)
        .with_context(|| format!("could not canonicalize {}", destination_parent.display()))?;
    if canonical_source == canonical_dest {
        bail!("cannot move {} into itself", relative.display());
    }
    if canonical_dest.starts_with(&canonical_source) {
        bail!(
            "cannot move {} into its own descendant {}",
            relative.display(),
            destination_parent.display()
        );
    }
    let file_name = source.file_name().context("source has no file name")?;
    super::ensure_visible_destination(&destination_parent.join(file_name))?;
    let destination = dest_dir.join(file_name);
    if destination.exists() {
        bail!(
            "{} already exists in {}",
            file_name.to_string_lossy(),
            destination_parent.display()
        );
    }
    fs::rename(&source, &destination).with_context(|| {
        format!(
            "could not move {} to {}",
            relative.display(),
            destination.display()
        )
    })?;
    destination
        .strip_prefix(root)
        .map(Path::to_path_buf)
        .context("moved entry escaped the workspace")
}

/// Move an entry to the operating system's trash. This function never performs
/// a permanent delete.
pub fn delete_entry(root: &Path, relative: &Path) -> Result<()> {
    if relative.as_os_str().is_empty() {
        bail!("the workspace root cannot be deleted");
    }
    let path = safe_join(root, relative)?;
    if !path.exists() {
        bail!("{} does not exist", relative.display());
    }
    move_to_os_trash(&path).with_context(|| {
        format!(
            "could not move {} to the recycle bin; nothing was deleted",
            relative.display()
        )
    })
}

/// Windows shell trash uses an STA COM apartment. GPUI's executor threads can
/// already be initialized as MTA, and reinitializing one as STA panics inside
/// the trash crate. A fresh thread owns the shell operation and its apartment.
/// Callers still run this blocking operation outside the foreground executor.
pub(crate) fn move_to_os_trash(path: &Path) -> Result<()> {
    #[cfg(windows)]
    {
        let path = path.to_path_buf();
        std::thread::Builder::new()
            .name("nodus-trash".into())
            .spawn(move || trash::delete(path))
            .context("could not start the Windows trash worker")?
            .join()
            .map_err(|_| {
                anyhow::anyhow!("Windows trash worker failed; check the retained recovery copy")
            })??;
    }
    #[cfg(not(windows))]
    trash::delete(path)?;
    Ok(())
}

pub fn open_external(path: &Path) -> Result<()> {
    open::that(path).with_context(|| format!("could not open {}", path.display()))?;
    Ok(())
}

/// Join a workspace-relative path, rejecting traversal and absolute paths.
pub fn safe_join(root: &Path, relative: &Path) -> Result<PathBuf> {
    if fs::symlink_metadata(root).is_ok_and(|metadata| is_link(&metadata)) {
        bail!("symbolic links are not allowed as workspace operation roots");
    }
    if relative.is_absolute() {
        bail!("absolute paths are not allowed");
    }
    let mut result = root.to_path_buf();
    for component in relative.components() {
        match component {
            std::path::Component::Normal(part) => {
                // A component can become a drive prefix when interpreted as a
                // standalone Windows path. Reject it before push replaces root.
                if Path::new(part)
                    .components()
                    .any(|nested| !matches!(nested, std::path::Component::Normal(_)))
                {
                    bail!("drive prefixes are not allowed inside workspace paths");
                }
                result.push(part);
            }
            std::path::Component::CurDir => {}
            _ => bail!("path traversal is not allowed"),
        }
        // Workspace scans intentionally omit symlinks. Apply the same rule to
        // operations built from paths supplied by callers, or a symlinked
        // parent could make a create/read escape the workspace.
        match fs::symlink_metadata(&result) {
            Ok(metadata) if is_link(&metadata) => {
                bail!("symbolic links are not allowed in workspace paths");
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(error)
                    .with_context(|| format!("could not inspect {}", result.display()));
            }
        }
    }
    Ok(result)
}

#[cfg(windows)]
fn is_reparse_point(attributes: u32) -> bool {
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

pub(super) fn is_link(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if is_reparse_point(metadata.file_attributes()) {
            return true;
        }
    }
    metadata.file_type().is_symlink()
}

/// Choose `name`, `name 2`, `name 3`, ... in `directory`.
pub fn unique_path(directory: &Path, name: &str) -> PathBuf {
    let candidate = directory.join(name);
    if !candidate.exists() {
        return candidate;
    }
    let path = Path::new(name);
    let stem = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| name.to_string());
    let extension = path
        .extension()
        .map(|extension| extension.to_string_lossy().into_owned());
    for index in 2..10_000 {
        let candidate_name = match &extension {
            Some(extension) => format!("{stem} {index}.{extension}"),
            None => format!("{stem} {index}"),
        };
        let candidate = directory.join(candidate_name);
        if !candidate.exists() {
            return candidate;
        }
    }
    directory.join(format!("{stem} copy"))
}

/// A file's modified time, if the platform provides one.
pub fn modified_time(path: &Path) -> Option<std::time::SystemTime> {
    fs::metadata(path)
        .and_then(|metadata| metadata.modified())
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(any(unix, windows))]
    #[test]
    fn workspace_save_rejects_a_redirected_parent_without_changing_external_text() {
        let root = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let folder = root.path().join("Folder");
        fs::create_dir(&folder).unwrap();
        atomic_write(&folder.join("A.md"), "saved").unwrap();
        atomic_write(&outside.path().join("A.md"), "saved").unwrap();
        fs::rename(&folder, root.path().join("Moved")).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(outside.path(), &folder).unwrap();
        #[cfg(windows)]
        assert!(std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", "New-Item -ItemType Junction -Path $env:NODUS_TEST_LINK -Target $env:NODUS_TEST_TARGET -ErrorAction Stop | Out-Null"])
            .env("NODUS_TEST_LINK", &folder)
            .env("NODUS_TEST_TARGET", outside.path())
            .status().unwrap().success());
        let note = NoteId::parse("Folder/A.md").unwrap();
        assert!(
            write_note_if_unchanged(
                &fs::canonicalize(root.path()).unwrap(),
                &note,
                "local edits",
                content_revision("saved")
            )
            .is_err()
        );
        assert_eq!(read_note(&outside.path().join("A.md")).unwrap(), "saved");
    }

    #[cfg(any(unix, windows))]
    #[test]
    fn workspace_read_and_save_reject_a_redirected_ancestor_of_the_root() {
        let base = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let parent = base.path().join("Parent");
        let root = parent.join("Workspace");
        fs::create_dir_all(&root).unwrap();
        fs::create_dir(outside.path().join("Workspace")).unwrap();
        atomic_write(&root.join("A.md"), "saved").unwrap();
        let external_note = outside.path().join("Workspace/A.md");
        atomic_write(&external_note, "saved").unwrap();
        let workspace = super::super::Workspace::open(&root).unwrap();
        fs::rename(&parent, base.path().join("Moved")).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(outside.path(), &parent).unwrap();
        #[cfg(windows)]
        assert!(std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", "New-Item -ItemType Junction -Path $env:NODUS_TEST_LINK -Target $env:NODUS_TEST_TARGET -ErrorAction Stop | Out-Null"])
            .env("NODUS_TEST_LINK", &parent)
            .env("NODUS_TEST_TARGET", outside.path())
            .status().unwrap().success());
        let note = NoteId::parse("A.md").unwrap();
        assert!(workspace.read_note(&note).is_err());
        assert!(
            write_note_if_unchanged(
                workspace.root(),
                &note,
                "local edits",
                content_revision("saved")
            )
            .is_err()
        );
        assert_eq!(read_note(&external_note).unwrap(), "saved");
    }

    #[cfg(any(unix, windows))]
    #[test]
    fn opening_through_a_linked_parent_reads_and_saves_notes() {
        let base = tempfile::tempdir().unwrap();
        let real = base.path().join("Real");
        fs::create_dir(&real).unwrap();
        atomic_write(&real.join("A.md"), "saved").unwrap();
        #[cfg(unix)]
        let linked = {
            let link = base.path().join("Link");
            std::os::unix::fs::symlink(&real, &link).unwrap();
            link
        };
        #[cfg(windows)]
        let linked = {
            let link = base.path().join("Link");
            assert!(std::process::Command::new("powershell.exe")
                .args(["-NoProfile", "-NonInteractive", "-Command", "New-Item -ItemType Junction -Path $env:NODUS_TEST_LINK -Target $env:NODUS_TEST_TARGET -ErrorAction Stop | Out-Null"])
                .env("NODUS_TEST_LINK", &link)
                .env("NODUS_TEST_TARGET", &real)
                .status().unwrap().success());
            link
        };
        let workspace = super::super::Workspace::open(&linked).unwrap();
        assert_eq!(workspace.name(), "Link");
        let note = NoteId::parse("A.md").unwrap();
        assert_eq!(workspace.read_note(&note).unwrap(), "saved");
        assert!(
            write_note_if_unchanged(
                workspace.root(),
                &note,
                "local edits",
                content_revision("saved")
            )
            .is_ok()
        );
        assert_eq!(read_note(&real.join("A.md")).unwrap(), "local edits");
    }

    #[test]
    fn concurrent_guarded_saves_only_accept_one_writer_per_revision() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("Note.md");
        let text = "original".repeat(128 * 1024);
        atomic_write(&path, &text).unwrap();
        let expected = content_revision(&text);
        let start = std::sync::Barrier::new(8);
        let winners = std::thread::scope(|scope| {
            let writes = (0..8)
                .map(|index| {
                    let start = &start;
                    let path = &path;
                    scope.spawn(move || {
                        let replacement = format!("revision {index}");
                        start.wait();
                        atomic_write_if_unchanged(path, &replacement, expected)
                            .ok()
                            .map(|_| replacement)
                    })
                })
                .collect::<Vec<_>>();
            writes
                .into_iter()
                .filter_map(|write| write.join().unwrap())
                .collect::<Vec<_>>()
        });
        assert_eq!(winners, [read_note(&path).unwrap()]);
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
    }

    #[test]
    fn guarded_save_preserves_external_edits_even_with_the_original_timestamp() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("A.md");
        fs::write(&path, "original").unwrap();
        let time = fs::metadata(&path).unwrap().modified().unwrap();
        let expected = content_revision("original");
        fs::write(&path, "external").unwrap();
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_times(fs::FileTimes::new().set_modified(time))
            .unwrap();
        assert!(atomic_write_if_unchanged(&path, "local edit", expected).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "external");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn guarded_save_replaces_unchanged_content_and_rejects_deleted_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("A.md");
        fs::write(&path, "original").unwrap();
        atomic_write_if_unchanged(&path, "edited", content_revision("original")).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "edited");
        fs::remove_file(&path).unwrap();
        assert!(atomic_write_if_unchanged(&path, "edited", content_revision("edited")).is_err());
        assert!(!path.exists());
    }

    #[test]
    fn moving_a_folder_to_an_ancestor_succeeds_and_a_descendant_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("Parent/Notes/Child")).unwrap();
        fs::write(dir.path().join("Parent/Notes/A.md"), "keep").unwrap();
        assert!(
            move_entry(
                dir.path(),
                Path::new("Parent/Notes"),
                Path::new("Parent/Notes/Child")
            )
            .is_err()
        );
        assert_eq!(
            fs::read_to_string(dir.path().join("Parent/Notes/A.md")).unwrap(),
            "keep"
        );
        let moved = move_entry(dir.path(), Path::new("Parent/Notes"), Path::new("")).unwrap();
        assert_eq!(moved, PathBuf::from("Notes"));
        assert_eq!(
            fs::read_to_string(dir.path().join("Notes/A.md")).unwrap(),
            "keep"
        );
    }

    #[test]
    fn atomic_write_replaces_content() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("note.md");
        atomic_write(&path, "one").unwrap();
        atomic_write(&path, "two").unwrap();
        assert_eq!(fs::read_to_string(path).unwrap(), "two");
    }

    #[test]
    fn create_note_avoids_collisions() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let first = create_note(root, Path::new(""), "Idea").unwrap();
        let second = create_note(root, Path::new(""), "Idea").unwrap();
        assert_eq!(first.to_string(), "Idea.md");
        assert_eq!(second.to_string(), "Idea 2.md");
        assert!(root.join("Idea.md").exists());
        assert!(root.join("Idea 2.md").exists());
    }

    #[test]
    fn create_folder_is_relative() {
        let dir = tempfile::tempdir().unwrap();
        let created = create_folder(dir.path(), Path::new(""), "Notes").unwrap();
        assert_eq!(created, Path::new("Notes"));
        assert!(dir.path().join("Notes").is_dir());
    }

    #[test]
    fn rename_preserves_markdown_extension() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        create_note(root, Path::new(""), "Old").unwrap();
        let renamed = rename_entry(root, Path::new("Old.md"), "New").unwrap();
        assert_eq!(renamed, Path::new("New.md"));
        assert!(root.join("New.md").exists());
    }

    #[cfg(windows)]
    #[test]
    fn review_reparse_filter_covers_files_and_directories() {
        const ARCHIVE: u32 = 0x20;
        const DIRECTORY: u32 = 0x10;
        const REPARSE_POINT: u32 = 0x400;
        for kind in [ARCHIVE, DIRECTORY] {
            assert!(is_reparse_point(kind | REPARSE_POINT));
            assert!(!is_reparse_point(kind));
        }
    }

    #[test]
    #[cfg(windows)] // asserts rejection of Windows-absolute `C:/...` escapes; `C:` isn't absolute on Linux
    fn safe_join_rejects_escape() {
        let root = Path::new("C:/vault");
        assert!(safe_join(root, Path::new("../secret")).is_err());
        assert!(safe_join(root, Path::new("C:/secret")).is_err());
        assert_eq!(
            safe_join(root, Path::new("notes/a.md")).unwrap(),
            Path::new("C:/vault/notes/a.md")
        );
    }

    #[cfg(unix)]
    #[test]
    fn safe_join_rejects_symlinked_workspace_components() {
        use std::os::unix::fs::symlink;

        let workspace = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        symlink(outside.path(), workspace.path().join("outside")).unwrap();

        assert!(safe_join(workspace.path(), Path::new("outside/note.md")).is_err());
    }

    #[test]
    fn unique_path_inserts_suffix_before_extension() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a.md"), "").unwrap();
        assert_eq!(unique_path(dir.path(), "a.md"), dir.path().join("a 2.md"));
    }
}
