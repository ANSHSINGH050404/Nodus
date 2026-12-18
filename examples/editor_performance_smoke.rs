//! Manual native typing/layout probe. Metrics measure dispatch, not presentation.
//! cargo run --locked --example editor_performance_smoke
use gpui::{AppContext, Application, EntityInputHandler, Timer, WindowOptions};
use nodus::{
    NoteId,
    app::{NodusRoot, actions::Save, assets::NodusAssets},
    persistence::{AppState, EditorMode, NotePosition},
    workspace::atomic_write,
};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
fn id(name: &str) -> NoteId {
    NoteId::parse(name).unwrap()
}
fn main() {
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/editor-performance-smoke");
    let workspace = fixture.join("workspace");
    let config = fixture.join("profile/state.json");
    std::fs::create_dir_all(&workspace).unwrap();
    let line = format!(
        "{:63}\n",
        "- [ ] review **draft** with [[Team]] on #work and coffee"
    );
    let source = line.repeat(16_384);
    assert_eq!(source.len(), 1_048_576);
    let mut state = AppState::load_from(&config);
    state.remember_workspace(&workspace);
    let session = state.session_mut(&workspace);
    session.tabs.clear();
    session.positions.clear();
    session.pane_layout = None;
    for (name, mode) in [
        ("Source.md", EditorMode::Source),
        ("Preview.md", EditorMode::LivePreview),
    ] {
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
        let handle = cx.open_window(WindowOptions::default(), move |window, cx| cx.new(|cx| NodusRoot::new(state, window, cx))).unwrap();
        cx.activate(true);
        cx.spawn(async move |cx| {
            let mut loaded = false;
            for _ in 0..200 {
                loaded = handle.update(cx, |root, _, _| root.open_tabs.len() == 2).unwrap();
                if loaded { break; }
                Timer::after(Duration::from_millis(50)).await;
            }
            assert!(loaded);
            let mut records = Vec::new();
            for name in ["Source.md", "Preview.md"] {
                handle.update(cx, |root, window, cx| {
                    root.open_note(id(name), true, window, cx);
                    let editor = root.active_tab_item().unwrap().note().unwrap().editor.clone().unwrap();
                    editor.update(cx, |editor, cx| { editor.reveal_line(8192); cx.notify(); });
                }).unwrap();
                Timer::after(Duration::from_millis(500)).await;
                let mut times = Vec::new();
                let mut work = Vec::new();
                let start = Instant::now();
                while start.elapsed() < Duration::from_secs(30) {
                    let before = handle.update(cx, |root, _, cx| root.active_tab_item().unwrap().note().unwrap().editor.as_ref().unwrap().read(cx).layout_measurement_count()).unwrap();
                    let dispatch = Instant::now();
                    handle.update(cx, |root, window, cx| {
                        let editor = root.active_tab_item().unwrap().note().unwrap().editor.clone().unwrap();
                        editor.update(cx, |editor, cx| {
                            let length = editor.text().len();
                            editor.replace_text_in_range(None, "x", window, cx);
                            assert_eq!(editor.text().len(), length + 1);
                            assert_eq!(editor.last_highlighted_lines(), 1);
                        });
                    }).unwrap();
                    times.push(dispatch.elapsed().as_secs_f64() * 1000.0);
                    Timer::after(Duration::from_millis(100)).await;
                    let measured = handle.update(cx, |root, _, cx| root.active_tab_item().unwrap().note().unwrap().editor.as_ref().unwrap().read(cx).layout_measurement_count()).unwrap();
                    work.push(measured - before);
                }
                times.sort_by(f64::total_cmp);
                work.sort_unstable();
                let p95 = times.len() * 95 / 100;
                assert!(work[work.len()/2] > 0, "visible frames are measured");
                assert!(work[p95] <= 4, "unchanged lines reuse wrapping");
                println!("{name}: {} inputs, dispatch median {:.3} ms p95 {:.3} ms max {:.3} ms; layout-line work median {} p95 {}", times.len(), times[times.len()/2], times[p95], times[times.len()-1], work[work.len()/2], work[p95]);
                records.push(serde_json::json!({"mode": if name == "Source.md" {"source"} else {"live_preview"}, "inputs":times.len(), "seconds":start.elapsed().as_secs_f64(), "dispatch_median_ms":times[times.len()/2], "dispatch_p95_ms":times[p95], "dispatch_max_ms":times[times.len()-1], "layout_line_work_median":work[work.len()/2], "layout_line_work_p95":work[p95]}));
                handle.update(cx, |root, window, cx| root.save_active_note(&Save, window, cx)).unwrap();
            }
            let report = serde_json::json!({"profile": if cfg!(debug_assertions) {"debug"} else {"release"}, "source_bytes":source.len(), "scope":"input dispatch and layout reuse; excludes frame presentation", "measurements":records});
            atomic_write(&fixture.join("measurements.json"), &serde_json::to_string_pretty(&report).unwrap()).unwrap();
            println!("Native editor typing and layout checks passed");
            cx.update(|cx| cx.quit()).unwrap();
        }).detach();
    });
}
