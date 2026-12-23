use nodus::{
    NoteBuffer, NoteId,
    workspace::{create_note_with_contents, read_note},
};

#[test]
fn extracting_unicode_text_preserves_the_source_and_undo_keeps_the_new_note() {
    let workspace = tempfile::tempdir().unwrap();
    let parent = workspace.path().join("Projects");
    std::fs::create_dir(&parent).unwrap();
    let source = "---\ncustom: {keep: verbatim}\n---\n\nBefore\n\nA café 🙂 with ![image](photo.png).\n\nAfter\n";
    let mut buffer = NoteBuffer::new(source);
    let start = source.find("A café").unwrap();
    let end = source.find("\n\nAfter").unwrap();
    buffer.select(start, end);
    let revision = buffer.revision();
    let note = create_note_with_contents(
        workspace.path(),
        std::path::Path::new("Projects"),
        "Excerpt",
        buffer.selected_text(),
    )
    .unwrap();
    assert_eq!(note, NoteId::parse("Projects/Excerpt.md").unwrap());
    let selected = read_note(&note.to_absolute(workspace.path())).unwrap();
    assert_eq!(selected, "A café 🙂 with ![image](photo.png).");
    assert!(buffer.replace_selection_if_current(revision, start..end, "[[Projects/Excerpt]]"));
    assert_eq!(
        buffer.text(),
        "---\ncustom: {keep: verbatim}\n---\n\nBefore\n\n[[Projects/Excerpt]]\n\nAfter\n"
    );
    assert!(buffer.undo());
    assert_eq!(buffer.text(), source);
    assert_eq!(
        read_note(&note.to_absolute(workspace.path())).unwrap(),
        selected
    );
    assert!(buffer.redo());
    assert!(buffer.text().contains("[[Projects/Excerpt]]"));
}

#[test]
fn delayed_edits_refuse_newer_text_and_moved_selections() {
    let mut buffer = NoteBuffer::new("one two three");
    buffer.select(4, 7);
    let revision = buffer.revision();
    buffer.select(0, 3);
    assert!(!buffer.replace_selection_if_current(revision, 4..7, "replacement"));
    buffer.insert_text("new");
    buffer.select(4, 7);
    assert!(!buffer.replace_selection_if_current(revision, 4..7, "replacement"));
    assert_eq!(buffer.text(), "new two three");
    buffer.mark_saved();
    assert!(!buffer.is_dirty());
}

#[test]
fn failed_creation_leaves_the_source_available() {
    let workspace = tempfile::tempdir().unwrap();
    let mut buffer = NoteBuffer::new("keep this paragraph");
    buffer.select_all();
    assert!(
        create_note_with_contents(
            workspace.path(),
            std::path::Path::new("missing"),
            "New note",
            buffer.selected_text()
        )
        .is_err()
    );
    assert_eq!(buffer.selected_text(), "keep this paragraph");
    assert!(!buffer.is_dirty());
}

#[test]
fn reading_positions_map_to_source_through_frontmatter_and_appended_chunks() {
    let source = format!(
        "\u{feff}---\r\ncustom: keep\r\n---\r\n\r\n# Heading\r\n\r\nFirst paragraph.\r\n\r\n{}\r\n# Later\r\n\r\nLast paragraph.\r\n",
        "Another paragraph.\r\n\r\n".repeat(300)
    );
    let cache = nodus::markdown::reading::ReadingCache::default();
    let target = source.find("Last paragraph.").unwrap();
    let block = cache.block_for_offset(&source, 1, target);
    let document = cache.document(&source, 1);
    assert_eq!(document.blocks.len(), document.source_offsets.len());
    assert_eq!(
        document.source_offsets[0],
        source.find("# Heading").unwrap()
    );
    assert_eq!(document.source_offsets[block], target);
    assert!(!document.truncated);
    assert_eq!(
        cache.block_for_offset(&source, 1, source.find("First paragraph.").unwrap() + 3),
        1
    );
}
