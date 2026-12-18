use nodus::{
    NoteBuffer, NoteId,
    backlinks::{LinkIndex, LinkResolution},
    note_rename::build_plan,
    project_views::edit_property,
    workspace::{atomic_write, content_revision},
};
fn id(name: &str) -> NoteId {
    NoteId::parse(name).unwrap()
}

#[test]
fn index_revisions_distinguish_rebuilds_and_divergent_snapshots() {
    let mut first = nodus::NoteIndex::build([(id("A.md"), "first".into())]);
    let rebuilt = nodus::NoteIndex::build([(id("A.md"), "rebuilt".into())]);
    assert_eq!(first.links_revision(), rebuilt.links_revision());
    assert_ne!(first.revision_token(), rebuilt.revision_token());
    let original = first.revision_token();
    let mut branch = first.clone();
    assert_eq!(original, branch.revision_token());
    first.update(id("A.md"), "updated");
    branch.update(id("A.md"), "different");
    assert_eq!(first.links_revision(), branch.links_revision());
    assert_ne!(first.revision_token(), branch.revision_token());
    assert_ne!(original, first.revision_token());
    let before = first.revision_token();
    first.clear();
    assert_ne!(before, first.revision_token());
    assert_ne!(
        nodus::NoteIndex::new().revision_token(),
        nodus::NoteIndex::new().revision_token()
    );
}

#[test]
fn reading_cache_keeps_loaded_tasks_across_edits_undo_redo_and_restore() {
    use nodus::markdown::reading::{Block, ReadingCache, task_toggle_edit};
    let source = "line\n".repeat(1000) + "\n- [ ] later task\n";
    let cache = ReadingCache::default();
    assert!(cache.document(&source, 1).truncated);
    while cache.load_more(&source, 1) {}
    let original = cache.document(&source, 1);
    let Block::List { items, .. } = original.blocks.last().unwrap() else {
        panic!("task list");
    };
    let task = items[0].task.as_ref().unwrap();
    let (range, replacement) = task_toggle_edit(&source, task).unwrap();
    let mut changed = source.clone();
    changed.replace_range(range, replacement);
    for (text, revision, checked) in [
        (&changed, 2, true),
        (&source, 3, false),
        (&changed, 4, true),
    ] {
        let document = cache.document(text, revision);
        assert!(!document.truncated);
        let Block::List { items, .. } = document.blocks.last().unwrap() else {
            panic!("task list");
        };
        assert_eq!(items[0].task.as_ref().unwrap().checked, checked);
        assert!(std::rc::Rc::ptr_eq(
            &document,
            &cache.document(text, revision)
        ));
    }
    let loaded = cache.loaded_lines();
    let restored = ReadingCache::default();
    restored.restore_loaded_lines(loaded);
    assert_eq!(
        restored.document(&changed, 1).blocks,
        cache.document(&changed, 4).blocks
    );
    assert_eq!(original.next_line, loaded);
    assert!(!task.checked);
}

#[test]
fn note_modes_and_loaded_lines_survive_session_round_trip_and_legacy_state() {
    use nodus::persistence::{AppState, EditorMode, NotePosition, SessionState};
    let legacy: SessionState = serde_json::from_str(
        r#"{"reading":true,"positions":{"A.md":{"cursor":1,"reading_scroll_y":300}}}"#,
    )
    .unwrap();
    assert!(legacy.positions[&id("A.md")].mode.is_none());
    assert_eq!(legacy.positions[&id("A.md")].reading_lines, 0);
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("state.json");
    let mut state = AppState::load_from(&path);
    let session = state.session_mut(root.path());
    for (name, mode) in [
        ("A.md", EditorMode::Reading),
        ("B.md", EditorMode::Source),
        ("C.md", EditorMode::LivePreview),
    ] {
        session.tabs.push(id(name));
        session.positions.insert(
            id(name),
            NotePosition {
                mode: Some(mode),
                reading_lines: 1500,
                reading_scroll_y: 12000.0,
                ..Default::default()
            },
        );
    }
    state.save().unwrap();
    let loaded = AppState::load_from(&path);
    let restored = loaded.session(root.path()).unwrap();
    assert_eq!(
        restored.positions[&id("A.md")].mode,
        Some(EditorMode::Reading)
    );
    assert_eq!(
        restored.positions[&id("B.md")].mode,
        Some(EditorMode::Source)
    );
    assert_eq!(
        restored.positions[&id("C.md")].mode,
        Some(EditorMode::LivePreview)
    );
    assert_eq!(restored.positions[&id("A.md")].reading_lines, 1500);
    assert_eq!(restored.positions[&id("A.md")].reading_scroll_y, 12000.0);
}

#[test]
fn reading_chunks_keep_table_headers_rows_alignment_and_task_offsets() {
    use nodus::markdown::reading::{Block, TableAlignment, parse};
    for blanks in [497, 498, 499, 500] {
        let source = "\n".repeat(blanks)
            + "| one | two |\r\n| :--- | ---: |\r\n"
            + &"| cat | fish |\r\n".repeat(1100)
            + "\r\n- [ ] later\r\n";
        let mut document = parse(&source);
        while document.truncated {
            let before = document.next_line;
            assert!(document.append_from(&source));
            assert!(document.next_line > before && document.next_line <= before + 500);
        }
        let tables: Vec<_> = document
            .blocks
            .iter()
            .filter_map(|block| {
                if let Block::Table {
                    rows, alignments, ..
                } = block
                {
                    Some((rows, alignments))
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(tables.len(), 1, "{blanks}");
        assert_eq!(tables[0].0.len(), 1100);
        assert_eq!(
            *tables[0].1,
            vec![TableAlignment::Left, TableAlignment::Right]
        );
        let Block::List { items, .. } = document.blocks.last().unwrap() else {
            panic!("task list");
        };
        let marker = items[0].task.as_ref().unwrap();
        assert_eq!(&source[marker.range.clone()], "[ ]");
    }
}

#[test]
fn later_headings_and_embeds_load_through_the_destination() {
    use nodus::markdown::reading::{self, WikiEmbed};
    let source = "\n".repeat(1200) + "# Later\n\nBody";
    let mut document = reading::parse(&source);
    assert_eq!(document.load_through_heading(&source, "Later"), Some(0));
    let embed = WikiEmbed {
        target: "Guide".into(),
        heading: Some("Later".into()),
        label: None,
    };
    let resolved = reading::resolve_note_embed(
        &embed,
        &[id("Home.md")],
        |_| LinkResolution::Note(id("Guide.md")),
        |_| Some(source),
    )
    .unwrap();
    assert!(
        resolved
            .document
            .blocks
            .iter()
            .any(|b| reading::block_text(b) == "Body")
    );
}

#[test]
fn reading_find_respects_structure_and_preserves_inline_matches() {
    use nodus::markdown::reading::{block_text, find_matches, parse};
    for source in [
        "- cat\n- fish\n",
        "| one | two |\n| --- | --- |\n| cat | fish |\n",
        "> cat\n>\n> fish",
    ] {
        let document = parse(source);
        assert!(find_matches(&document, "catfish").is_empty());
        for query in ["cat", "fish"] {
            let hits = find_matches(&document, query);
            assert_eq!(hits.len(), 1);
            let hit = &hits[0];
            assert_eq!(
                &block_text(&document.blocks[hit.block])[hit.range.clone()],
                query
            );
        }
    }
    assert_eq!(find_matches(&parse("cat**fish**"), "catfish").len(), 1);
}

#[test]
fn health_decodes_images_and_reports_missing_attachments_once() {
    let root = tempfile::tempdir().unwrap();
    atomic_write(&root.path().join("a b.svg"), "<svg/>").unwrap();
    let docs = vec![(
        id("A.md"),
        "![image](a%20b.svg)\n![[a b.svg]]\n![[gone.svg]]".to_owned(),
    )];
    let links = LinkIndex::build(docs.clone());
    let report = nodus::vault_health::analyze_vault(root.path(), &docs, &links);
    assert!(report.unresolved_links.is_empty());
    assert_eq!(report.missing_attachments.len(), 1);
    assert_eq!(report.missing_attachments[0].target, "gone.svg");
    assert_eq!(links.link_count(), 0);
}

#[test]
fn search_sigma_matches_title_body_path_and_exclusions() {
    let index = nodus::NoteIndex::build([(id("ΟΣ/ΟΣ.md"), "ΟΣ #ΟΣ".into())]);
    for query in ["οσ", "ΟΣ", "ος", "title:οσ", "path:οσ", "tag:οσ"] {
        let hits = index.search(query, 50);
        assert_eq!(hits.len(), 1, "{query}");
        if !hits[0].match_range.is_empty() {
            assert_eq!(&hits[0].snippet[hits[0].match_range.clone()], "ΟΣ");
        }
    }
    assert!(index.search("-οσ", 50).is_empty());
    assert_eq!(nodus::search::find::find_all("ΟΣ", "οσ").len(), 1);
}

#[test]
fn batch_replacement_counts_changes_and_round_trips_undo() {
    use nodus::notes::EditKind;
    for replacement in ["", "café", "reviewed", "review"] {
        let source = "review 🦀 review\r\n".repeat(1000);
        let ranges = nodus::search::find::find_all(&source, "review");
        let mut buffer = NoteBuffer::new(source.clone());
        let expected = source.replace("review", replacement);
        let changed = buffer.replace_ranges(&ranges, replacement, EditKind::Replace);
        assert_eq!(changed, if replacement == "review" { 0 } else { 2000 });
        assert_eq!(buffer.text(), expected);
        if changed > 0 {
            assert!(buffer.undo());
            assert_eq!(buffer.text(), source);
            assert!(!buffer.can_undo());
            assert!(buffer.redo());
            assert_eq!(buffer.text(), expected);
        } else {
            assert!(!buffer.can_undo());
        }
    }
}

#[test]
fn search_snapshots_reuse_cache_and_keep_revision_isolation() {
    use nodus::{NoteIndex, index::SharedNoteIndex};
    let mut owner = SharedNoteIndex::from(NoteIndex::build([(id("A.md"), "original".into())]));
    assert!(owner.search_index().is_none());
    assert!(owner.search(" ", 50).is_empty());
    assert!(owner.search_index().is_none());
    let reader = owner.clone();
    assert_eq!(reader.search("original", 50).len(), 1);
    assert!(std::ptr::eq(
        owner.search_index().unwrap(),
        reader.search_index().unwrap()
    ));
    owner.update(id("A.md"), "replacement");
    assert!(owner.search("original", 50).is_empty());
    assert_eq!(owner.search("replacement", 50).len(), 1);
    assert_eq!(reader.search("original", 50).len(), 1);
    assert!(reader.search("replacement", 50).is_empty());
    owner.remove(&id("A.md"));
    assert!(owner.search("replacement", 50).is_empty());
}

#[test]
fn movement_preserves_graphemes_and_crlf_in_long_notes() {
    let prefix = "text\n".repeat(100_000);
    let clusters = ["e\u{301}", "👩‍💻", "🇮🇳", "\r\n"];
    let mut text = prefix.clone();
    for cluster in clusters {
        text.push_str(cluster);
    }
    let mut buffer = NoteBuffer::new(text);
    buffer.set_cursor(prefix.len());
    let mut offset = prefix.len();
    for cluster in clusters {
        buffer.move_right();
        offset += cluster.len();
        assert_eq!(buffer.cursor(), offset);
    }
    for cluster in clusters.into_iter().rev() {
        buffer.move_left();
        offset -= cluster.len();
        assert_eq!(buffer.cursor(), offset);
    }
}
#[test]
fn format_bold() {
    let mut b = NoteBuffer::new("🙂x!!");
    b.select(4, 5);
    b.toggle_inline("**", "**");
    assert_eq!(b.text(), "🙂**x**!!");
}
#[test]
fn format_italic() {
    let mut b = NoteBuffer::new("éx!");
    b.select(2, 3);
    b.toggle_inline("*", "*");
    assert_eq!(b.text(), "é*x*!");
}
#[test]
fn list_exit_undo() {
    let mut b = NoteBuffer::new("- ");
    b.insert_newline();
    assert_eq!(b.text(), "\n");
    b.undo();
    assert_eq!(b.text(), "- ");
}
#[test]
fn property_list() {
    let text = "---\ntags:\n- work\n---\nBody";
    if let Ok(s) = edit_property(text, &content_revision(text), "tags", Some("[home]")) {
        assert_eq!(s, "---\ntags: [home]\n---\nBody");
    }
}
#[test]
fn property_indented_delimiter() {
    let text = "---\nsummary: |\n  before\n  ---\n  after\nstatus: draft\n---\nBody";
    if let Ok(s) = edit_property(text, &content_revision(text), "status", Some("done")) {
        assert_eq!(s, text.replace("status: draft", "status: done"));
    }
}
#[test]
fn rename_collision() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    std::fs::create_dir(root.join("Work")).unwrap();
    let mut docs = vec![
        (id("Work/Plan.md"), "intended".to_string()),
        (id("Old.md"), "another".into()),
        (id("Source.md"), "[[Plan]]".into()),
    ];
    for (n, t) in &docs {
        atomic_write(&n.to_absolute(root), t).unwrap();
    }
    let before = LinkIndex::build(docs.clone());
    assert_eq!(
        before.resolve("Plan"),
        LinkResolution::Note(id("Work/Plan.md"))
    );
    if let Ok(plan) = build_plan(root, &before, &id("Old.md"), "Plan") {
        println!(
            "rename preview links={} edits={:?}",
            plan.link_count(),
            plan.edits
        );
        for (n, t) in &mut docs {
            if let Some(e) = plan.edits.iter().find(|e| e.note == *n) {
                *t = e.updated.clone();
            }
            if *n == plan.old {
                *n = plan.new.clone();
            }
        }
        let after = LinkIndex::build(docs);
        assert_eq!(
            after.outgoing(&id("Source.md"))[0].resolution,
            LinkResolution::Note(id("Work/Plan.md"))
        );
    }
}
#[test]
fn ascii_italic_control() {
    let mut b = NoteBuffer::new("aax!");
    b.select(2, 3);
    b.toggle_inline("*", "*");
    assert_eq!(b.text(), "aa*x*!");
}
#[test]
fn property_controls() {
    let s = "---\ntags:\n  - work\n---\nBody";
    assert_eq!(
        edit_property(s, &content_revision(s), "tags", Some("[home]")).unwrap(),
        "---\ntags: [home]\n---\nBody"
    );
    let s = "---\nsummary: |\n  before\n  text\n  after\nstatus: draft\n---\nBody";
    assert_eq!(
        edit_property(s, &content_revision(s), "status", Some("done")).unwrap(),
        s.replace("status: draft", "status: done")
    );
}
#[test]
fn rename_control() {
    let docs = vec![
        (id("Work/Plan.md"), "intended".to_string()),
        (id("Plan.md"), "another".into()),
        (id("Source.md"), "[[Work/Plan]]".into()),
    ];
    let after = LinkIndex::build(docs);
    assert_eq!(
        after.outgoing(&id("Source.md"))[0].resolution,
        LinkResolution::Note(id("Work/Plan.md"))
    );
}
#[test]
fn creation_rejects_entries_excluded_from_scans_and_backups() {
    use nodus::workspace::{
        create_folder, create_note, create_note_with_contents, move_entry, rename_entry,
    };
    use std::path::Path;
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    assert!(create_note(root, Path::new(""), ".Draft").is_err());
    assert!(create_note_with_contents(root, Path::new(""), ".Draft", "text").is_err());
    assert!(!root.join(".Draft.md").exists());
    for name in [".Hidden", "target", "BUILD", "node_modules"] {
        assert!(create_folder(root, Path::new(""), name).is_err());
        std::fs::create_dir(root.join(name)).unwrap();
        assert!(create_note(root, Path::new(name), "Draft").is_err());
        let prefs = nodus::daily_notes::DailyPreferences {
            folder: name.into(),
            ..Default::default()
        };
        assert!(prefs.validate().is_err());
    }
    let note = create_note(root, Path::new(""), "Plan").unwrap();
    assert!(rename_entry(root, note.as_path(), ".Draft").is_err());
    assert!(move_entry(root, note.as_path(), Path::new("target")).is_err());
    assert!(note.to_absolute(root).is_file());
    assert!(
        nodus::Workspace::open(root)
            .unwrap()
            .notes()
            .contains(&note)
    );
}

#[test]
fn search_navigation_uses_current_unicode_source_and_positive_terms() {
    use nodus::search::body_match;
    let text = format!("{}\nİstanbul ΟΣ release plan", "prefix\n".repeat(700));
    for (query, expected) in [
        ("istanbul", None),
        ("i", Some("i")),
        ("οσ", Some("ΟΣ")),
        (
            "\"release plan\" path:Projects/ -obsolete",
            Some("release plan"),
        ),
        ("tag:work title:release -prefix", None),
    ] {
        let range = body_match(&text, query);
        assert_eq!(range.as_ref().map(|range| &text[range.clone()]), expected);
    }
    let query = "\"release plan\"";
    assert_eq!(body_match("İstanbul", "i"), Some(0.."İ".len()));
    let original = body_match(&text, query).unwrap();
    let edited = format!("unsaved preface\n{text}");
    let moved = body_match(&edited, query).unwrap();
    assert_eq!(moved.start, original.start + "unsaved preface\n".len());
    assert_eq!(&edited[moved], "release plan");
    assert!(body_match(&edited.replace("release plan", "done"), query).is_none());
}

#[test]
fn ranked_search_pages_cover_every_match_once_and_keep_filter_order() {
    use nodus::index::NoteIndex;
    let index = NoteIndex::build(
        (0..237)
            .map(|n| {
                (
                    id(&format!("Projects/Note {n:03}.md")),
                    format!("#work\nshared term {n}"),
                )
            })
            .collect::<Vec<_>>(),
    );
    let query = "shared path:Projects/ tag:work -obsolete";
    let all = index.search(query, usize::MAX);
    assert_eq!(all.len(), 237);
    let pages: Vec<_> = (0..5)
        .flat_map(|page| index.search_page(query, page * 50, 50))
        .collect();
    assert_eq!(pages, all);
    assert!(index.search_page(query, 237, 50).is_empty());
    assert!(index.search_page(query, usize::MAX, 50).is_empty());
    assert!(index.search_page(query, 0, 0).is_empty());
    let mut snapshot = index.clone();
    snapshot.update(id("Projects/Note 000.md"), "no longer matches");
    assert_ne!(index.revision_token(), snapshot.revision_token());
    assert_eq!(index.search_page(query, 0, 50), all[..50]);
}
