use nodus::markdown::{
    highlight_line,
    live_preview::LineProjection,
    reading::{Block, TaskMarker, parse, task_toggle_edit},
};
use nodus::notes::{EditKind, NoteBuffer};

fn first_task(blocks: &[Block]) -> TaskMarker {
    for block in blocks {
        match block {
            Block::Callout { blocks, .. } | Block::Quote(blocks) => return first_task(blocks),
            Block::List { items, .. } => {
                for item in items {
                    if let Some(marker) = &item.task {
                        return marker.clone();
                    }
                }
            }
            _ => {}
        }
    }
    panic!("fixture task was not parsed")
}

#[test]
fn live_edits_callout_tasks_and_math_share_the_original_markdown_buffer() {
    let source = "# **Café**\n\n> [!tip]- Work\n> - [ ] café task\n\n$$\\frac{1}{2}$$\n";
    let document = parse(source);
    let marker = first_task(&document.blocks);
    assert_eq!(&source[marker.range.clone()], "[ ]");
    assert!(
        document
            .blocks
            .iter()
            .any(|block| matches!(block, Block::Math(value) if value == "\\frac{1}{2}"))
    );

    let line = "# **Café**";
    let projected = LineProjection::new(line, &highlight_line(line), false);
    assert_eq!(projected.text, "Café");
    let offset = projected.display_to_source(0);
    let mut buffer = NoteBuffer::new(source);
    buffer.replace_range(offset..offset, "Edited ", EditKind::Insert);
    assert_eq!(
        buffer.text(),
        "# **Edited Café**\n\n> [!tip]- Work\n> - [ ] café task\n\n$$\\frac{1}{2}$$\n"
    );
    assert!(task_toggle_edit(buffer.text(), &marker).is_none());

    let current = parse(buffer.text());
    let marker = first_task(&current.blocks);
    let (range, text) = task_toggle_edit(buffer.text(), &marker).unwrap();
    buffer.replace_range(range, text, EditKind::Format);
    assert!(buffer.text().contains("> - [x] café task"));
    assert!(buffer.undo());
    assert!(buffer.text().contains("> - [ ] café task"));
    assert!(buffer.undo());
    assert_eq!(buffer.text(), source);
}
