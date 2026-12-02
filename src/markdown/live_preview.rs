//! Source-preserving line projections for cursor-aware Markdown editing.

use super::{HighlightedLine, Role, Span, extract_wikilinks};
use std::ops::Range;

#[derive(Clone, Debug)]
pub struct LineProjection {
    pub text: String,
    pub highlighted: HighlightedLine,
    segments: Vec<(Range<usize>, Range<usize>)>,
}

impl LineProjection {
    pub fn new(source: &str, highlighted: &HighlightedLine, reveal: bool) -> Self {
        let mut hidden = vec![false; source.len()];
        if !reveal
            && !source.contains('\\')
            && highlighted
                .spans
                .iter()
                .any(|s| s.style.role != Role::Muted)
        {
            for span in &highlighted.spans {
                if span.style.role == Role::Muted
                    && source.is_char_boundary(span.range.start)
                    && source.is_char_boundary(span.range.end)
                {
                    let token = &source[span.range.clone()];
                    hidden[span.range.clone()].fill(true);
                    if span.range.start == 0
                        && token.starts_with('#')
                        && source.as_bytes().get(span.range.end) == Some(&b' ')
                    {
                        hidden[span.range.end] = true;
                    }
                }
            }
            // Muted spans can merge a list prefix with its inline delimiters.
            // Restore only the structural source prefix, not that whole span.
            hidden[..structural_prefix_end(source)].fill(false);
            for link in extract_wikilinks(source) {
                if link.heading.is_some() && link.label.is_none() {
                    if let Some(hash) = source[link.range.clone()].find('#') {
                        hidden[link.range.start + hash] = false;
                    }
                }
                if link.label.is_some() && !link.embed {
                    if let Some(pipe) = source[link.range.clone()].find('|') {
                        hidden[link.range.start..link.range.start + pipe + 1].fill(true);
                    }
                }
            }
        }
        let mut text = String::new();
        let mut segments = Vec::new();
        let mut spans = Vec::new();
        for span in &highlighted.spans {
            let mut run = None;
            for (relative, ch) in source[span.range.clone()].char_indices() {
                let byte = span.range.start + relative;
                if hidden[byte] {
                    if let Some(start) = run.take() {
                        let display_start = text.len();
                        text.push_str(&source[start..byte]);
                        segments.push((start..byte, display_start..text.len()));
                        spans.push(Span {
                            range: display_start..text.len(),
                            style: span.style,
                        });
                    }
                } else if run.is_none() {
                    run = Some(byte);
                }
                if byte + ch.len_utf8() == span.range.end {
                    if let Some(start) = run.take() {
                        let display_start = text.len();
                        text.push_str(&source[start..span.range.end]);
                        segments.push((start..span.range.end, display_start..text.len()));
                        spans.push(Span {
                            range: display_start..text.len(),
                            style: span.style,
                        });
                    }
                }
            }
        }
        Self {
            text,
            highlighted: HighlightedLine {
                spans,
                base: highlighted.base,
            },
            segments,
        }
    }

    pub fn source_to_display(&self, byte: usize) -> usize {
        for (source, display) in &self.segments {
            if byte < source.start {
                return display.start;
            }
            if byte <= source.end {
                return display.start + byte - source.start;
            }
        }
        self.text.len()
    }

    pub fn display_to_source(&self, byte: usize) -> usize {
        for (source, display) in &self.segments {
            if byte < display.end {
                return source.start + byte.saturating_sub(display.start);
            }
        }
        self.segments.last().map_or(0, |(source, _)| source.end)
    }
}

fn structural_prefix_end(source: &str) -> usize {
    let bytes = source.as_bytes();
    let mut index = 0;
    while matches!(bytes.get(index), Some(b' ' | b'\t')) {
        index += 1;
    }
    while bytes.get(index) == Some(&b'>') {
        index += 1;
        while matches!(bytes.get(index), Some(b' ' | b'\t')) {
            index += 1;
        }
    }
    let marker_start = index;
    if matches!(bytes.get(index), Some(b'-' | b'+' | b'*')) {
        index += 1;
    } else {
        while bytes.get(index).is_some_and(u8::is_ascii_digit) {
            index += 1;
        }
        if index > marker_start && matches!(bytes.get(index), Some(b'.' | b')')) {
            index += 1;
        } else {
            return marker_start;
        }
    }
    if !matches!(bytes.get(index), Some(b' ' | b'\t')) {
        return marker_start;
    }
    while matches!(bytes.get(index), Some(b' ' | b'\t')) {
        index += 1;
    }
    index
}

pub fn reveal_line(line: Range<usize>, selection: Range<usize>, cursor: usize) -> bool {
    (cursor >= line.start && cursor <= line.end)
        || (selection.start < selection.end
            && selection.start <= line.end
            && selection.end > line.start)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markdown::highlight_line;

    fn project(text: &str, reveal: bool) -> LineProjection {
        LineProjection::new(text, &highlight_line(text), reveal)
    }

    #[test]
    fn inactive_syntax_is_hidden_and_active_line_is_exact_source() {
        let source = "# **Hello** [world](https://example.test)";
        assert_eq!(project(source, false).text, "Hello world");
        assert_eq!(project(source, true).text, source);
        assert_eq!(project("- **Task**", false).text, "- Task");
        assert_eq!(project("* **Task**", false).text, "* Task");
        assert_eq!(
            project("  - **Nested** and *italic*", false).text,
            "  - Nested and italic"
        );
        assert_eq!(
            project("12. **Ordered** and `code`", false).text,
            "12. Ordered and code"
        );
        assert_eq!(project("- [x] **Done**", false).text, "- [x] Done");
        assert_eq!(project("> **Quote**", false).text, "> Quote");
        assert_eq!(project("`code`", false).text, "code");
    }

    #[test]
    fn unicode_mapping_and_wikilink_aliases_keep_source_boundaries() {
        let source = "**Café 🦀**";
        let projected = project(source, false);
        assert_eq!(projected.text, "Café 🦀");
        for (byte, _) in projected.text.char_indices() {
            let original = projected.display_to_source(byte);
            assert!(source.is_char_boundary(original));
            assert_eq!(projected.source_to_display(original), byte);
        }
        assert_eq!(
            projected.display_to_source(projected.text.len()),
            source.len() - 2
        );
        assert_eq!(project("[[Target|Shown label]]", false).text, "Shown label");
        assert_eq!(project("[[Target#Heading]]", false).text, "Target#Heading");
    }

    #[test]
    fn escapes_fences_metadata_and_selected_lines_stay_editable() {
        assert_eq!(project(r"\**literal**", false).text, r"\**literal**");
        assert_eq!(project("```rust", false).text, "```rust");
        assert!(reveal_line(10..20, 0..0, 15));
        assert!(reveal_line(10..20, 5..12, 5));
        assert!(!reveal_line(10..20, 0..0, 25));
        let source = "**selected**";
        let active = reveal_line(10..10 + source.len(), 5..14, 5);
        assert_eq!(project(source, active).text, source);
    }

    #[test]
    fn projected_click_edits_original_unicode_source_and_undo_restores_markers() {
        use crate::notes::{EditKind, NoteBuffer};
        let source = "# **Café 🦀**";
        let projected = project(source, false);
        let display = projected.text.find('🦀').unwrap();
        let offset = projected.display_to_source(display);
        let mut buffer = NoteBuffer::new(source);
        buffer.replace_range(offset..offset, "new ", EditKind::Insert);
        assert_eq!(buffer.text(), "# **Café new 🦀**");
        assert!(buffer.undo());
        assert_eq!(buffer.text(), source);
        assert!(buffer.redo());
        assert_eq!(buffer.text(), "# **Café new 🦀**");
    }
}
