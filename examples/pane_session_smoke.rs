//! cargo run --locked --example pane_session_smoke -- prepare
//! cargo run --locked --example pane_session_smoke -- restore
use gpui::{AppContext, Application, Timer, WindowOptions};
use nodus::{
    NoteId,
    app::{NodusRoot, actions::Save, assets::NodusAssets},
    persistence::{AppState, SplitPane, TabKey},
    workspace::atomic_write,
};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

fn note(name: &str) -> NoteId {
    NoteId::parse(name).unwrap()
}
fn key(name: &str) -> TabKey {
    TabKey::Note(note(name))
}

fn main() {
    let phase = std::env::args().nth(1).expect("choose prepare or restore");
    assert!(matches!(phase.as_str(), "prepare" | "restore"));
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/pane-session-smoke");
    let workspace = fixture.join("workspace");
    let config = fixture.join("profile/state.json");
    if phase == "prepare" {
        std::fs::create_dir_all(&workspace).unwrap();
        for name in ["A.md", "B.md", "C.md"] {
            atomic_write(&workspace.join(name), "alpha").unwrap();
        }
        atomic_write(&workspace.join("picture.svg"), r#"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64"><rect width="64" height="64" fill="gray"/></svg>"#).unwrap();
        let mut state = AppState::load_from(&config);
        state.remember_workspace(&workspace);
        let session = state.session_mut(&workspace);
        session.tabs = vec![note("A.md"), note("B.md"), note("C.md")];
        session.active = Some(note("A.md"));
        session.pane_layout = None;
        state.save().unwrap();
    }
    let state = AppState::load_from(&config);
    Application::new().with_assets(NodusAssets).run(move |cx| {
        let handle = cx
            .open_window(WindowOptions::default(), move |window, cx| {
                cx.new(|cx| NodusRoot::new(state, window, cx))
            })
            .unwrap();
        cx.activate(true);
        cx.spawn(async move |cx| {
            let mut loaded = false;
            for _ in 0..200 {
                loaded = handle
                    .update(cx, |root, _, _| {
                        root.runtime.is_some() && root.open_tabs.len() >= 3
                    })
                    .unwrap();
                if loaded {
                    break;
                }
                Timer::after(Duration::from_millis(50)).await;
            }
            assert!(loaded, "saved tabs load");
            Timer::after(Duration::from_millis(200)).await;
            handle
                .update(cx, |root, window, cx| {
                    if phase == "prepare" {
                        let editor = root
                            .open_tabs
                            .iter()
                            .find_map(|item| {
                                item.note()
                                    .filter(|tab| tab.note == note("A.md"))
                                    .and_then(|tab| tab.editor.clone())
                            })
                            .unwrap();
                        editor.update(cx, |editor, cx| {
                            editor.set_find_query("alpha", cx);
                            assert_eq!(editor.replace_all("edited", cx), 1);
                            editor.clear_find(cx);
                        });
                        assert!(root.pane_tabs.begin_split(key("A.md"), key("B.md")));
                        root.split_vertical = false;
                        root.split_ratio = 0.37;
                        root.pane_tabs.focus_pane(SplitPane::Secondary);
                        root.open_image(Path::new("picture.svg"), window, cx);
                        assert!(editor.read(cx).is_dirty());
                        assert_eq!(editor.read(cx).text(), "edited");
                        root.pane_tabs
                            .select_in_pane(SplitPane::Primary, &key("A.md"));
                        root.save_active_note(&Save, window, cx);
                        assert!(!editor.read(cx).is_dirty());
                        root.pane_tabs
                            .select_in_pane(SplitPane::Primary, &key("C.md"));
                        root.pane_tabs.focus_pane(SplitPane::Secondary);
                        root.save_session_state(cx);
                    }
                    assert!(root.pane_tabs.is_split());
                    assert!(!root.split_vertical);
                    assert!((root.split_ratio - 0.37).abs() < f32::EPSILON);
                    assert_eq!(root.pane_tabs.primary, [key("A.md"), key("C.md")]);
                    assert_eq!(
                        root.pane_tabs.secondary,
                        [key("B.md"), TabKey::Image(PathBuf::from("picture.svg"))]
                    );
                    assert_eq!(root.pane_tabs.primary_active, Some(key("C.md")));
                    assert_eq!(
                        root.pane_tabs.secondary_active,
                        Some(TabKey::Image(PathBuf::from("picture.svg")))
                    );
                    assert_eq!(root.pane_tabs.focused(), SplitPane::Secondary);
                    assert_eq!(root.open_tabs.len(), 4, "one buffer per note and image");
                    let a = root
                        .open_tabs
                        .iter()
                        .find_map(|item| item.note().filter(|tab| tab.note == note("A.md")))
                        .unwrap();
                    assert_eq!(a.editor.as_ref().unwrap().read(cx).text(), "edited");
                    cx.notify();
                })
                .unwrap();
            Timer::after(Duration::from_millis(200)).await;
            println!("Pane session checks passed for {phase}");
            cx.update(|cx| cx.quit()).unwrap();
        })
        .detach();
    });
}
