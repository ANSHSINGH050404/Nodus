use nodus::{NoteBuffer, NoteId, persistence::AppState};

#[test]
fn completing_an_older_save_keeps_newer_edits_dirty() {
    let mut buffer = NoteBuffer::new("base");
    buffer.insert_text(" first");
    let saving_revision = buffer.revision();
    let saved_text = buffer.text().to_owned();
    buffer.insert_text(" newer");
    assert!(!buffer.mark_saved_if_revision(saving_revision));
    assert!(buffer.is_dirty());
    assert_ne!(buffer.text(), saved_text);
    let current = buffer.revision();
    assert!(buffer.mark_saved_if_revision(current));
    assert!(!buffer.is_dirty());
    buffer.undo();
    assert!(buffer.is_dirty());
    assert!(!buffer.mark_saved_if_revision(current));
}

#[test]
fn session_snapshots_and_settings_barrier_share_write_order() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("config/state.json");
    let mut state = AppState::load_from(&path);
    let note = NoteId::parse("A.md").unwrap();
    let mut replies = Vec::new();
    for cursor in 0..100 {
        state
            .session_mut(directory.path())
            .positions
            .entry(note.clone())
            .or_default()
            .cursor = cursor;
        replies.push(state.save_background().unwrap());
    }
    // A different caller holding a clone changes settings and requires durability.
    let mut settings = state.clone();
    settings.graph_sound = true;
    settings.save().unwrap();
    for reply in replies {
        reply.recv_blocking().unwrap().unwrap();
    }
    let loaded = AppState::load_from(&path);
    assert!(loaded.graph_sound);
    assert_eq!(
        loaded.session(directory.path()).unwrap().positions[&note].cursor,
        99
    );
}

#[test]
fn failed_load_protection_survives_background_submission() {
    let directory = tempfile::tempdir().unwrap();
    let blocker = directory.path().join("config");
    nodus::workspace::atomic_write(&blocker, "keep").unwrap();
    let path = blocker.join("state.json");
    let state = AppState::load_from(&path);
    assert!(
        state
            .save_background()
            .unwrap()
            .recv_blocking()
            .unwrap()
            .is_err()
    );
    assert_eq!(std::fs::read_to_string(&blocker).unwrap(), "keep");
    // Failed load protection also survives the asynchronous snapshot.
    assert!(state.save().is_err());
}
