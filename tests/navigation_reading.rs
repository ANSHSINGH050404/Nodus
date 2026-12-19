use nodus::{
    NoteId,
    persistence::{AppState, NotePosition, ReadingAnchor, SessionState, reconcile_session},
};
fn note(value: &str) -> NoteId {
    NoteId::parse(value).unwrap()
}

#[test]
fn new_sessions_are_quiet_and_explicit_backlink_preferences_survive() {
    assert!(!SessionState::default().backlinks_open);
    let saved: SessionState = serde_json::from_str(r#"{"backlinks_open":true}"#).unwrap();
    assert!(saved.backlinks_open);
    let legacy: NotePosition = serde_json::from_str(r#"{"reading_scroll_y":640}"#).unwrap();
    assert_eq!(legacy.reading_anchor, None);
    assert_eq!(legacy.reading_scroll_y, 640.0);
}

#[test]
fn reading_anchors_and_recent_closed_notes_survive_session_round_trip() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("state.json");
    let mut state = AppState::load_from(&path);
    let session = state.session_mut(temp.path());
    session.tabs = vec![note("A.md")];
    session.recent_notes = vec![note("B.md"), note("A.md"), note("B.md"), note("gone.md")];
    session.positions.insert(
        note("A.md"),
        NotePosition {
            reading_anchor: Some(ReadingAnchor {
                block: 420,
                offset: 12.0,
            }),
            reading_scroll_y: 16_800.0,
            ..Default::default()
        },
    );
    reconcile_session(session, &[note("A.md"), note("B.md")]);
    assert_eq!(session.recent_notes, [note("B.md"), note("A.md")]);
    state.save().unwrap();
    let loaded = AppState::load_from(&path);
    let session = loaded.session(temp.path()).unwrap();
    assert_eq!(session.recent_notes, [note("B.md"), note("A.md")]);
    assert_eq!(
        session.positions[&note("A.md")].reading_anchor,
        Some(ReadingAnchor {
            block: 420,
            offset: 12.0
        })
    );
}
