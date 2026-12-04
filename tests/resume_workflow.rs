use nodus::{
    NoteId, NoteIndex,
    persistence::{AppState, SessionState, reconcile_session},
    resume::{ResumeKind, build_brief, extract_items},
};

fn note(path: &str) -> NoteId {
    NoteId::parse(path).unwrap()
}

#[test]
fn resume_uses_saved_context_and_exact_sources_without_inventing_claims() {
    let workspace = tempfile::tempdir().unwrap();
    let path = workspace.path().join("state.json");
    let plan = note("Projects/Checkout.md");
    let research = note("Research.md");
    let unrelated = note("Other.md");
    let texts = vec![
        (plan.clone(), "# Checkout\nDecision: Use hosted checkout because launch is Friday.\nQuestion: What happens on failure?\n- [ ] Compare retry flows\n[[Research]]\n".into()),
        (research.clone(), "Next: Verify retry limits\n".into()),
        (unrelated.clone(), "Decision: This belongs to another project\n".into()),
    ];
    let index = NoteIndex::build(texts.clone());
    let mut state = AppState::default();
    state.set_session(
        workspace.path(),
        SessionState {
            tabs: vec![plan.clone()],
            active: Some(plan.clone()),
            ..Default::default()
        },
    );
    state.save_to(&path).unwrap();
    let loaded = AppState::load_from(&path);
    assert!(
        loaded
            .session(workspace.path().join("other-workspace"))
            .is_none()
    );
    let brief = build_brief(&index, loaded.session(workspace.path()).unwrap(), &texts);
    assert_eq!(brief.focus, Some(plan.clone()));
    assert_eq!(brief.context, vec![plan.clone()]);
    assert_eq!(brief.related, vec![research.clone()]);
    assert_eq!(
        brief
            .items
            .iter()
            .map(|item| (item.kind, item.line, item.text.as_str()))
            .collect::<Vec<_>>(),
        vec![
            (
                ResumeKind::Decision,
                1,
                "Decision: Use hosted checkout because launch is Friday."
            ),
            (
                ResumeKind::Question,
                2,
                "Question: What happens on failure?"
            ),
            (ResumeKind::Task, 3, "Compare retry flows"),
            (ResumeKind::Task, 0, "Next: Verify retry limits"),
        ]
    );
    for item in &brief.items {
        let source = &texts.iter().find(|(id, _)| id == &item.note).unwrap().1;
        assert!(source.lines().nth(item.line).unwrap().contains(&item.text));
    }
}

#[test]
fn extraction_excludes_metadata_code_html_quotes_and_completed_tasks_with_crlf() {
    let source = "---\r\nQuestion: metadata\r\n---\r\n# Decisions\r\n- Use local storage because privacy matters.\r\n- [x] Finished\r\n```md\r\nDecision: fake\r\n```\r\n    Decision: indented code\r\n\r\n<!--\r\nQuestion: hidden\r\n-->\r\n> Decision: quoted\r\n# Open questions\r\n- Où reprendre?\r\n# Other\r\n#tag\r\nAn ordinary sentence?\r\n- [ ] Test Unicode ✓\r\n";
    let items = extract_items(&note("Plan.md"), source);
    assert_eq!(
        items
            .iter()
            .map(|item| (item.kind, item.line, item.text.as_str()))
            .collect::<Vec<_>>(),
        vec![
            (
                ResumeKind::Decision,
                4,
                "Use local storage because privacy matters."
            ),
            (ResumeKind::Question, 16, "Où reprendre?"),
            (ResumeKind::Task, 20, "Test Unicode ✓"),
        ]
    );
}

#[test]
fn deleted_notes_and_duplicate_links_do_not_pollute_context() {
    let a = note("A.md");
    let b = note("B.md");
    let texts = vec![
        (a.clone(), "[[B]] [[B]]\nQuestion: why?".into()),
        (b.clone(), "[[A]]".into()),
    ];
    let index = NoteIndex::build(texts.clone());
    let mut session = SessionState {
        active: Some(note("Deleted.md")),
        tabs: vec![a.clone(), note("Deleted.md")],
        ..Default::default()
    };
    reconcile_session(&mut session, &[a.clone(), b.clone()]);
    let brief = build_brief(&index, &session, &texts);
    assert_eq!(brief.focus, Some(a));
    assert_eq!(brief.related, vec![b]);
    assert_eq!(
        build_brief(&index, &SessionState::default(), &texts)
            .items
            .len(),
        0
    );
}

#[test]
fn legacy_state_and_large_context_are_bounded() {
    let session: SessionState =
        serde_json::from_str(r#"{"tabs":["A.md"],"active":"A.md"}"#).unwrap();
    let text = (0..100)
        .map(|n| format!("- [ ] Task {n}\n"))
        .collect::<String>();
    let texts = vec![(note("A.md"), text)];
    let index = NoteIndex::build(texts.clone());
    let brief = build_brief(&index, &session, &texts);
    assert_eq!(brief.items.len(), 8);
    assert_eq!(brief.items[7].text, "Task 7");
}

#[test]
fn ordered_tasks_and_lazy_quotes_follow_markdown_structure() {
    let text = "1. [ ] Compare retries\n2. [x] Already done\n\n> Quoted paragraph\nDecision: quoted choice\n\n# Next steps\n1. [x] Finished work\n2. [ ] Check failures\n\n# Decisions\n> quoted\nDecision: another quote\n\nDecision: Real choice because it works\n";
    let items = extract_items(&note("A.md"), text);
    assert_eq!(
        items
            .iter()
            .map(|item| item.text.as_str())
            .collect::<Vec<_>>(),
        vec![
            "Compare retries",
            "Check failures",
            "Decision: Real choice because it works"
        ]
    );
    assert_eq!(
        items.iter().map(|item| item.line).collect::<Vec<_>>(),
        vec![0, 8, 14]
    );
}

#[test]
fn unsaved_buffers_replace_indexed_text_and_closed_notes_use_index() {
    let a = note("A.md");
    let b = note("B.md");
    let index = NoteIndex::build([
        (a.clone(), "- [ ] Stale task\n[[B]]".into()),
        (b.clone(), "Question: Linked research?".into()),
    ]);
    let session = SessionState {
        active: Some(a.clone()),
        tabs: vec![a.clone()],
        ..Default::default()
    };
    let brief = build_brief(
        &index,
        &session,
        &[(
            a,
            "- [x] Stale task\n\nDecision: Unsaved choice\n[[B]]".into(),
        )],
    );
    assert_eq!(
        brief
            .items
            .iter()
            .map(|item| item.text.as_str())
            .collect::<Vec<_>>(),
        vec!["Decision: Unsaved choice", "Question: Linked research?"]
    );
    assert_eq!(brief.related, vec![b]);
}
