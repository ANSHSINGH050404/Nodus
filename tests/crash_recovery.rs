use nodus::{notes::NoteId, recovery::RecoveryStore, workspace::WorkspaceLease};
use std::{
    fs,
    process::Command,
    thread,
    time::{Duration, Instant},
};

#[test]
fn journal_survives_a_killed_process_and_restores_without_overwriting() {
    const CHILD: &str = "NODUS_RECOVERY_CRASH_FIXTURE";
    if let Some(root) = std::env::var_os(CHILD) {
        let root = std::path::PathBuf::from(root);
        let _lease = WorkspaceLease::at(&root.join("workspace"), &root.join("locks")).unwrap();
        let store = RecoveryStore::at(&root.join("workspace"), &root.join("recovery")).unwrap();
        store
            .capture_draft(
                &NoteId::parse("Note.md").unwrap(),
                "unsaved draft 中文",
                "saved original",
            )
            .unwrap();
        fs::write(root.join("ready"), "journal synced").unwrap();
        loop {
            thread::park();
        }
    }
    let fixture = tempfile::tempdir().unwrap();
    let workspace = fixture.path().join("workspace");
    let recovery = fixture.path().join("recovery");
    fs::create_dir(&workspace).unwrap();
    fs::write(workspace.join("Note.md"), "saved original").unwrap();
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "journal_survives_a_killed_process_and_restores_without_overwriting",
            "--nocapture",
        ])
        .env(CHILD, fixture.path())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(15);
    while !fixture.path().join("ready").exists() {
        if Instant::now() >= deadline || child.try_wait().unwrap().is_some() {
            let _ = child.kill();
            let _ = child.wait();
            panic!("child did not persist a draft before the deadline");
        }
        thread::sleep(Duration::from_millis(10));
    }
    assert!(WorkspaceLease::at(&workspace, &fixture.path().join("locks")).is_err());
    child.kill().unwrap();
    child.wait().unwrap();
    let _reopened_lease = WorkspaceLease::at(&workspace, &fixture.path().join("locks")).unwrap();
    fs::write(workspace.join("Note.md"), "new external edits").unwrap();
    let reopened = RecoveryStore::at(&workspace, &recovery).unwrap();
    let drafts = reopened.list_drafts().unwrap();
    assert_eq!(drafts.len(), 1);
    let restored = reopened.recover_draft(&drafts[0].id).unwrap();
    assert_eq!(
        fs::read_to_string(restored.to_absolute(&workspace)).unwrap(),
        "unsaved draft 中文"
    );
    assert_eq!(
        fs::read_to_string(workspace.join("Note.md")).unwrap(),
        "new external edits"
    );
    assert!(reopened.list_drafts().unwrap().is_empty());
}
