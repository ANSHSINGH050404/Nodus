use nodus::backup::{create_backup, preview_backup, restore_backup, verify_backup};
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
    manifest["files"][0]["relative"] = "../outside.md".into();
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
    manifest["version"] = 999.into();
    fs::write(path, serde_json::to_vec(&manifest).unwrap()).unwrap();
    assert!(verify_backup(&backup).is_err());
}

#[test]
fn shipped_v1_backups_restore_and_new_snapshots_keep_the_legacy_fields() {
    let workspace = tempfile::tempdir().unwrap();
    let destination = tempfile::tempdir().unwrap();
    let legacy = destination.path().join("old-backup");
    fs::create_dir_all(legacy.join("files")).unwrap();
    fs::write(legacy.join("files/Old.md"), b"abc").unwrap();
    fs::write(legacy.join("manifest.json"), r#"{"version":1,"created_at":42,"files":[{"relative":"Old.md","bytes":3,"sha256":"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"}]}"#).unwrap();
    let preview = preview_backup(&legacy, workspace.path()).unwrap();
    assert_eq!(preview.missing, 1);
    assert_eq!(preview.changed, 0);
    let restored = restore_backup(&legacy, destination.path()).unwrap();
    assert_eq!(fs::read(restored.join("Old.md")).unwrap(), b"abc");
    fs::write(workspace.path().join("Old.md"), "new edits").unwrap();
    assert_eq!(
        preview_backup(&legacy, workspace.path()).unwrap().changed,
        1
    );
    let new_backup = create_backup(workspace.path(), destination.path()).unwrap();
    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(new_backup.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest["version"], 1);
    assert!(manifest["created_at"].as_u64().unwrap() > 0);
    assert_eq!(manifest["files"][0]["relative"], "Old.md");
    assert!(manifest.get("format").is_none());
}

#[test]
fn hidden_application_data_and_dependency_folders_stay_out_of_snapshots() {
    let workspace = tempfile::tempdir().unwrap();
    let destination = tempfile::tempdir().unwrap();
    fs::write(workspace.path().join("Note.md"), "visible").unwrap();
    fs::write(workspace.path().join(".env"), "private configuration").unwrap();
    for folder in ["node_modules", "target"] {
        fs::create_dir(workspace.path().join(folder)).unwrap();
        fs::write(
            workspace.path().join(folder).join("hidden.md"),
            "dependency",
        )
        .unwrap();
    }
    let backup = create_backup(workspace.path(), destination.path()).unwrap();
    let manifest = verify_backup(&backup).unwrap();
    assert_eq!(manifest.files.len(), 1);
    assert_eq!(manifest.files[0].path, "Note.md");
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
