//! Native verification of virtual reading, recent-note navigation, and quiet defaults.
//! `cargo run --locked --example reading_navigation_smoke`
//! Set NODUS_CAPTURE=1 to hold the first frame for a manual Tools-menu check.
use gpui::{
    AppContext, Application, EntityInputHandler, Timer, WindowBounds, WindowOptions, bounds, point,
    px, size,
};
use nodus::{
    NoteId,
    app::{
        NodusRoot,
        actions::{CommandPalette, FieldSubmit, QuickSwitcher},
        assets::NodusAssets,
    },
    persistence::{AppState, EditorMode, NotePosition},
    workspace::atomic_write,
};
use std::time::Duration;
fn note(name: &str) -> NoteId {
    NoteId::parse(name).unwrap()
}

fn main() {
    let report = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        report(info);
        std::process::exit(1);
    }));
    let fixture = tempfile::tempdir().unwrap();
    let workspace = fixture.path().join("workspace");
    std::fs::create_dir(&workspace).unwrap();
    let mut source = String::from(
        "# Field notes\n\nA quiet place to think, connect ideas, and keep writing.\n\n> [!NOTE]+ Working context\n> Notes stay in a plain folder. The app keeps its own state elsewhere.\n\n| Focus | Next step |\n| --- | --- |\n| Writing | Keep the note in view |\n| Navigation | Return to recent work |\n\n",
    );
    for i in 0..2_000 {
        source.push_str(&format!("## Section {i}\n\nA paragraph about keeping writing responsive while a long note stays open.\n\n"));
    }
    source.push_str("- [ ] Final task\n");
    atomic_write(&workspace.join("Long.md"), &source).unwrap();
    atomic_write(
        &workspace.join("Other.md"),
        "# Other\n\nA recently used note.\n",
    )
    .unwrap();
    let path = fixture.path().join("state.json");
    let mut state = AppState::load_from(&path);
    state.remember_workspace(&workspace);
    let session = state.session_mut(&workspace);
    session.tabs = vec![note("Long.md"), note("Other.md")];
    session.active = Some(note("Long.md"));
    session.positions.insert(
        note("Long.md"),
        NotePosition {
            mode: Some(EditorMode::Reading),
            ..Default::default()
        },
    );
    let capture = std::env::var_os("NODUS_CAPTURE").is_some();
    Application::new().with_assets(NodusAssets).run(move |cx| {
        let window = cx.open_window(WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds(point(px(80.0), px(60.0)), size(px(1280.0), px(820.0))))),
            ..Default::default()
        }, |window, cx| cx.new(|cx| NodusRoot::new(state, window, cx))).unwrap();
        cx.activate(true);
        cx.spawn(async move |cx| {
            let mut loaded = false;
            for _ in 0..300 {
                loaded = window.update(cx, |root, _, _| root.open_tabs.len() == 2 && !root.scanning).unwrap();
                if loaded { break; }
                Timer::after(Duration::from_millis(20)).await;
            }
            assert!(loaded);
            window.update(cx, |root, window, cx| root.show_command_palette(&CommandPalette, window, cx)).unwrap();
            Timer::after(Duration::from_millis(100)).await;
            window.update(cx, |root, window, cx| {
                root.modal_field.as_ref().unwrap().update(cx, |field, cx| {
                    field.replace_text_in_range(None, "Load more reading content", window, cx);
                });
            }).unwrap();
            Timer::after(Duration::from_millis(100)).await;
            window.update(cx, |_, window, cx| window.dispatch_action(Box::new(FieldSubmit), cx)).unwrap();
            Timer::after(Duration::from_millis(100)).await;
            window.update(cx, |root, _, cx| {
                assert!(root.active_tab_item().unwrap().note().unwrap().editor.as_ref().unwrap().read(cx).reading_document().next_line > 500,
                    "Load more remains keyboard-accessible before the footer is visible");
            }).unwrap();
            println!("Keyboard Load more check passed");
            window.update(cx, |root, _, cx| {
                assert!(!root.backlinks_open, "fresh sessions leave backlinks closed");
                let tab = root.active_tab_item().unwrap().note().unwrap();
                let editor = tab.editor.as_ref().unwrap().read(cx);
                while editor.load_more_reading() {}
                cx.notify();
            }).unwrap();
            Timer::after(Duration::from_millis(300)).await;
            window.update(cx, |root, _, cx| {
                let tab = root.active_tab_item().unwrap().note().unwrap();
                let blocks = tab.editor.as_ref().unwrap().read(cx).reading_document().blocks.len();
                let built = tab.reading_scroll.rendered_rows();
                assert!(blocks > 4_000);
                assert!(built > 0 && built < 200, "only viewport rows are constructed: {built} / {blocks}");
                println!("Virtual reading: {built} row constructions for {blocks} loaded blocks");
            }).unwrap();
            if capture {
                println!("CAPTURE_READY: inspect the writing surface, open Tools, then choose Browse tags with the keyboard");
                Timer::after(Duration::from_secs(30)).await;
                window.update(cx, |root, _, _| assert_eq!(root.sidebar_mode, nodus::app::state::SidebarMode::Tags)).unwrap();
                println!("Tools-menu keyboard check passed");
            }
            let jump = 3_500;
            window.update(cx, |root, _, cx| {
                root.active_tab_item().unwrap().note().unwrap().reading_scroll.scroll_to_top_of_item(jump);
                cx.notify();
            }).unwrap();
            Timer::after(Duration::from_millis(200)).await;
            window.update(cx, |root, _, cx| {
                let tab = root.active_tab_item().unwrap().note().unwrap();
                assert_eq!(tab.reading_scroll.top_item(), jump);
                assert!(tab.reading_scroll.rendered_rows() < 200);
                root.preferences.editor_width = 560.0;
                cx.notify();
            }).unwrap();
            Timer::after(Duration::from_millis(200)).await;
            window.update(cx, |root, window, cx| {
                assert_eq!(root.active_tab_item().unwrap().note().unwrap().reading_scroll.top_item(), jump);
                root.open_note(note("Other.md"), true, window, cx);
                root.open_note(note("Long.md"), true, window, cx);
                root.open_quick_switcher(&QuickSwitcher, window, cx);
            }).unwrap();
            Timer::after(Duration::from_millis(100)).await;
            window.update(cx, |_, window, cx| window.dispatch_action(Box::new(FieldSubmit), cx)).unwrap();
            Timer::after(Duration::from_millis(200)).await;
            window.update(cx, |root, _, _| assert_eq!(root.active_note(), Some(&note("Other.md")))).unwrap();
            println!("Virtual reading jumps, width changes, and recent-note Enter checks passed");
            cx.update(|cx| cx.quit()).unwrap();
        }).detach();
    });
    let loaded = AppState::load_from(&path);
    let session = loaded.session(&workspace).unwrap();
    assert_eq!(session.recent_notes.first(), Some(&note("Other.md")));
    assert_eq!(
        session.positions[&note("Long.md")]
            .reading_anchor
            .unwrap()
            .block,
        3_500
    );
    println!("Reading anchors and recent notes persisted on quit");
}
