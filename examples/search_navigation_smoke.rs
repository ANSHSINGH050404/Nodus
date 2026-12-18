//! cargo run --locked --example search_navigation_smoke
use gpui::{AppContext, Application, EntityInputHandler, Timer, WindowOptions};
use nodus::{
    NoteId,
    app::{
        NodusRoot,
        actions::{FieldSubmit, FindInWorkspace},
        assets::NodusAssets,
        state::SidebarMode,
    },
    persistence::{AppState, EditorMode, NotePosition},
    workspace::atomic_write,
};
use std::{path::PathBuf, time::Duration};

fn id(name: &str) -> NoteId {
    NoteId::parse(name).unwrap()
}

fn main() {
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/search-navigation-smoke");
    let workspace = fixture.join("workspace");
    let config = fixture.join("profile/state.json");
    std::fs::create_dir_all(&workspace).unwrap();
    let source = format!("{}\nİstanbul ΟΣ release plan", "paragraph\n".repeat(700));
    atomic_write(&workspace.join("Long.md"), &source).unwrap();
    atomic_write(&workspace.join("Title only.md"), "unrelated prose").unwrap();
    for n in 0..237 {
        atomic_write(
            &workspace.join(format!("Page {n:03}.md")),
            "paginationmarker",
        )
        .unwrap();
    }
    let mut state = AppState::load_from(&config);
    state.remember_workspace(&workspace);
    let session = state.session_mut(&workspace);
    session.tabs = vec![id("Long.md"), id("Title only.md")];
    session.active = Some(id("Long.md"));
    session.pane_layout = None;
    for name in ["Long.md", "Title only.md"] {
        session.positions.insert(
            id(name),
            NotePosition {
                mode: Some(EditorMode::Reading),
                ..Default::default()
            },
        );
    }
    state.save().unwrap();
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
                    .update(cx, |root, _, _| root.open_tabs.len() == 2)
                    .unwrap();
                if loaded {
                    break;
                }
                Timer::after(Duration::from_millis(50)).await;
            }
            assert!(loaded);
            for (query, sidebar, expected_note, expected_selection) in [
                ("\"release plan\"", false, "Long.md", Some("release plan")),
                ("οσ", true, "Long.md", Some("ΟΣ")),
                ("title:\"Title only\"", false, "Title only.md", None),
            ] {
                handle
                    .update(cx, |root, window, cx| {
                        if sidebar {
                            root.set_sidebar_mode(SidebarMode::Search, window, cx);
                            root.sidebar_search_field.update(cx, |field, cx| {
                                field.replace_text_in_range(None, query, window, cx)
                            });
                        } else {
                            root.open_search_panel(&FindInWorkspace, window, cx);
                            root.modal_field.as_ref().unwrap().update(cx, |field, cx| {
                                field.replace_text_in_range(None, query, window, cx)
                            });
                        }
                    })
                    .unwrap();
                let mut found = false;
                for _ in 0..100 {
                    found = handle
                        .update(cx, |root, _, _| {
                            let results = if sidebar {
                                &root.sidebar_search_results
                            } else {
                                &root.search_results
                            };
                            results.len() == 1 && results[0].note == id(expected_note)
                        })
                        .unwrap();
                    if found {
                        break;
                    }
                    Timer::after(Duration::from_millis(50)).await;
                }
                assert!(found, "query completes: {query}");
                handle
                    .update(cx, |root, window, cx| {
                        if query == "\"release plan\"" {
                            // Shift the actual match after the index result was returned. A dirty
                            // editor must keep its text and navigate to the new position.
                            let editor = root
                                .active_tab_item()
                                .unwrap()
                                .note()
                                .unwrap()
                                .editor
                                .clone()
                                .unwrap();
                            editor.update(cx, |editor, cx| {
                                editor.set_find_query("İstanbul", cx);
                                assert_eq!(editor.replace_all("unsaved preface İstanbul", cx), 1);
                                editor.clear_find(cx);
                            });
                        }
                        window.dispatch_action(Box::new(FieldSubmit), cx);
                    })
                    .unwrap();
                Timer::after(Duration::from_millis(150)).await;
                handle
                    .update(cx, |root, _, cx| {
                        assert_eq!(root.active_note(), Some(&id(expected_note)));
                        let tab = root.active_tab_item().unwrap().note().unwrap();
                        let editor = tab.editor.as_ref().unwrap().read(cx);
                        if let Some(selected) = expected_selection {
                            assert!(!tab.reading);
                            assert!(!editor.is_live_preview());
                            assert_eq!(&editor.text()[editor.selection()], selected);
                            assert!(editor.scroll_offset() > 400.0, "late match is revealed");
                            assert!(editor.text().contains("unsaved preface İstanbul"));
                        } else {
                            assert!(tab.reading, "title-only result preserves Reading mode");
                        }
                    })
                    .unwrap();
            }
            for sidebar in [false, true] {
                handle
                    .update(cx, |root, window, cx| {
                        if sidebar {
                            root.dismiss_modal(window, cx);
                            root.set_sidebar_mode(SidebarMode::Search, window, cx);
                            root.sidebar_search_field.update(cx, |field, cx| {
                                field.set_text("", false, cx);
                                field.replace_text_in_range(None, "paginationmarker", window, cx);
                            });
                        } else {
                            root.open_search_panel(&FindInWorkspace, window, cx);
                            root.modal_field.as_ref().unwrap().update(cx, |field, cx| {
                                field.replace_text_in_range(None, "paginationmarker", window, cx);
                            });
                        }
                    })
                    .unwrap();
                let page_size = if sidebar { 100 } else { 50 };
                for expected_count in (1..).map(|page| (page * page_size).min(237)) {
                    let mut done = false;
                    for _ in 0..100 {
                        done = handle
                            .update(cx, |root, _, _| {
                                let (results, pending) = if sidebar {
                                    (&root.sidebar_search_results, root.sidebar_search_pending)
                                } else {
                                    (&root.search_results, root.search_pending)
                                };
                                !pending && results.len() == expected_count
                            })
                            .unwrap();
                        if done {
                            break;
                        }
                        Timer::after(Duration::from_millis(50)).await;
                    }
                    assert!(done, "page {expected_count} loads");
                    handle
                        .update(cx, |root, _, cx| {
                            let expected = root
                                .runtime
                                .as_ref()
                                .unwrap()
                                .index
                                .search("paginationmarker", expected_count);
                            let results = if sidebar {
                                &root.sidebar_search_results
                            } else {
                                &root.search_results
                            };
                            assert_eq!(results, &expected, "all ranked results occur once");
                            let has_more = if sidebar {
                                root.sidebar_search_has_more
                            } else {
                                root.search_has_more
                            };
                            assert_eq!(has_more, expected_count < 237);
                            if has_more {
                                root.load_more_search_results(sidebar, cx);
                                root.load_more_search_results(sidebar, cx); // repeated click does not append twice
                            }
                        })
                        .unwrap();
                    if expected_count == 237 {
                        break;
                    }
                }
                // A page in flight cannot append results from an earlier corpus.
                handle
                    .update(cx, |root, window, cx| {
                        if sidebar {
                            root.sidebar_search_field.update(cx, |field, cx| {
                                field.set_text("", false, cx);
                                field.replace_text_in_range(None, "paginationmarker", window, cx);
                            });
                        } else {
                            root.open_search_panel(&FindInWorkspace, window, cx);
                            root.modal_field.as_ref().unwrap().update(cx, |field, cx| {
                                field.replace_text_in_range(None, "paginationmarker", window, cx);
                            });
                        }
                    })
                    .unwrap();
                Timer::after(Duration::from_millis(350)).await;
                handle
                    .update(cx, |root, _, cx| {
                        root.load_more_search_results(sidebar, cx);
                        root.runtime
                            .as_mut()
                            .unwrap()
                            .update_note(id("Page 000.md"), "changed");
                        cx.notify();
                    })
                    .unwrap();
                let mut reset = false;
                for _ in 0..100 {
                    reset = handle
                        .update(cx, |root, _, _| {
                            let (results, pending) = if sidebar {
                                (&root.sidebar_search_results, root.sidebar_search_pending)
                            } else {
                                (&root.search_results, root.search_pending)
                            };
                            !pending
                                && results.len() == page_size
                                && results.iter().all(|hit| hit.note != id("Page 000.md"))
                        })
                        .unwrap();
                    if reset {
                        break;
                    }
                    Timer::after(Duration::from_millis(50)).await;
                }
                assert!(reset, "corpus replacement starts a fresh first page");
                handle
                    .update(cx, |root, _, cx| {
                        root.runtime
                            .as_mut()
                            .unwrap()
                            .update_note(id("Page 000.md"), "paginationmarker");
                        cx.notify();
                    })
                    .unwrap();
            }
            println!("Workspace search navigation and pagination checks passed");
            cx.update(|cx| cx.quit()).unwrap();
        })
        .detach();
    });
}
