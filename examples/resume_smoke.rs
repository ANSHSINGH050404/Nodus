use gpui::{App, AppContext, Application, WindowBounds, WindowOptions, bounds, point, px, size};
use nodus::{
    NoteId,
    app::{NodusRoot, actions::OpenResume, assets::NodusAssets, state::ModalKind},
    persistence::{AppState, SessionState},
    resume::ResumeKind,
};
use std::{fs, time::Duration};

fn main() {
    let fixture = tempfile::tempdir().unwrap();
    let workspace = fixture.path().join("Resume demo");
    fs::create_dir(&workspace).unwrap();
    fs::write(workspace.join("Payments.md"), "# Payments\nDecision: Use hosted checkout because it shortens launch.\nQuestion: How should failed payments work?\n- [ ] Compare retry flows\n[[Research]]\n").unwrap();
    fs::write(
        workspace.join("Research.md"),
        "# Research\nDecision: Keep payment credentials outside notes.\n",
    )
    .unwrap();
    let note = NoteId::parse("Payments.md").unwrap();
    let state_path = fixture.path().join("state.json");
    let mut state = AppState::load_from(&state_path);
    state.remember_workspace(&workspace);
    state.set_session(
        &workspace,
        SessionState {
            tabs: vec![note.clone()],
            active: Some(note.clone()),
            ..SessionState::default()
        },
    );
    state.save().unwrap();
    let state = AppState::load_from(&state_path);
    Application::new().with_assets(NodusAssets).run(move |cx: &mut App| {
        let handle = cx.open_window(WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds(point(px(80.), px(60.)), size(px(1280.), px(820.))))),
            ..Default::default()
        }, move |window, cx| cx.new(|cx| NodusRoot::new(state, window, cx))).unwrap();
        cx.activate(true);
        cx.spawn(async move |cx| {
            let _fixture = fixture;
            let mut loaded = false;
            for _ in 0..100 {
                cx.background_executor().timer(Duration::from_millis(100)).await;
                loaded = handle.update(cx, |root, _, _| root.runtime.is_some()).unwrap();
                if loaded { break; }
            }
            assert!(loaded, "fixture workspace loads in the real application");
            // A cancelled result must not resurrect its dialog.
            handle.update(cx, |root, window, cx| {
                root.open_resume(&OpenResume, window, cx);
                assert!(matches!(root.modal, Some(ModalKind::ResumeLoading { .. })));
                root.dismiss_modal(window, cx);
            }).unwrap();
            cx.background_executor().timer(Duration::from_millis(300)).await;
            handle.update(cx, |root, _, _| assert!(root.modal.is_none())).unwrap();
            // Invalidate an in-flight snapshot through an actual editor revision.
            handle.update(cx, |root, window, cx| {
                root.open_resume(&OpenResume, window, cx);
                let editor = root.open_tabs.iter().find_map(|tab| tab.note().and_then(|tab| tab.editor.clone())).unwrap();
                editor.update(cx, |editor, _| {
                    let text = editor.text().to_owned();
                    editor.reload(format!("{text}\n"));
                });
            }).unwrap();
            let mut changed = false;
            for _ in 0..100 {
                cx.background_executor().timer(Duration::from_millis(50)).await;
                changed = handle.update(cx, |root, _, _| matches!(root.modal, Some(ModalKind::ResumeChanged))).unwrap();
                if changed { break; }
            }
            assert!(changed, "changed editor rejects a stale brief");
            handle.update(cx, |root, window, cx| {
                assert_eq!(root.previous_session.active.as_ref(), Some(&note));
                root.open_resume(&OpenResume, window, cx);
                root.open_resume(&OpenResume, window, cx);
            }).unwrap();
            let mut ready = false;
            for _ in 0..100 {
                cx.background_executor().timer(Duration::from_millis(50)).await;
                ready = handle.update(cx, |root, _, _| matches!(root.modal, Some(ModalKind::Resume { .. }))).unwrap();
                if ready { break; }
            }
            assert!(ready, "latest background Resume request completes");
            handle.update(cx, |root, _, _| {
                let Some(ModalKind::Resume { brief }) = &root.modal else { panic!("Resume panel opens"); };
                assert_eq!(brief.focus.as_ref(), Some(&note));
                assert!(brief.items.iter().any(|item| item.kind == ResumeKind::Decision && item.line == 1 && item.text.contains("hosted checkout")));
                assert!(brief.items.iter().any(|item| item.kind == ResumeKind::Question && item.line == 2));
                assert!(brief.items.iter().any(|item| item.kind == ResumeKind::Task && item.line == 3));
                assert_eq!(brief.related, vec![NoteId::parse("Research.md").unwrap()]);
            }).unwrap();
            println!("PASS: workspace, background Resume, cancellation, stale editor rejection, superseded requests, source lines, tasks, connected notes");
            cx.background_executor().timer(Duration::from_millis(100)).await;
            cx.update(|cx| cx.quit()).unwrap();
        }).detach();
    });
}
