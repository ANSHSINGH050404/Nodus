//! Native smoke probe: opens a real GPUI window against disposable notes.
//! Run explicitly with `cargo run --locked --example background_io_probe`.
use gpui::{App, AppContext, Application, EntityInputHandler, WindowOptions};
use nodus::{
    NoteId,
    app::{NodusRoot, assets::NodusAssets, state::TabItem},
    persistence::AppState,
    workspace::atomic_write,
};
use std::time::{Duration, Instant};

fn note(name: &str) -> NoteId {
    NoteId::parse(name).unwrap()
}

fn main() {
    let report_panic = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        report_panic(info);
        std::process::exit(1);
    }));
    let fixture = tempfile::tempdir().unwrap();
    let workspace = fixture.path().join("notes");
    std::fs::create_dir(&workspace).unwrap();
    atomic_write(&workspace.join("A.md"), "# A\n").unwrap();
    atomic_write(&workspace.join("B.md"), &"a long note\n".repeat(100_000)).unwrap();
    atomic_write(&workspace.join("C.md"), "# C\n").unwrap();
    let state_path = fixture.path().join("config/state.json");
    let mut state = AppState::load_from(&state_path);
    state.remember_workspace(&workspace);
    state.session_mut(&workspace).tabs = vec![note("A.md")];
    state.session_mut(&workspace).active = Some(note("A.md"));
    let check_workspace = workspace.clone();
    Application::new().with_assets(NodusAssets).run(move |cx: &mut App| {
        let window = cx.open_window(WindowOptions::default(), |window, cx| {
            cx.new(|cx| NodusRoot::new(state, window, cx))
        }).unwrap();
        cx.spawn(async move |cx| {
            let started = Instant::now();
            let mut stage = 0;
            loop {
                cx.background_executor().timer(Duration::from_millis(20)).await;
                assert!(started.elapsed() < Duration::from_secs(30), "native probe timed out at stage {stage}");
                let done = window.update(cx, |root, window, cx| {
                    if root.scanning || root.runtime.is_none() { return false; }
                    match stage {
                        0 => {
                            assert_eq!(root.active_note(), Some(&note("A.md")));
                            // Both reads launch in the same foreground turn: B
                            // must never win after the newer request for C.
                            root.open_note(note("B.md"), true, window, cx);
                            root.open_note(note("C.md"), true, window, cx);
                            stage = 1;
                        }
                        1 if root.active_note() == Some(&note("C.md")) => {
                            assert!(!root.open_tabs.iter().any(|tab| tab.key().note() == Some(&note("B.md"))));
                            for _ in 0..25 {
                                root.open_note(note("A.md"), true, window, cx);
                                root.open_note(note("C.md"), true, window, cx);
                            }
                            root.open_note(note("A.md"), true, window, cx);
                            let editor = root.open_tabs.iter().find_map(|tab| match tab {
                                TabItem::Note(tab) if tab.note == note("A.md") => tab.editor.clone(),
                                _ => None,
                            }).unwrap();
                            editor.update(cx, |editor, cx| editor.replace_text_in_range(None, "saved by autosave", window, cx));
                            stage = 2;
                        }
                        2 => {
                            let editor = root.open_tabs.iter().find_map(|tab| match tab {
                                TabItem::Note(tab) if tab.note == note("A.md") => tab.editor.clone(),
                                _ => None,
                            }).unwrap();
                            if editor.read(cx).is_dirty() { return false; }
                            assert_eq!(std::fs::read_to_string(workspace.join("A.md")).unwrap(), editor.read(cx).text());
                            assert_eq!(root.runtime.as_ref().unwrap().index.links().source(&note("A.md")), Some(editor.read(cx).text()));
                            // Closing an edited note remains a durable barrier.
                            editor.update(cx, |editor, cx| editor.replace_text_in_range(None, " then close", window, cx));
                            let expected = editor.read(cx).text().to_owned();
                            let pane = root.pane_tabs.focused();
                            root.close_tab_in_pane(pane, &nodus::persistence::TabKey::Note(note("A.md")), window, cx);
                            assert_eq!(std::fs::read_to_string(workspace.join("A.md")).unwrap(), expected);
                            assert!(!root.open_tabs.iter().any(|tab| tab.key().note() == Some(&note("A.md"))));
                            return true;
                        }
                        _ => {}
                    }
                    false
                }).unwrap();
                if done {
                    println!("PASS native probe: latest open wins, loaded-note switching, autosave, index publication, durable close");
                    cx.update(|cx| cx.quit()).unwrap();
                    break;
                }
            }
        }).detach();
    });
    let loaded = AppState::load_from(&state_path);
    let session = loaded.session(&check_workspace).unwrap();
    assert!(!session.tabs.contains(&note("A.md")));
    assert_eq!(session.active, Some(note("C.md")));
    println!("PASS native probe: quit flushed the latest session");
}
