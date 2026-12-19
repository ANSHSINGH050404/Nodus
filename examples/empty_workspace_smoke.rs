//! Native empty-workspace check. NODUS_CAPTURE=1 holds for a screenshot and a
//! click on the first recent note. NODUS_NARROW=1 uses a compact window.
use gpui::{AppContext, Application, Timer, WindowBounds, WindowOptions, bounds, point, px, size};
use nodus::{
    NoteId,
    app::{
        NodusRoot,
        actions::{FieldSubmit, NewNote, QuickSwitcher},
        assets::NodusAssets,
        state::ModalKind,
    },
    persistence::AppState,
    plugins::{Change, Kind},
    workspace::atomic_write,
};
use std::time::Duration;

fn main() {
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        hook(info);
        std::process::exit(1);
    }));
    let fixture = tempfile::tempdir().unwrap();
    let workspace = fixture.path().join("Workspace");
    std::fs::create_dir(&workspace).unwrap();
    std::fs::create_dir(workspace.join("Projects")).unwrap();
    for path in ["Projects/Project plan.md", "Meeting notes.md", "Ideas.md"] {
        atomic_write(
            &workspace.join(path),
            "# A note\n\nA place to keep working.\n",
        )
        .unwrap();
    }
    let first = NoteId::parse("Projects/Project plan.md").unwrap();
    let mut state = AppState::load_from(&fixture.path().join("state.json"));
    state.remember_workspace(&workspace);
    state.session_mut(&workspace).recent_notes = vec![
        first.clone(),
        NoteId::parse("Meeting notes.md").unwrap(),
        NoteId::parse("Ideas.md").unwrap(),
    ];
    state
        .plugins
        .apply(Kind::Template, Change::Install, None)
        .unwrap();
    state
        .plugins
        .apply(Kind::Template, Change::Enable, workspace.to_str())
        .unwrap();
    let capture = std::env::var_os("NODUS_CAPTURE").is_some();
    let narrow = std::env::var_os("NODUS_NARROW").is_some();
    Application::new().with_assets(NodusAssets).run(move |cx| {
        let handle = cx
            .open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds(
                        point(px(80.), px(60.)),
                        if narrow {
                            size(px(720.), px(560.))
                        } else {
                            size(px(1280.), px(820.))
                        },
                    ))),
                    ..Default::default()
                },
                |window, cx| cx.new(|cx| NodusRoot::new(state, window, cx)),
            )
            .unwrap();
        cx.activate(true);
        cx.spawn(async move |cx| {
            let mut ready = false;
            for _ in 0..300 {
                ready = handle
                    .update(cx, |root, _, _| root.runtime.is_some() && !root.scanning)
                    .unwrap();
                if ready {
                    break;
                }
                Timer::after(Duration::from_millis(20)).await;
            }
            assert!(ready);
            handle
                .update(cx, |root, _, _| assert!(root.active_note().is_none()))
                .unwrap();
            Timer::after(Duration::from_millis(300)).await;
            if capture {
                println!("CAPTURE_READY: screenshot the empty workspace, then click Project plan");
                Timer::after(Duration::from_secs(30)).await;
                handle
                    .update(cx, |root, _, _| {
                        assert_eq!(root.active_note(), Some(&first))
                    })
                    .unwrap();
                println!("Recent-note click passed");
            } else {
                handle
                    .update(cx, |root, window, cx| {
                        root.open_quick_switcher(&QuickSwitcher, window, cx)
                    })
                    .unwrap();
                Timer::after(Duration::from_millis(200)).await;
                handle
                    .update(cx, |_, window, cx| {
                        window.dispatch_action(Box::new(FieldSubmit), cx)
                    })
                    .unwrap();
                Timer::after(Duration::from_millis(300)).await;
                handle
                    .update(cx, |root, _, _| {
                        assert_eq!(root.active_note(), Some(&first))
                    })
                    .unwrap();
            }
            handle
                .update(cx, |root, window, cx| {
                    root.open_new_note_modal(&NewNote, window, cx)
                })
                .unwrap();
            Timer::after(Duration::from_millis(100)).await;
            handle
                .update(cx, |root, window, cx| {
                    assert!(matches!(root.modal, Some(ModalKind::NewNote { .. })));
                    root.dismiss_modal(window, cx);
                })
                .unwrap();
            println!("Empty workspace navigation and New note passed");
            cx.update(|cx| cx.quit()).unwrap();
        })
        .detach();
    });
}
