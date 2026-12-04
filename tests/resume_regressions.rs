use nodus::{
    NoteId, NoteIndex,
    persistence::SessionState,
    resume::{build_brief, extract_items},
};
fn note(path: &str) -> NoteId {
    NoteId::parse(path).unwrap()
}
#[test]
fn unsaved_links_determine_related_context() {
    let a = note("A.md");
    let b = note("B.md");
    let c = note("C.md");
    let index = NoteIndex::build([
        (a.clone(), "[[B]]".into()),
        (b.clone(), "Question: Old context?".into()),
        (c.clone(), "Question: Current context?".into()),
    ]);
    let session = SessionState {
        active: Some(a.clone()),
        tabs: vec![a.clone()],
        ..Default::default()
    };
    let brief = build_brief(&index, &session, &[(a, "[[C]]".into())]);
    assert_eq!(brief.related, vec![c]);
}
#[test]
fn other_working_tabs_contribute_connected_notes() {
    let a = note("A.md");
    let b = note("B.md");
    let c = note("C.md");
    let index = NoteIndex::build([
        (a.clone(), "Focus".into()),
        (b.clone(), "[[C]]".into()),
        (c.clone(), "Question: Related to working B?".into()),
    ]);
    let session = SessionState {
        active: Some(a.clone()),
        tabs: vec![a, b],
        ..Default::default()
    };
    assert_eq!(build_brief(&index, &session, &[]).related, vec![c]);
}
#[test]
fn completed_tasks_exclude_their_continuation_lines() {
    let items = extract_items(
        &note("A.md"),
        "# Next steps\n- [x] Complete release\n  Notify everyone\n",
    );
    assert!(
        items.is_empty(),
        "Completed task continuation was promoted to unfinished work: {items:?}"
    );
}

#[test]
fn unsaved_backlinks_can_be_added_and_removed_outside_working_tabs() {
    let a = note("A.md");
    let b = note("B.md");
    let index = NoteIndex::build([(a.clone(), "Focus".into()), (b.clone(), "[[A]]".into())]);
    let session = SessionState {
        active: Some(a.clone()),
        tabs: vec![a],
        ..Default::default()
    };
    assert!(
        build_brief(&index, &session, &[(b.clone(), "No link".into())])
            .related
            .is_empty()
    );
    let index = NoteIndex::build([
        (note("A.md"), "Focus".into()),
        (b.clone(), "No link".into()),
    ]);
    let brief = build_brief(
        &index,
        &session,
        &[(b.clone(), "[[A]]\nQuestion: New backlink?".into())],
    );
    assert_eq!(brief.related, vec![b]);
    assert_eq!(brief.items[0].text, "Question: New backlink?");
}

#[test]
fn completed_items_exclude_nested_and_lazy_content_but_keep_siblings() {
    let text = "# Next steps\n- [x] Complete release\n  Next: Nested continuation\n  - [ ] Child of completed work\n\n  Question: Completed paragraph\n- [ ] Still needed\n\n1. [X] Ordered complete\nNext: Lazy continuation\n2. [ ] Ordered pending\n";
    let items = extract_items(&note("A.md"), text);
    assert_eq!(
        items
            .iter()
            .map(|item| item.text.as_str())
            .collect::<Vec<_>>(),
        vec!["Still needed", "Ordered pending"]
    );
}

#[test]
fn shared_source_snapshot_is_stable_across_index_updates() {
    let a = note("A.md");
    let mut index = NoteIndex::build([(a.clone(), "Decision: Original".into())]);
    let sources = index.note_texts().iter().cloned().collect();
    index.update(a.clone(), "Decision: Updated");
    let brief = nodus::resume::build_from_sources(
        sources,
        &SessionState {
            active: Some(a),
            ..Default::default()
        },
    );
    assert_eq!(brief.items[0].text, "Decision: Original");
}

#[test]
fn large_code_heavy_note_keeps_evidence_bounded_and_source_lines_exact() {
    let mut text = "```md\nNext: excluded\n```\n".repeat(10_000);
    for n in 0..100 {
        text.push_str(&format!(
            "Decision: Choice {n}\nQuestion: Why {n}?\nNext: Action {n}\n"
        ));
    }
    let a = note("A.md");
    let index = NoteIndex::build([(a.clone(), text)]);
    let brief = build_brief(
        &index,
        &SessionState {
            active: Some(a),
            ..Default::default()
        },
        &[],
    );
    assert_eq!(brief.items.len(), 24);
    assert_eq!(brief.items[0].line, 30_000);
    assert!(
        !brief
            .items
            .iter()
            .any(|item| item.text.contains("excluded"))
    );
}
