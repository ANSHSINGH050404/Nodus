//! Source ranges that must not contribute links or inline tags.

use pulldown_cmark::{Event, Parser, Tag, TagEnd};
use std::ops::Range;

/// Keep offsets in the original source, including BOM and frontmatter bytes.
pub(crate) fn excluded_ranges(source: &str) -> Vec<Range<usize>> {
    let mut ranges = Vec::new();
    let mut body_start = 0;
    let mut lines = source.split_inclusive('\n');
    if lines
        .next()
        .is_some_and(|line| line.trim_start_matches('\u{feff}').trim() == "---")
    {
        let mut offset = source.find('\n').map_or(source.len(), |i| i + 1);
        let mut closed_body_start = None;
        for line in lines {
            offset += line.len();
            if matches!(line.trim(), "---" | "...") {
                closed_body_start = Some(offset);
                break;
            }
        }
        if let Some(start) = closed_body_start {
            body_start = start;
            ranges.push(0..body_start);
        }
    }
    let body = &source[body_start..];
    // pulldown-cmark only emits Code/CodeBlock events for inline backticks,
    // fenced backtick/tilde blocks, or indented code (four spaces or a tab).
    // If none can occur, skip the Markdown parse entirely.
    if !body.as_bytes().contains(&b'`')
        && !body.as_bytes().contains(&b'~')
        && !body.as_bytes().contains(&b'\t')
        && !body.as_bytes().windows(4).any(|window| window == b"    ")
    {
        return ranges;
    }
    let mut code_start = None;
    for (event, range) in Parser::new(body).into_offset_iter() {
        let range = range.start + body_start..range.end + body_start;
        match event {
            Event::Start(Tag::CodeBlock(_)) => code_start = Some(range.start),
            Event::End(TagEnd::CodeBlock) => {
                if let Some(start) = code_start.take() {
                    ranges.push(start..range.end);
                }
            }
            Event::Code(_) => ranges.push(range),
            _ => {}
        }
    }
    ranges.sort_by_key(|range| range.start);
    ranges
}
