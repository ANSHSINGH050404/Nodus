use nodus::{
    NoteId,
    persistence::{
        AppState, PaneLayout, PaneTabs, SessionState, SplitPane, TabKey, reconcile_session,
    },
};
use std::path::PathBuf;

fn note(path: &str) -> NoteId {
    NoteId::parse(path).unwrap()
}
fn key(path: &str) -> TabKey {
    TabKey::Note(note(path))
}

#[cfg(windows)]
#[test]
fn workspace_rejects_embedded_drive_prefixes_in_restored_paths() {
    let dir = tempfile::tempdir().unwrap();
    for path in [
        "Folder/C:/outside.png",
        "Folder/C:outside.png",
        "Folder/D:/outside.png",
    ] {
        assert!(
            nodus::workspace::safe_join(dir.path(), std::path::Path::new(path)).is_err(),
            "{path}"
        );
    }
}

fn layout() -> PaneLayout {
    let mut tabs = PaneTabs::new();
    for name in ["A.md", "B.md", "C.md"] {
        tabs.open(key(name));
    }
    assert!(tabs.begin_split(key("A.md"), key("B.md")));
    tabs.focus_pane(SplitPane::Secondary);
    tabs.open(TabKey::Image(PathBuf::from("Images/picture.svg")));
    PaneLayout {
        tabs,
        vertical: false,
        ratio: 0.37,
    }
}

#[test]
fn panes_round_trip_membership_order_actives_focus_orientation_and_ratio() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("state.json");
    let mut state = AppState::load_from(&config);
    let session = state.session_mut(dir.path());
    session.tabs = vec![note("A.md"), note("B.md"), note("C.md")];
    session.pane_layout = Some(layout());
    state.save().unwrap();
    let loaded = AppState::load_from(&config);
    let saved = loaded
        .session(dir.path())
        .unwrap()
        .pane_layout
        .as_ref()
        .unwrap();
    assert_eq!(saved.tabs, layout().tabs);
    assert!(!saved.vertical);
    assert!((saved.ratio - 0.37).abs() < f32::EPSILON);
    assert_eq!(saved.tabs.focused(), SplitPane::Secondary);
    assert_eq!(saved.tabs.primary, vec![key("A.md"), key("C.md")]);
    assert_eq!(
        saved.tabs.secondary,
        vec![
            key("B.md"),
            TabKey::Image(PathBuf::from("Images/picture.svg"))
        ]
    );
}

#[test]
fn restore_filters_missing_entries_and_preserves_unlisted_open_buffers() {
    let mut layout = layout();
    layout
        .tabs
        .primary
        .extend([key("A.md"), key("C.md"), key("A.md")]);
    layout.tabs.primary_active = Some(key("Gone.md"));
    let loaded = [key("A.md"), key("C.md"), key("Recovered.md")];
    layout.tabs.restore_loaded(&loaded);
    assert!(!layout.tabs.is_split());
    assert_eq!(layout.tabs.primary, loaded);
    assert_eq!(layout.tabs.focused(), SplitPane::Primary);
    assert_eq!(layout.tabs.active_tab(), Some(&key("A.md")));
}

#[test]
fn a_shared_note_can_remain_in_both_panes() {
    let mut layout = layout();
    layout.tabs.open(key("A.md"));
    layout
        .tabs
        .restore_loaded(&[key("A.md"), key("B.md"), key("C.md")]);
    assert!(layout.tabs.primary.contains(&key("A.md")));
    assert!(layout.tabs.secondary.contains(&key("A.md")));
    assert_eq!(layout.tabs.active_tab(), Some(&key("A.md")));
}

#[test]
fn legacy_sessions_keep_the_single_pane_default_and_invalid_paths_are_rejected() {
    let legacy: SessionState =
        serde_json::from_str(r#"{"tabs":["A.md"],"active":"A.md"}"#).unwrap();
    assert!(legacy.pane_layout.is_none());
    for input in [
        r#"{"image":"../outside.png"}"#,
        r#"{"image":"C:/outside.png"}"#,
        r#"{"note":"text.txt"}"#,
        r#"{"image":"run.exe"}"#,
    ] {
        assert!(serde_json::from_str::<TabKey>(input).is_err(), "{input}");
    }
}

#[test]
fn reconciliation_recovers_layout_notes_and_normalizes_invalid_ratios() {
    let mut session = SessionState {
        pane_layout: Some(layout()),
        ..Default::default()
    };
    session.pane_layout.as_mut().unwrap().ratio = f32::NAN;
    reconcile_session(&mut session, &[note("A.md"), note("C.md")]);
    assert_eq!(session.tabs, [note("A.md"), note("C.md")]);
    let layout = session.pane_layout.unwrap();
    assert_eq!(layout.ratio, 0.5);
    assert!(!layout.tabs.secondary.contains(&key("B.md")));
}
