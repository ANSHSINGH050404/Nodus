//! IME pre-edit replacement, independent of the windowing system.

use super::{EditKind, NoteBuffer};
use std::ops::Range;

#[derive(Default)]
pub(crate) struct Composition {
    marked: Option<Range<usize>>,
    revision: u64,
}

impl Composition {
    pub fn range(&self, buffer: &NoteBuffer) -> Option<Range<usize>> {
        (self.revision == buffer.revision())
            .then(|| self.marked.clone())
            .flatten()
    }

    pub fn clear(&mut self) {
        self.marked = None;
    }

    pub fn replace(
        &mut self,
        buffer: &mut NoteBuffer,
        range: Option<Range<usize>>,
        text: &str,
        selected_utf16: Option<Range<usize>>,
        mark: bool,
    ) {
        let range = range
            .or_else(|| self.range(buffer))
            .unwrap_or_else(|| buffer.selection());
        let start = range.start;
        let kind = if range.is_empty() {
            EditKind::Insert
        } else {
            EditKind::Replace
        };
        buffer.replace_range(range, text, kind);
        self.marked = (mark && !text.is_empty()).then_some(start..start + text.len());
        self.revision = buffer.revision();
        if let Some(selected) = selected_utf16 {
            let to_byte = |offset| {
                let mut units = 0;
                for (byte, ch) in text.char_indices() {
                    if units >= offset {
                        return byte;
                    }
                    units += ch.len_utf16();
                }
                text.len()
            };
            buffer.select(
                start + to_byte(selected.start),
                start + to_byte(selected.end),
            );
        } else {
            buffer.set_cursor(start + text.len());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn updates_and_commits_replace_the_preedit_instead_of_appending() {
        let mut buffer = NoteBuffer::new("prefix ");
        let mut ime = Composition::default();
        ime.replace(&mut buffer, None, "n", Some(1..1), true);
        ime.replace(&mut buffer, None, "ni", Some(2..2), true);
        assert_eq!(buffer.text(), "prefix ni");
        ime.replace(&mut buffer, None, "你", None, false);
        assert_eq!(buffer.text(), "prefix 你");
        assert_eq!(ime.range(&buffer), None);
    }

    #[test]
    fn selection_is_relative_to_inserted_text_in_utf16_units() {
        let mut buffer = NoteBuffer::new("abcdef");
        let mut ime = Composition::default();
        ime.replace(&mut buffer, Some(2..4), "🦀文", Some(2..3), true);
        assert_eq!(buffer.selected_text(), "文");
        assert_eq!(ime.range(&buffer), Some(2..9));
        ime.replace(&mut buffer, None, "", None, true);
        assert_eq!(buffer.text(), "abef");
        assert_eq!(ime.range(&buffer), None);
    }

    #[test]
    fn ordinary_edits_invalidate_the_marked_range() {
        let mut buffer = NoteBuffer::new("");
        let mut ime = Composition::default();
        ime.replace(&mut buffer, None, "preedit", None, true);
        buffer.insert_text("!");
        assert_eq!(ime.range(&buffer), None);
    }
}
