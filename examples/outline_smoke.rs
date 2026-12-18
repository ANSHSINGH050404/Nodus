//! cargo run --locked --example outline_smoke
use gpui::{AppContext, Application, EntityInputHandler, Timer, WindowOptions};
use nodus::{
    NoteId,
    app::{
        NodusRoot,
        actions::{FieldSubmit, NavigateBack, NavigateForward},
        assets::NodusAssets,
        state::ModalKind,
    },
    persistence::{AppState, EditorMode, NotePosition},
    workspace::atomic_write,
};
use std::{path::PathBuf, time::Duration};

fn id(name: &str) -> NoteId {
    NoteId::parse(name).unwrap()
}

fn main() {
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/outline-smoke");
    let workspace = fixture.join("workspace");
    let config = fixture.join("profile/state.json");
    std::fs::create_dir_all(&workspace).unwrap();
    let source = format!(
        "# Same\n\n# Same-1\n\n{}# Same\n",
        "Paragraph.\n\n".repeat(600)
    );
    let mut state = AppState::load_from(&config);
    state.remember_workspace(&workspace);
    let session = state.session_mut(&workspace);
    session.tabs.clear();
    session.positions.clear();
    session.pane_layout = None;
    let modes = [
        ("Source.md", EditorMode::Source),
        ("Preview.md", EditorMode::LivePreview),
        ("Reading.md", EditorMode::Reading),
    ];
    for (name, mode) in modes {
        atomic_write(&workspace.join(name), &source).unwrap();
        session.tabs.push(id(name));
        session.positions.insert(
            id(name),
            NotePosition {
                mode: Some(mode),
                ..Default::default()
            },
        );
    }
    session.active = Some(id("Source.md"));
    state.save().unwrap();
    Application::new().with_assets(NodusAssets).run(move |cx| {
        let handle = cx.open_window(WindowOptions::default(), move |window, cx| {
            cx.new(|cx| NodusRoot::new(state, window, cx))
        }).unwrap();
        cx.activate(true);
        cx.spawn(async move |cx| {
            let mut loaded = false;
            for _ in 0..200 {
                loaded = handle.update(cx, |root, _, _| root.open_tabs.len() == 3).unwrap();
                if loaded { break; }
                Timer::after(Duration::from_millis(50)).await;
            }
            assert!(loaded);
            let clipboard = cx.update(|cx| cx.read_from_clipboard()).unwrap();
            for (name, mode) in modes {
                handle.update(cx, |root, window, cx| {
                    root.open_note(id(name), true, window, cx);
                    root.history.clear();
                    root.show_outline(window, cx);
                }).unwrap();
                let mut ready = false;
                for _ in 0..100 {
                    ready = handle.update(cx, |root, _, _| {
                        matches!(&root.modal, Some(ModalKind::Outline { headings: Some(headings), .. }) if headings.len() == 3)
                    }).unwrap();
                    if ready { break; }
                    Timer::after(Duration::from_millis(50)).await;
                }
                assert!(ready, "outline reads all headings");
                handle.update(cx, |root, window, cx| {
                    assert_eq!(root.outline_current_heading(), Some("same"));
                    root.modal_field.as_ref().unwrap().update(cx, |field, cx| {
                        field.replace_text_in_range(None, "same", window, cx);
                    });
                }).unwrap();
                Timer::after(Duration::from_millis(50)).await;
                handle.update(cx, |root, window, cx| {
                    assert_eq!(root.outline_query, "same");
                    root.outline_selected = 2;
                    root.activate_outline_heading(true, window, cx);
                    assert_eq!(cx.read_from_clipboard().and_then(|item| item.text()), Some("[Same](#same-2)".into()));
                    window.dispatch_action(Box::new(FieldSubmit), cx);
                }).unwrap();
                Timer::after(Duration::from_millis(250)).await;
                handle.update(cx, |root, window, cx| {
                    let tab = root.active_tab_item().unwrap().note().unwrap();
                    let editor = tab.editor.as_ref().unwrap().read(cx);
                    assert_eq!(editor.text(), source);
                    assert!(!editor.is_dirty());
                    assert_eq!(tab.reading, mode == EditorMode::Reading);
                    if tab.reading {
                        assert!(-f32::from(tab.reading_scroll.offset().y) > 400.0);
                        assert!(editor.reading_lines() >= 1204);
                    } else {
                        assert_eq!(editor.is_live_preview(), mode == EditorMode::LivePreview);
                        assert!(editor.line_col(editor.cursor()).0 >= 1200);
                        assert!(editor.scroll_offset() > 400.0);
                    }
                    root.navigate_back(&NavigateBack, window, cx);
                }).unwrap();
                Timer::after(Duration::from_millis(200)).await;
                handle.update(cx, |root, window, cx| {
                    assert_eq!(root.active_note(), Some(&id(name)));
                    let tab = root.active_tab_item().unwrap().note().unwrap();
                    let editor = tab.editor.as_ref().unwrap().read(cx);
                    assert_eq!(editor.cursor(), 0, "Back restores the origin");
                    assert!(editor.scroll_offset() < 24.0);
                    assert!(-f32::from(tab.reading_scroll.offset().y) < 24.0);
                    assert_eq!(tab.reading, mode == EditorMode::Reading);
                    root.navigate_forward(&NavigateForward, window, cx);
                }).unwrap();
                Timer::after(Duration::from_millis(200)).await;
                handle.update(cx, |root, _, cx| {
                    let tab = root.active_tab_item().unwrap().note().unwrap();
                    let editor = tab.editor.as_ref().unwrap().read(cx);
                    assert!(if tab.reading { -f32::from(tab.reading_scroll.offset().y) > 400.0 }
                        else { editor.line_col(editor.cursor()).0 >= 1200 && editor.scroll_offset() > 400.0 });
                }).unwrap();
            }
            if let Some(clipboard) = clipboard { cx.update(|cx| cx.write_to_clipboard(clipboard)).unwrap(); }
            println!("Outline, duplicate heading links and position history checks passed");
            cx.update(|cx| cx.quit()).unwrap();
        }).detach();
    });
}
