//! Isolated visual review: cargo run --locked --example redesign_review
//! All workspace and profile data stays under target/redesign-review.
use nodus::{
    NoteId,
    persistence::{AppState, EditorMode, NotePosition},
    workspace::atomic_write,
};
use std::path::PathBuf;

fn main() {
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/redesign-review");
    let workspace = fixture.join("Field Notes");
    std::fs::create_dir_all(workspace.join("Projects")).unwrap();
    atomic_write(&workspace.join("Projects/System design.md"),
        "# System design\n\n## Overview\n\nA small set of services handles intake, processing, and storage. This note records what each service owns and where the boundaries sit, so changes can be made without surprising the rest of the system.\n\n## Design principles\n\n> Keep the request path short. Move slow or retryable work to the background.\n\n## Component map\n\n| Component | Responsibility | Runs |\n| --- | --- | --- |\n| Gateway | Validates and routes incoming requests | On request |\n| Worker | Processes queued jobs and retries failures | In background |\n| Storage | Persists records and job state | On demand |\n\n## Open questions\n\n- How many times should a job retry before it needs manual review?\n\nSee [[Architecture decisions]].\n").unwrap();
    atomic_write(
        &workspace.join("Projects/Architecture decisions.md"),
        "# Architecture decisions\n\nService boundaries and ownership. See [[System design]].\n",
    )
    .unwrap();
    atomic_write(
        &workspace.join("Projects/Release checklist.md"),
        "# Release checklist\n\nPre-release system review for [[System design]].\n",
    )
    .unwrap();
    let mut state = AppState::load_from(&fixture.join("profile/state.json"));
    state.remember_workspace(&workspace);
    let session = state.session_mut(&workspace);
    let note = NoteId::parse("Projects/System design.md").unwrap();
    session.tabs = vec![note.clone()];
    session.active = Some(note.clone());
    session.backlinks_open = true;
    session.positions.insert(
        note,
        NotePosition {
            mode: Some(EditorMode::Reading),
            ..Default::default()
        },
    );
    state.save().unwrap();
    nodus::app::run_with_state(state);
}
