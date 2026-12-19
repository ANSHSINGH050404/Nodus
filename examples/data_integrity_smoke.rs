//! Run with cargo run --locked --example data_integrity_smoke on a desktop.
use gpui::{Application, Timer, WindowOptions, prelude::*};
use nodus::{
    app::{NodusRoot, actions::Save, assets::NodusAssets, state::ModalKind},
    persistence::AppState,
    workspace::{atomic_write, create_note_with_contents},
};
use std::{path::Path, time::Duration};

fn main() {
    let workspace = tempfile::tempdir().unwrap();
    let storage = tempfile::tempdir().unwrap();
    let config = storage.path().join("state.json");
    let mut state = AppState::load_from(&config);
    // An invalid save destination must surface in the UI.
    std::fs::create_dir(&config).unwrap();
    let path = workspace.path();
    let note = create_note_with_contents(path, Path::new(""), "Test", "original").unwrap();
    state.remember_workspace(path);
    let session = state.session_mut(path);
    session.tabs.push(note.clone());
    session.active = Some(note.clone());
    Application::new().with_assets(NodusAssets).run(move |cx| {
        let handle = cx.open_window(WindowOptions::default(), move |window, cx| {
            cx.new(|cx| NodusRoot::new(state, window, cx))
        }).unwrap();
        cx.activate(true);
        cx.spawn(async move |cx| {
            for _ in 0..200 {
                if handle.update(cx, |root, _, _| root.active_note().is_some()).unwrap() {
                    break;
                }
                Timer::after(Duration::from_millis(50)).await;
            }
            handle.update(cx, |root, _, cx| root.save_session_state(cx)).unwrap();
            let mut warned = false;
            for _ in 0..100 {
                warned = handle.update(cx, |root, _, _| {
                    root.toasts.iter().any(|t| t.message.contains("Could not save the workspace session"))
                }).unwrap();
                if warned { break; }
                Timer::after(Duration::from_millis(50)).await;
            }
            assert!(warned, "background session failures surface in the UI");
            handle.update(cx, |root, window, cx| {
                assert_eq!(root.active_note(), Some(&note));
                let editor = root.active_tab_item().unwrap().note().unwrap().editor.clone().unwrap();
                editor.update(cx, |editor, cx| {
                    editor.set_find_query("original", cx);
                    assert_eq!(editor.replace_all("local", cx), 1);
                });
                let path = root.runtime.as_ref().unwrap().workspace.note_path(&note);
                atomic_write(&path, "external").unwrap();
                root.save_active_note(&Save, window, cx);
                assert!(matches!(&root.modal, Some(ModalKind::ExternalConflict { local_text, disk_text, .. })
                    if local_text == "local" && disk_text == "external"));
                assert_eq!(editor.read(cx).text(), "local");
                assert!(editor.read(cx).is_dirty());
                assert_eq!(nodus::workspace::read_note(&path).unwrap(), "external");
                println!("Session warning and edit conflict checks passed");
                cx.quit();
            }).unwrap();
        }).detach();
    });
}
