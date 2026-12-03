use nodus::{
    backlinks::{LinkIndex, link_mention},
    daily_notes::{DailyPreferences, complete_task_edit, unfinished_tasks},
    notes::NoteId,
    recovery::RecoveryStore,
    search::SearchIndex,
};

#[test]
fn recovered_daily_note_can_be_linked_searched_and_completed_without_losing_original() {
    let workspace = tempfile::tempdir().unwrap();
    let storage = tempfile::tempdir().unwrap();
    let store = RecoveryStore::at(workspace.path(), storage.path()).unwrap();
    std::fs::create_dir(workspace.path().join("Daily")).unwrap();
    let note = NoteId::parse("Daily/2026-12-03.md").unwrap();
    let path = note.to_absolute(workspace.path());
    let original = "# Daily\nExternal edit\n";
    std::fs::write(&path, original).unwrap();
    let draft = store
        .capture_draft(&note, "#work\n- [ ] Review Plan\n", "# Daily\n")
        .unwrap();
    let recovered = store.recover_draft(&draft.id).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
    let source = std::fs::read_to_string(recovered.to_absolute(workspace.path())).unwrap();
    let plan = NoteId::parse("Plan.md").unwrap();
    let index = LinkIndex::build([
        (plan.clone(), "Plan details".into()),
        (recovered.clone(), source.clone()),
    ]);
    let mentions = index.unlinked_mentions(&plan);
    assert_eq!(mentions.len(), 1);
    let linked = link_mention(&source, &mentions[0], &plan).unwrap();
    assert!(linked.contains("[[Plan|Plan]]"));
    let mut search = SearchIndex::new();
    search.insert(recovered.clone(), &recovered.title(), &linked);
    assert_eq!(search.search("tag:work Review", 10).len(), 1);
    let prefs = DailyPreferences::default();
    let tasks = unfinished_tasks(&note, &linked, &prefs);
    assert_eq!(tasks.len(), 1);
    let (range, replacement) = complete_task_edit(&linked, &tasks[0]).unwrap();
    let mut completed = linked.clone();
    completed.replace_range(range, replacement);
    assert!(completed.contains("- [x] Review"));
    assert!(complete_task_edit(&completed, &tasks[0]).is_err());
}

#[test]
fn deleting_fixture_and_restoring_preserves_a_new_note_at_original_path() {
    let workspace = tempfile::tempdir().unwrap();
    let storage = tempfile::tempdir().unwrap();
    let store = RecoveryStore::at(workspace.path(), storage.path()).unwrap();
    let path = workspace.path().join("Deleted.md");
    std::fs::write(&path, "recover this fixture").unwrap();
    let entry = store
        .trash_entry(std::path::Path::new("Deleted.md"))
        .unwrap();
    assert!(!path.exists());
    std::fs::write(&path, "new note").unwrap();
    let restored = store.restore_trash(&entry.id).unwrap();
    assert_ne!(restored, std::path::Path::new("Deleted.md"));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "new note");
    assert_eq!(
        std::fs::read_to_string(workspace.path().join(restored)).unwrap(),
        "recover this fixture"
    );
    assert!(store.list_trash().unwrap().is_empty());
}
