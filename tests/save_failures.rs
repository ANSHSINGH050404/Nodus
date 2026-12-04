use nodus::workspace::{atomic_write, atomic_write_if_unchanged, content_revision};
use std::fs;

#[test]
fn stale_content_is_preserved_even_when_timestamp_is_unchanged() {
    let workspace = tempfile::tempdir().unwrap();
    let path = workspace.path().join("Note.md");
    fs::write(&path, "base text").unwrap();
    let timestamp = fs::metadata(&path).unwrap().modified().unwrap();
    fs::write(&path, "external edit").unwrap();
    fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(timestamp)
        .unwrap();
    assert!(
        atomic_write_if_unchanged(&path, "my unsaved edit", content_revision("base text")).is_err()
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), "external edit");
    assert_eq!(fs::read_dir(workspace.path()).unwrap().count(), 1);
}

#[test]
fn failed_replacement_preserves_existing_directory_and_cleans_staging_file() {
    let workspace = tempfile::tempdir().unwrap();
    let destination = workspace.path().join("Note.md");
    fs::create_dir(&destination).unwrap();
    fs::write(destination.join("keep.bin"), [0, 255, 9]).unwrap();
    assert!(atomic_write(&destination, "new text").is_err());
    assert_eq!(fs::read(destination.join("keep.bin")).unwrap(), [0, 255, 9]);
    assert_eq!(fs::read_dir(workspace.path()).unwrap().count(), 1);
}

#[cfg(windows)]
#[test]
fn locked_file_save_failure_preserves_original_and_cleans_temporary_file() {
    use std::os::windows::fs::OpenOptionsExt;
    let workspace = tempfile::tempdir().unwrap();
    let path = workspace.path().join("Note.md");
    fs::write(&path, "original saved text").unwrap();
    let lock = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&path)
        .unwrap();
    assert!(atomic_write(&path, "new text").is_err());
    drop(lock);
    assert_eq!(fs::read_to_string(path).unwrap(), "original saved text");
    assert_eq!(fs::read_dir(workspace.path()).unwrap().count(), 1);
}
