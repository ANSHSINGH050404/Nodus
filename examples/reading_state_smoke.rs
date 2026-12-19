//! Run prepare, then restore in separate processes to check real session restore.
//! cargo run --locked --example reading_state_smoke -- prepare
//! cargo run --locked --example reading_state_smoke -- restore
use gpui::{App, AppContext, Application, EntityInputHandler, Timer, WindowOptions};
use nodus::{
    NoteId,
    app::{
        NodusRoot,
        actions::{EditorRedo, EditorUndo, FindInWorkspace, Save},
        assets::NodusAssets,
    },
    markdown::reading::{Block, TaskMarker},
    persistence::{AppState, EditorMode, NotePosition},
    workspace::atomic_write,
};
use std::{path::PathBuf, time::Duration};

fn id(name: &str) -> NoteId {
    NoteId::parse(name).unwrap()
}

fn task(root: &NodusRoot, cx: &App) -> TaskMarker {
    let editor = root
        .active_tab_item()
        .unwrap()
        .note()
        .unwrap()
        .editor
        .as_ref()
        .unwrap()
        .read(cx);
    let document = editor.reading_document();
    assert!(!document.truncated, "loaded content remains available");
    document
        .blocks
        .iter()
        .find_map(|block| match block {
            Block::List { items, .. } => items.iter().find_map(|item| item.task.clone()),
            _ => None,
        })
        .expect("late task remains visible")
}

fn main() {
    let phase = std::env::args().nth(1).expect("choose prepare or restore");
    assert!(matches!(phase.as_str(), "prepare" | "restore"));
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/reading-state-smoke");
    let workspace = fixture.join("workspace");
    let config = fixture.join("profile/state.json");
    if phase == "prepare" {
        std::fs::create_dir_all(&workspace).unwrap();
        atomic_write(
            &workspace.join("Long.md"),
            &("Paragraph.\n\n".repeat(700) + "- [ ] later task\n"),
        )
        .unwrap();
        atomic_write(&workspace.join("Source.md"), "needle").unwrap();
        atomic_write(&workspace.join("Preview.md"), "**Live Preview**").unwrap();
        let mut state = AppState::load_from(&config);
        state.remember_workspace(&workspace);
        let session = state.session_mut(&workspace);
        session.tabs = vec![id("Long.md"), id("Source.md"), id("Preview.md")];
        session.active = Some(id("Long.md"));
        for (name, mode) in [
            ("Long.md", EditorMode::Reading),
            ("Source.md", EditorMode::Source),
            ("Preview.md", EditorMode::LivePreview),
        ] {
            session.positions.insert(
                id(name),
                NotePosition {
                    mode: Some(mode),
                    reading_lines: 1000,
                    ..Default::default()
                },
            );
        }
        state.save().unwrap();
    }
    let state = AppState::load_from(&config);
    let expected_scroll =
        state.session(&workspace).unwrap().positions[&id("Long.md")].reading_scroll_y;
    let expected_anchor =
        state.session(&workspace).unwrap().positions[&id("Long.md")].reading_anchor;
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
                    .update(cx, |root, _, _| root.active_note() == Some(&id("Long.md")))
                    .unwrap();
                if loaded {
                    break;
                }
                Timer::after(Duration::from_millis(50)).await;
            }
            assert!(loaded, "workspace opens");
            Timer::after(Duration::from_millis(200)).await;
            handle
                .update(cx, |root, _, cx| {
                    for tab in root.open_tabs.iter().filter_map(|tab| tab.note()) {
                        let editor = tab.editor.as_ref().unwrap().read(cx);
                        match tab.note.file_name().as_str() {
                            "Long.md" => assert!(tab.reading),
                            "Source.md" => {
                                assert!(!tab.reading);
                                assert!(!editor.is_live_preview());
                            }
                            "Preview.md" => {
                                assert!(!tab.reading);
                                assert!(editor.is_live_preview());
                            }
                            _ => panic!("unexpected note"),
                        }
                    }
                    if phase == "prepare" {
                        let editor = root
                            .active_tab_item()
                            .unwrap()
                            .note()
                            .unwrap()
                            .editor
                            .clone()
                            .unwrap();
                        while editor.read(cx).load_more_reading() {}
                        let marker = task(root, cx);
                        assert!(!marker.checked);
                        editor.update(cx, |editor, cx| {
                            assert!(editor.toggle_task(&marker, editor.revision(), cx))
                        });
                        assert!(task(root, cx).checked);
                    } else {
                        assert!(task(root, cx).checked);
                        let tab = root.active_tab_item().unwrap().note().unwrap();
                        assert!(
                            -f32::from(tab.reading_scroll.offset().y) > 400.0,
                            "reading position restores"
                        );
                        if let Some(expected) = expected_anchor {
                            let actual = tab.reading_scroll.anchor().unwrap();
                            assert_eq!(actual.block, expected.block);
                            assert!(
                                (actual.offset - expected.offset).abs() < 24.0,
                                "logical reading anchor restores near the saved task"
                            );
                        } else {
                            assert!(
                                (-f32::from(tab.reading_scroll.offset().y) - expected_scroll).abs()
                                    < 24.0,
                                "legacy pixel position restores"
                            );
                        }
                    }
                })
                .unwrap();
            if phase == "prepare" {
                handle
                    .update(cx, |root, window, cx| {
                        window.focus(&root.focus_handle);
                        window.dispatch_action(Box::new(EditorUndo), cx);
                    })
                    .unwrap();
                Timer::after(Duration::from_millis(100)).await;
                handle
                    .update(cx, |root, window, cx| {
                        assert!(!task(root, cx).checked);
                        window.dispatch_action(Box::new(EditorRedo), cx);
                    })
                    .unwrap();
                Timer::after(Duration::from_millis(100)).await;
                handle
                    .update(cx, |root, window, cx| {
                        assert!(task(root, cx).checked);
                        root.save_active_note(&Save, window, cx);
                        let tab = root.active_tab_item().unwrap().note().unwrap();
                        let document = tab.editor.as_ref().unwrap().read(cx).reading_document();
                        tab.reading_scroll
                            .scroll_to_top_of_item(document.blocks.len() - 1);
                        root.save_session_state(cx);
                    })
                    .unwrap();
                handle
                    .update(cx, |root, window, cx| {
                        root.open_search_panel(&FindInWorkspace, window, cx);
                        root.modal_field.as_ref().unwrap().update(cx, |field, cx| {
                            field.replace_text_in_range(None, "needle", window, cx)
                        });
                    })
                    .unwrap();
                let mut found = false;
                for _ in 0..100 {
                    found = handle
                        .update(cx, |root, _, _| {
                            !root.search_pending
                                && root.search_results.len() == 1
                                && root.search_results[0].note == id("Source.md")
                        })
                        .unwrap();
                    if found {
                        break;
                    }
                    Timer::after(Duration::from_millis(50)).await;
                }
                assert!(found, "initial search completes");
                for checked in [false, true] {
                    let (before, request) = handle
                        .update(cx, |root, _, cx| {
                            let marker = task(root, cx);
                            let editor = root
                                .active_tab_item()
                                .unwrap()
                                .note()
                                .unwrap()
                                .editor
                                .clone()
                                .unwrap();
                            editor.update(cx, |editor, cx| {
                                assert!(editor.toggle_task(&marker, editor.revision(), cx))
                            });
                            assert_eq!(task(root, cx).checked, checked);
                            (
                                root.runtime.as_ref().unwrap().index.revision_token(),
                                root.search_request_id,
                            )
                        })
                        .unwrap();
                    let mut saved = false;
                    for _ in 0..100 {
                        saved = handle
                            .update(cx, |root, _, cx| {
                                let editor = root
                                    .active_tab_item()
                                    .unwrap()
                                    .note()
                                    .unwrap()
                                    .editor
                                    .as_ref()
                                    .unwrap()
                                    .read(cx);
                                !editor.is_dirty()
                                    && root.runtime.as_ref().unwrap().index.revision_token()
                                        != before
                                    && root.search_request_id > request
                                    && !root.search_pending
                                    && root.search_results.len() == 1
                                    && root.search_results[0].note == id("Source.md")
                            })
                            .unwrap();
                        if saved {
                            break;
                        }
                        Timer::after(Duration::from_millis(50)).await;
                    }
                    assert!(saved, "autosave retries the open query");
                    handle
                        .update(cx, |root, _, cx| {
                            assert_eq!(task(root, cx).checked, checked);
                            let tab = root.active_tab_item().unwrap().note().unwrap();
                            assert!(
                                -f32::from(tab.reading_scroll.offset().y) > 400.0,
                                "loaded task anchor survives the edit"
                            );
                        })
                        .unwrap();
                }
                handle
                    .update(cx, |root, _, cx| {
                        let root_path = root.runtime.as_ref().unwrap().workspace.root();
                        atomic_write(&root_path.join("Source.md"), "removed").unwrap();
                        atomic_write(&root_path.join("Preview.md"), "needle").unwrap();
                        root.refresh_workspace_sync(cx);
                    })
                    .unwrap();
                let mut refreshed = false;
                for _ in 0..100 {
                    refreshed = handle
                        .update(cx, |root, _, _| {
                            !root.search_pending
                                && root.search_results.len() == 1
                                && root.search_results[0].note == id("Preview.md")
                        })
                        .unwrap();
                    if refreshed {
                        break;
                    }
                    Timer::after(Duration::from_millis(50)).await;
                }
                assert!(
                    refreshed,
                    "unchanged query refreshes against the replacement index"
                );
                handle
                    .update(cx, |root, window, cx| {
                        root.dismiss_modal(window, cx);
                        root.save_session_state(cx);
                    })
                    .unwrap();
            }
            println!("Reading and search state checks passed for {phase}");
            cx.update(|cx| cx.quit()).unwrap();
        })
        .detach();
    });
}
