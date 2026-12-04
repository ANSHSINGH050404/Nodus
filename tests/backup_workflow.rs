use nodus::backup::{create_backup, restore_backup, verify_backup};
use std::fs;

#[test]
fn backup_restores_notes_binary_attachments_and_empty_folders_without_overwriting() {
    let workspace = tempfile::tempdir().unwrap();
    let destination = tempfile::tempdir().unwrap();
    fs::create_dir(workspace.path().join("Empty")).unwrap();
    fs::create_dir(workspace.path().join(".git")).unwrap();
    fs::write(workspace.path().join(".git/config"), "private remote").unwrap();
    fs::write(workspace.path().join("Note.md"), "# Original\n中文\n").unwrap();
    fs::write(workspace.path().join("image.bin"), [0, 255, 128, 9]).unwrap();
    let backup = create_backup(workspace.path(), destination.path()).unwrap();
    assert_eq!(verify_backup(&backup).unwrap().files.len(), 2);
    fs::write(workspace.path().join("Note.md"), "new edits").unwrap();
    let restored = restore_backup(&backup, workspace.path()).unwrap();
    assert_eq!(
        fs::read_to_string(restored.join("Note.md")).unwrap(),
        "# Original\n中文\n"
    );
    assert_eq!(
        fs::read(restored.join("image.bin")).unwrap(),
        [0, 255, 128, 9]
    );
    assert!(restored.join("Empty").is_dir());
    assert!(!restored.join(".git").exists());
    assert_eq!(
        fs::read_to_string(workspace.path().join("Note.md")).unwrap(),
        "new edits"
    );
}

#[test]
fn altered_backup_cannot_restore_or_leave_partial_output() {
    let workspace = tempfile::tempdir().unwrap();
    let destination = tempfile::tempdir().unwrap();
    fs::write(workspace.path().join("Note.md"), "original").unwrap();
    let backup = create_backup(workspace.path(), destination.path()).unwrap();
    fs::write(backup.join("files/Note.md"), "tampered").unwrap();
    assert!(verify_backup(&backup).is_err());
    assert!(restore_backup(&backup, destination.path()).is_err());
    assert_eq!(fs::read_dir(destination.path()).unwrap().count(), 1);
}

#[test]
fn rejects_recursive_destinations_and_traversing_manifests() {
    let workspace = tempfile::tempdir().unwrap();
    let destination = tempfile::tempdir().unwrap();
    assert!(create_backup(workspace.path(), workspace.path()).is_err());
    fs::write(workspace.path().join("Note.md"), "safe").unwrap();
    let backup = create_backup(workspace.path(), destination.path()).unwrap();
    let path = backup.join("manifest.json");
    let mut manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    manifest["files"][0]["path"] = "../outside.md".into();
    fs::write(path, serde_json::to_vec(&manifest).unwrap()).unwrap();
    assert!(restore_backup(&backup, destination.path()).is_err());
    assert!(!destination.path().join("outside.md").exists());
}

#[test]
fn duplicate_paths_and_unsupported_formats_are_rejected() {
    let workspace = tempfile::tempdir().unwrap();
    let destination = tempfile::tempdir().unwrap();
    fs::write(workspace.path().join("Note.md"), "safe").unwrap();
    let backup = create_backup(workspace.path(), destination.path()).unwrap();
    let path = backup.join("manifest.json");
    let mut manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let duplicate = manifest["files"][0].clone();
    manifest["files"].as_array_mut().unwrap().push(duplicate);
    fs::write(&path, serde_json::to_vec(&manifest).unwrap()).unwrap();
    assert!(verify_backup(&backup).is_err());
    manifest["files"].as_array_mut().unwrap().pop();
    manifest["format"] = 999.into();
    fs::write(path, serde_json::to_vec(&manifest).unwrap()).unwrap();
    assert!(verify_backup(&backup).is_err());
}

#[cfg(unix)]
#[test]
fn symlinks_are_rejected_without_copying_external_files() {
    use std::os::unix::fs::symlink;
    let workspace = tempfile::tempdir().unwrap();
    let destination = tempfile::tempdir().unwrap();
    let external = tempfile::tempdir().unwrap();
    fs::write(external.path().join("secret"), "outside").unwrap();
    symlink(external.path(), workspace.path().join("Linked")).unwrap();
    assert!(create_backup(workspace.path(), destination.path()).is_err());
    assert_eq!(fs::read_dir(destination.path()).unwrap().count(), 0);
}
