//! A pure, testable text buffer with selections, undo/redo, and Markdown-aware
//! editing helpers. It knows nothing about GPUI or the filesystem.

use std::ops::Range;
use std::sync::OnceLock;
use unicode_segmentation::GraphemeCursor;

use super::{
    changes::{PendingChanges, TextChanges},
    lines::LineOffsets,
    metrics::TextMetrics,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditKind {
    Insert,
    Delete,
    Replace,
    Format,
}

#[derive(Clone, Debug)]
struct Edit {
    range: Range<usize>,
    removed: String,
    inserted: String,
    before: usize,
    after: usize,
    kind: EditKind,
    /// Consecutive edits with the same group id undo and redo together.
    group: Option<u64>,
    /// Cursor-movement counter when the edit was made, so moving away and
    /// back still breaks undo coalescing.
    cursor_moves: u64,
}

/// The editable state of one note.
#[derive(Clone, Debug)]
pub struct NoteBuffer {
    text: String,
    metrics: OnceLock<TextMetrics>,
    line_offsets: LineOffsets,
    changes: PendingChanges,
    selection: Range<usize>,
    reversed: bool,
    undo: Vec<Edit>,
    redo: Vec<Edit>,
    revision: u64,
    saved_revision: u64,
    next_group: u64,
    active_group: Option<u64>,
    cursor_moves: u64,
}

impl NoteBuffer {
    pub fn new(text: impl Into<String>) -> Self {
        let text = text.into();
        let len = text.len();
        let line_offsets = LineOffsets::new(&text);
        Self {
            text,
            metrics: OnceLock::new(),
            line_offsets,
            changes: PendingChanges::new(1),
            selection: len..len,
            reversed: false,
            undo: Vec::new(),
            redo: Vec::new(),
            revision: 1,
            saved_revision: 1,
            next_group: 0,
            active_group: None,
            cursor_moves: 0,
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn len(&self) -> usize {
        self.text.len()
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn take_changes(&mut self) -> TextChanges {
        self.changes.take(self.revision)
    }

    pub fn is_dirty(&self) -> bool {
        self.revision != self.saved_revision
    }

    pub fn mark_saved(&mut self) {
        self.saved_revision = self.revision;
    }

    /// A background save only acknowledges the revision it actually wrote.
    pub fn mark_saved_if_revision(&mut self, revision: u64) -> bool {
        if self.revision != revision {
            return false;
        }
        self.mark_saved();
        true
    }

    pub fn cursor(&self) -> usize {
        if self.reversed {
            self.selection.start
        } else {
            self.selection.end
        }
    }

    pub fn selection(&self) -> Range<usize> {
        self.selection.clone()
    }

    pub fn selection_reversed(&self) -> bool {
        self.reversed
    }

    pub fn has_selection(&self) -> bool {
        !self.selection.is_empty()
    }

    pub fn selected_text(&self) -> &str {
        &self.text[self.selection.clone()]
    }

    /// Apply an asynchronous command only to the selection it was started for.
    pub fn replace_selection_if_current(
        &mut self,
        revision: u64,
        selection: Range<usize>,
        replacement: &str,
    ) -> bool {
        if self.revision != revision || self.selection != selection {
            return false;
        }
        self.replace_range(selection, replacement, EditKind::Replace);
        true
    }

    pub fn set_cursor(&mut self, offset: usize) {
        let offset = self.clamp_boundary(offset);
        self.selection = offset..offset;
        self.reversed = false;
        self.cursor_moves = self.cursor_moves.wrapping_add(1);
    }

    pub fn select(&mut self, anchor: usize, head: usize) {
        let anchor = self.clamp_boundary(anchor);
        let head = self.clamp_boundary(head);
        if anchor <= head {
            self.selection = anchor..head;
            self.reversed = false;
        } else {
            self.selection = head..anchor;
            self.reversed = true;
        }
        self.cursor_moves = self.cursor_moves.wrapping_add(1);
    }

    pub fn select_all(&mut self) {
        self.selection = 0..self.text.len();
        self.reversed = false;
        self.cursor_moves = self.cursor_moves.wrapping_add(1);
    }

    pub fn select_word_at(&mut self, offset: usize) {
        let offset = self.clamp_boundary(offset);
        let is_word = |ch: char| ch.is_alphanumeric() || ch == '_';
        let mut start = offset;
        while start > 0 {
            let previous = self.previous_boundary(start);
            if self.text[previous..start].chars().all(is_word) {
                start = previous;
            } else {
                break;
            }
        }
        let mut end = offset;
        while end < self.text.len() {
            let next = self.next_boundary(end);
            if self.text[end..next].chars().all(is_word) {
                end = next;
            } else {
                break;
            }
        }
        if start == end {
            self.set_cursor(offset);
        } else {
            self.select(start, end);
        }
    }

    pub fn select_line_at(&mut self, offset: usize) {
        let offset = self.clamp_boundary(offset);
        self.select(self.line_start(offset), self.line_end(offset));
    }

    pub fn insert_text(&mut self, text: &str) {
        if self.has_selection() {
            self.replace_range(self.selection.clone(), text, EditKind::Replace);
        } else {
            let cursor = self.cursor();
            self.replace_range(cursor..cursor, text, EditKind::Insert);
        }
    }

    pub fn insert_char(&mut self, ch: char) {
        let mut buffer = [0u8; 4];
        self.insert_text(ch.encode_utf8(&mut buffer));
    }

    pub fn backspace(&mut self) {
        if self.has_selection() {
            self.replace_range(self.selection.clone(), "", EditKind::Delete);
            return;
        }
        let cursor = self.cursor();
        let previous = self.previous_boundary(cursor);
        if previous < cursor {
            self.replace_range(previous..cursor, "", EditKind::Delete);
        }
    }

    pub fn delete_forward(&mut self) {
        if self.has_selection() {
            self.replace_range(self.selection.clone(), "", EditKind::Delete);
            return;
        }
        let cursor = self.cursor();
        let next = self.next_boundary(cursor);
        if next > cursor {
            self.replace_range(cursor..next, "", EditKind::Delete);
        }
    }

    pub fn delete_word_backward(&mut self) {
        if self.has_selection() {
            self.replace_range(self.selection.clone(), "", EditKind::Replace);
            return;
        }
        let cursor = self.cursor();
        let mut start = cursor;
        while start > 0 {
            let previous = self.previous_boundary(start);
            let grapheme = &self.text[previous..start];
            if !grapheme.chars().all(char::is_whitespace) {
                break;
            }
            start = previous;
        }
        while start > 0 {
            let previous = self.previous_boundary(start);
            let grapheme = &self.text[previous..start];
            if grapheme.chars().all(char::is_whitespace) {
                break;
            }
            start = previous;
        }
        if start < cursor {
            self.replace_range(start..cursor, "", EditKind::Replace);
        }
    }

    pub fn move_left(&mut self) {
        if self.has_selection() {
            self.set_cursor(self.selection.start);
        } else {
            self.set_cursor(self.previous_boundary(self.cursor()));
        }
    }

    pub fn move_right(&mut self) {
        if self.has_selection() {
            self.set_cursor(self.selection.end);
        } else {
            self.set_cursor(self.next_boundary(self.cursor()));
        }
    }

    pub fn move_word_left(&mut self) {
        let mut offset = self.cursor();
        while offset > 0 {
            let previous = self.previous_boundary(offset);
            if !self.text[previous..offset].chars().all(char::is_whitespace) {
                break;
            }
            offset = previous;
        }
        while offset > 0 {
            let previous = self.previous_boundary(offset);
            if self.text[previous..offset].chars().all(char::is_whitespace) {
                break;
            }
            offset = previous;
        }
        self.set_cursor(offset);
    }

    pub fn move_word_right(&mut self) {
        let mut offset = self.cursor();
        while offset < self.text.len() {
            let next = self.next_boundary(offset);
            if !self.text[offset..next].chars().all(char::is_whitespace) {
                break;
            }
            offset = next;
        }
        while offset < self.text.len() {
            let next = self.next_boundary(offset);
            if self.text[offset..next].chars().all(char::is_whitespace) {
                break;
            }
            offset = next;
        }
        self.set_cursor(offset);
    }

    pub fn move_home(&mut self) {
        let cursor = self.cursor();
        let start = self.line_start(cursor);
        let first_non_space = self.text[start..self.line_end(cursor)]
            .char_indices()
            .find_map(|(index, ch)| (!ch.is_whitespace()).then_some(start + index))
            .unwrap_or(start);
        if cursor == first_non_space {
            self.set_cursor(start);
        } else {
            self.set_cursor(first_non_space);
        }
    }

    pub fn move_end(&mut self) {
        self.set_cursor(self.line_end(self.cursor()));
    }

    pub fn undo(&mut self) -> bool {
        let Some(edit) = self.undo.pop() else {
            return false;
        };
        let group = edit.group;
        let mut edits = vec![edit];
        if group.is_some() {
            while self.undo.last().is_some_and(|next| next.group == group) {
                edits.push(self.undo.pop().expect("checked above"));
            }
        }
        for edit in &edits {
            let inserted_range = edit.range.start..edit.range.start + edit.inserted.len();
            self.apply_text_edit(inserted_range, &edit.removed);
        }
        if let Some(first) = edits.last() {
            self.selection = first.before..first.before;
        }
        self.reversed = false;
        self.cursor_moves = self.cursor_moves.wrapping_add(1);
        self.revision += 1;
        self.redo.extend(edits);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(edit) = self.redo.pop() else {
            return false;
        };
        let group = edit.group;
        let mut edits = vec![edit];
        if group.is_some() {
            while self.redo.last().is_some_and(|next| next.group == group) {
                edits.push(self.redo.pop().expect("checked above"));
            }
        }
        for edit in &edits {
            let removed_range = edit.range.start..edit.range.start + edit.removed.len();
            self.apply_text_edit(removed_range, &edit.inserted);
        }
        if let Some(first) = edits.last() {
            self.selection = first.after..first.after;
        }
        self.reversed = false;
        self.cursor_moves = self.cursor_moves.wrapping_add(1);
        self.revision += 1;
        self.undo.extend(edits);
        true
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Replace the whole document, for example after an external reload.
    /// Undo history is discarded because its offsets no longer refer to this text.
    pub fn reload(&mut self, text: impl Into<String>) {
        let text = text.into();
        if text == self.text {
            return;
        }
        self.text = text;
        self.undo.clear();
        self.redo.clear();
        self.active_group = None;
        let cursor = self.clamp_boundary(self.selection.start);
        self.selection = cursor..cursor;
        self.reversed = false;
        self.revision += 1;
        self.saved_revision = self.revision;
        self.metrics = OnceLock::new();
        self.line_offsets = LineOffsets::new(&self.text);
        self.changes.reset(self.revision);
    }

    pub fn line_start(&self, offset: usize) -> usize {
        let offset = self.clamp_boundary(offset);
        self.line_offsets.as_slice()[self.line_offsets.line_index(offset)]
    }

    pub fn line_end(&self, offset: usize) -> usize {
        let offset = self.clamp_boundary(offset);
        self.text[offset..]
            .find('\n')
            .map(|index| {
                let end = offset + index;
                // The CR of a CRLF terminator belongs to the line break, not
                // the line: End must land before it, never between CR and LF.
                if end > offset && self.text.as_bytes()[end - 1] == b'\r' {
                    end - 1
                } else {
                    end
                }
            })
            .unwrap_or(self.text.len())
    }

    fn newline_style(&self) -> &'static str {
        if self.text.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        }
    }

    pub fn line_col(&self, offset: usize) -> (usize, usize) {
        let offset = self.clamp_boundary(offset);
        let line = self.line_offsets.line_index(offset);
        let column = self.text[self.line_start(offset)..offset].chars().count();
        (line, column)
    }

    pub fn offset_for_line_col(&self, line: usize, column: usize) -> usize {
        let Some(&start) = self.line_offsets.as_slice().get(line) else {
            return self.text.len();
        };
        let end = self.line_end(start);
        for (count, (index, _)) in self.text[start..end].char_indices().enumerate() {
            if count == column {
                return start + index;
            }
        }
        end
    }

    pub fn line_count(&self) -> usize {
        self.line_offsets.as_slice().len()
    }

    /// Insert a newline, continuing lists, checkboxes, and blockquotes.
    pub fn insert_newline(&mut self) {
        let newline = self.newline_style();
        let cursor = self.cursor();
        let line_start = self.line_start(cursor);
        let prefix = &self.text[line_start..cursor];
        let Some(continuation) = list_continuation(prefix) else {
            self.insert_text(newline);
            return;
        };
        let suffix_has_content = !self.text[cursor..self.line_end(cursor)].trim().is_empty();
        if continuation.is_empty && !suffix_has_content {
            // Pressing Enter on an empty list item exits the list.
            self.replace_range(line_start..cursor, newline, EditKind::Replace);
        } else {
            self.insert_text(&format!("{newline}{}", continuation.text));
        }
    }

    pub fn insert_newline_plain(&mut self) {
        let newline = self.newline_style();
        self.insert_text(newline);
    }

    /// Indent every line touched by the selection by four spaces.
    pub fn indent(&mut self) {
        self.transform_lines(|line| format!("    {line}"));
    }

    /// Remove one leading tab or up to four spaces from every selected line.
    pub fn outdent(&mut self) {
        self.transform_lines(|line| {
            if let Some(rest) = line.strip_prefix('\t') {
                rest.to_string()
            } else {
                let spaces = line.bytes().take_while(|byte| *byte == b' ').count();
                line[spaces.min(4)..].to_string()
            }
        });
    }

    /// Wrap or unwrap the selection with a Markdown marker pair.
    pub fn toggle_inline(&mut self, prefix: &str, suffix: &str) {
        if self.has_selection() {
            let selection = self.selection.clone();
            let selected = &self.text[selection.clone()];
            if selected.len() >= prefix.len() + suffix.len()
                && selected.starts_with(prefix)
                && selected.ends_with(suffix)
            {
                let inner = selected[prefix.len()..selected.len() - suffix.len()].to_string();
                let start = selection.start;
                let end = start + inner.len();
                self.replace_range(selection, &inner, EditKind::Format);
                self.select(start, end);
                return;
            }
            let before = selection.start.saturating_sub(prefix.len());
            let after_end = (selection.end + suffix.len()).min(self.text.len());
            if before + prefix.len() == selection.start
                && selection.end + suffix.len() <= self.text.len()
                && self.text.get(before..selection.start) == Some(prefix)
                && self.text.get(selection.end..after_end) == Some(suffix)
            {
                let start = before;
                let end = after_end;
                let inner = self.text[selection.clone()].to_string();
                self.replace_range(start..end, &inner, EditKind::Format);
                self.select(start, start + inner.len());
                return;
            }
            let start = selection.start + prefix.len();
            let end = start + selected.len();
            self.replace_range(
                selection,
                &format!("{prefix}{selected}{suffix}"),
                EditKind::Format,
            );
            self.select(start, end);
        } else {
            let cursor = self.cursor();
            self.insert_text(&format!("{prefix}{suffix}"));
            self.set_cursor(cursor + prefix.len());
        }
    }

    pub fn word_count(&self) -> usize {
        self.metrics
            .get_or_init(|| TextMetrics::new(&self.text))
            .words
    }

    pub fn char_count(&self) -> usize {
        self.metrics
            .get_or_init(|| TextMetrics::new(&self.text))
            .characters
    }

    fn transform_lines(&mut self, transform: impl Fn(&str) -> String) {
        let selection = self.selection.clone();
        let start = self.line_start(selection.start);
        let end =
            if selection.end > selection.start && selection.end > self.line_start(selection.end) {
                self.line_end(selection.end)
            } else if selection.end > selection.start {
                self.line_end(selection.end.saturating_sub(1))
            } else {
                self.line_end(selection.end)
            };
        let block = self.text[start..end].to_string();
        let mut transformed = String::with_capacity(block.len() + 8);
        for (index, line) in block.split('\n').enumerate() {
            if index > 0 {
                transformed.push('\n');
            }
            transformed.push_str(&transform(line));
        }
        if transformed == block {
            return;
        }
        let new_end = start + transformed.len();
        self.replace_range(start..end, &transformed, EditKind::Format);
        self.select(start, new_end);
    }

    /// Replace every given non-overlapping, ascending range with `replacement`
    /// as one undo step. Used by Find and Replace's Replace All action.
    /// Returns how many ranges actually changed.
    pub fn replace_ranges(
        &mut self,
        ranges: &[Range<usize>],
        replacement: &str,
        kind: EditKind,
    ) -> usize {
        if ranges.is_empty() {
            return 0;
        }
        let start = self.clamp_boundary(ranges[0].start);
        let end = self.clamp_boundary(ranges.last().expect("nonempty ranges").end);
        let mut updated = String::new();
        let mut cursor = start;
        let mut changed = 0;
        let mut first_changed = None;
        for range in ranges {
            let from = self.clamp_boundary(range.start);
            let to = self.clamp_boundary(range.end);
            assert!(
                cursor <= from && from <= to,
                "replacement ranges must be ascending and disjoint"
            );
            updated.push_str(&self.text[cursor..from]);
            updated.push_str(replacement);
            if &self.text[from..to] != replacement {
                changed += 1;
                first_changed.get_or_insert(from);
            }
            cursor = to;
        }
        if changed > 0 {
            self.begin_undo_group();
            self.replace_range(start..end, &updated, kind);
            self.set_cursor(first_changed.expect("changed range") + replacement.len());
            if let Some(edit) = self.undo.last_mut() {
                edit.after = self.selection.end;
            }
            self.end_undo_group();
        }
        changed
    }

    /// Start grouping subsequent edits into a single undo step.
    pub fn begin_undo_group(&mut self) {
        self.next_group = self.next_group.wrapping_add(1);
        self.active_group = Some(self.next_group);
    }

    /// Stop grouping edits. Unbalanced calls are ignored.
    pub fn end_undo_group(&mut self) {
        self.active_group = None;
    }

    pub fn replace_range(&mut self, range: Range<usize>, text: &str, kind: EditKind) {
        let start = self.clamp_boundary(range.start.min(range.end));
        let end = self.clamp_boundary(range.start.max(range.end));
        let removed = self.text[start..end].to_string();
        if removed == text {
            return;
        }
        let before = self.cursor();
        self.apply_text_edit(start..end, text);
        let after = start + text.len();
        self.selection = after..after;
        self.reversed = false;
        self.revision += 1;
        self.redo.clear();

        let edit = Edit {
            range: start..end,
            removed,
            inserted: text.to_string(),
            before,
            after,
            kind,
            group: self.active_group,
            cursor_moves: self.cursor_moves,
        };
        self.push_edit(edit);
    }

    fn apply_text_edit(&mut self, range: Range<usize>, inserted: &str) {
        if range.len().saturating_add(inserted.len()) > 64 * 1024 {
            self.metrics = OnceLock::new();
        } else if let Some(metrics) = self.metrics.get_mut() {
            metrics.replace(&self.text, range.clone(), inserted);
        }
        self.line_offsets.replace(range.clone(), inserted);
        self.changes.record(range.clone(), inserted);
        self.text.replace_range(range, inserted);
    }

    fn push_edit(&mut self, edit: Edit) {
        if let Some(last) = self.undo.last_mut() {
            if last.group.is_none()
                && edit.group.is_none()
                && edit.before == last.after
                && edit.cursor_moves == last.cursor_moves
                && last.kind == EditKind::Insert
                && edit.kind == EditKind::Insert
                && last.range.start + last.inserted.len() == edit.range.start
                && last.removed.is_empty()
                && edit.removed.is_empty()
                && edit.inserted.chars().count() == 1
                && !edit.inserted.contains('\n')
                && last.inserted.len() < 256
            {
                last.inserted.push_str(&edit.inserted);
                last.after = edit.after;
                return;
            }
            if last.group.is_none()
                && edit.group.is_none()
                && edit.before == last.after
                && edit.cursor_moves == last.cursor_moves
                && last.kind == EditKind::Delete
                && edit.kind == EditKind::Delete
                && last.removed.len() < 64
            {
                if edit.range.end == last.range.start {
                    // Backspace: the new deletion is immediately before the old one.
                    last.range.start = edit.range.start;
                    last.range.end = edit.range.end.max(last.range.end);
                    last.removed = format!("{}{}", edit.removed, last.removed);
                    last.after = edit.after;
                    return;
                }
                if edit.range.start == last.range.start && edit.before == last.before {
                    // Forward delete: the caret stays put while the text
                    // shifts left, so each delete removes from the same offset.
                    last.range.end = edit.range.end;
                    last.removed.push_str(&edit.removed);
                    last.after = edit.after;
                    return;
                }
                if edit.range.start == last.range.end {
                    // Forward delete: extend to the right.
                    last.range.end = edit.range.end;
                    last.removed.push_str(&edit.removed);
                    last.after = edit.after;
                    return;
                }
            }
        }
        self.undo.push(edit);
    }

    fn clamp_boundary(&self, offset: usize) -> usize {
        let mut offset = offset.min(self.text.len());
        while offset > 0 && !self.text.is_char_boundary(offset) {
            offset -= 1;
        }
        offset
    }

    fn previous_boundary(&self, offset: usize) -> usize {
        GraphemeCursor::new(offset, self.text.len(), true)
            .prev_boundary(&self.text, 0)
            .expect("complete text provides grapheme context")
            .unwrap_or(0)
    }

    fn next_boundary(&self, offset: usize) -> usize {
        GraphemeCursor::new(offset, self.text.len(), true)
            .next_boundary(&self.text, 0)
            .expect("complete text provides grapheme context")
            .unwrap_or(self.text.len())
    }
}

struct Continuation {
    text: String,
    is_empty: bool,
}

/// Compute the prefix for a continued list item, or `None` when the line is not
/// a list. `is_empty` means the list item has no content after its marker.
fn list_continuation(prefix: &str) -> Option<Continuation> {
    let line = prefix;
    let indent_len = line.len() - line.trim_start_matches([' ', '\t']).len();
    let indent = &line[..indent_len];
    let rest = &line[indent_len..];

    // Blockquote prefix first, so "> - item" continues as "> - ".
    let (quote, rest) = if let Some(after) = rest.strip_prefix("> ") {
        ("> ", after)
    } else if let Some(after) = rest.strip_prefix('>') {
        ("> ", after)
    } else {
        ("", rest)
    };

    let list = if let Some(after) = rest
        .strip_prefix("- ")
        .or_else(|| rest.strip_prefix("* "))
        .or_else(|| rest.strip_prefix("+ "))
    {
        Some((rest[..2].to_string(), after))
    } else {
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        let delimiter = rest.as_bytes().get(digits).copied();
        if digits == 0
            || !matches!(delimiter, Some(b'.') | Some(b')'))
            || !rest[digits + 1..].starts_with(' ')
        {
            None
        } else {
            rest[..digits].parse::<u64>().ok().map(|number| {
                let marker = format!("{}{} ", number + 1, delimiter.unwrap() as char);
                (marker, &rest[digits + 2..])
            })
        }
    };

    let Some((marker, after_marker)) = list else {
        // A blockquote without a list still continues the quote.
        if quote.is_empty() {
            return None;
        }
        return Some(Continuation {
            text: format!("{indent}{quote}"),
            is_empty: rest.trim().is_empty(),
        });
    };

    let (checkbox, content) = if let Some(after) = after_marker.strip_prefix("[ ] ") {
        ("[ ] ", after)
    } else if let Some(after) = after_marker
        .strip_prefix("[x] ")
        .or_else(|| after_marker.strip_prefix("[X] "))
    {
        ("[ ] ", after)
    } else {
        ("", after_marker)
    };

    let is_empty = content.trim().is_empty();
    Some(Continuation {
        text: format!("{indent}{quote}{marker}{checkbox}"),
        is_empty,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_cached_counts(buffer: &NoteBuffer) {
        let text = buffer.text();
        assert_eq!(buffer.word_count(), text.split_whitespace().count());
        assert_eq!(buffer.char_count(), text.chars().count());
        assert_eq!(
            buffer.line_count(),
            text.bytes().filter(|byte| *byte == b'\n').count() + 1
        );
        for (offset, _) in text
            .char_indices()
            .chain(std::iter::once((text.len(), '\0')))
        {
            let line = text[..offset].bytes().filter(|byte| *byte == b'\n').count();
            let start = text[..offset].rfind('\n').map_or(0, |byte| byte + 1);
            assert_eq!(
                buffer.line_col(offset),
                (line, text[start..offset].chars().count())
            );
        }
    }

    fn replay(buffer: &mut NoteBuffer, mirror: &mut String, revision: &mut u64) {
        let changes = buffer.take_changes();
        assert_eq!(changes.before_revision(), *revision);
        for patch in changes.patches().expect("small batch") {
            mirror.replace_range(patch.range.clone(), &patch.inserted);
        }
        assert_eq!(mirror, buffer.text());
        *revision = changes.after_revision();
    }

    #[test]
    fn cached_metrics_and_recovery_edits_survive_unicode_undo_and_redo() {
        let mut buffer = NoteBuffer::new("one\r\ntwo café\u{a0}🙂\nlast");
        let mut mirror = buffer.text().to_string();
        let mut revision = buffer.take_changes().after_revision();
        assert_cached_counts(&buffer);
        for step in 0..100 {
            let before = buffer.text().to_string();
            let points: Vec<_> = before
                .char_indices()
                .map(|(i, _)| i)
                .chain(std::iter::once(before.len()))
                .collect();
            let a = points[(step * 17) % points.len()];
            let b = points[(step * 31) % points.len()];
            let prior = buffer.revision();
            buffer.select(a.min(b), a.max(b));
            buffer.insert_text(["", "hello world", "\r\n", "é\u{2003}🙂", "**"][step % 5]);
            let edited = buffer.text().to_string();
            assert_cached_counts(&buffer);
            replay(&mut buffer, &mut mirror, &mut revision);
            if buffer.revision() != prior {
                assert!(buffer.undo());
                assert_eq!(buffer.text(), before);
                assert_cached_counts(&buffer);
                replay(&mut buffer, &mut mirror, &mut revision);
                assert!(buffer.redo());
                assert_eq!(buffer.text(), edited);
                assert_cached_counts(&buffer);
                replay(&mut buffer, &mut mirror, &mut revision);
            }
        }
    }

    #[test]
    fn bulk_edits_and_reload_reset_metrics_and_recovery_identity() {
        let mut buffer = NoteBuffer::new("small");
        assert_cached_counts(&buffer);
        let original_epoch = buffer.take_changes().epoch().clone();
        let large = "one two\r\n".repeat(10_000);
        buffer.replace_range(0..buffer.len(), &large, EditKind::Replace);
        assert_eq!(buffer.word_count(), 20_000);
        assert_eq!(buffer.char_count(), large.chars().count());
        assert_eq!(buffer.line_count(), 10_001);
        let changes = buffer.take_changes();
        assert!(changes.patches().is_none());
        assert_eq!(changes.epoch(), &original_epoch);
        assert!(buffer.undo());
        assert_cached_counts(&buffer);
        buffer.reload("new\n🙂 source");
        assert_cached_counts(&buffer);
        let reload = buffer.take_changes();
        assert_ne!(reload.epoch(), &original_epoch);
        assert!(reload.patches().is_none());
    }

    #[test]
    fn cloned_editable_buffers_have_distinct_recovery_sources() {
        let mut original = NoteBuffer::new("source");
        let epoch = original.take_changes().epoch().clone();
        let mut fork = original.clone();
        fork.insert_text(" fork");
        let forked = fork.take_changes();
        assert_ne!(forked.epoch(), &epoch);
        assert!(forked.patches().is_none());
        original.insert_text(" original");
        let changed = original.take_changes();
        assert_eq!(changed.epoch(), &epoch);
        assert!(changed.patches().is_some());
    }

    fn buffer(text: &str) -> NoteBuffer {
        NoteBuffer::new(text)
    }

    #[test]
    fn insert_and_undo() {
        let mut buffer = buffer("");
        buffer.insert_text("hello");
        assert_eq!(buffer.text(), "hello");
        assert_eq!(buffer.cursor(), 5);
        assert!(buffer.undo());
        assert_eq!(buffer.text(), "");
        assert!(buffer.redo());
        assert_eq!(buffer.text(), "hello");
    }

    #[test]
    fn selection_replacement_is_one_edit() {
        let mut buffer = buffer("hello world");
        buffer.select(6, 11);
        buffer.insert_text("nodus");
        assert_eq!(buffer.text(), "hello nodus");
        assert_eq!(buffer.cursor(), 11);
        buffer.undo();
        assert_eq!(buffer.text(), "hello world");
    }

    #[test]
    fn grouped_replacements_undo_and_redo_as_one_step() {
        let mut source = NoteBuffer::new("one two one two one");
        let ranges = vec![0..3, 8..11, 16..19];
        assert_eq!(
            source.replace_ranges(&ranges, "three", EditKind::Replace),
            3
        );
        assert_eq!(source.text(), "three two three two three");
        assert_eq!(source.cursor(), 5);

        assert!(source.undo());
        assert_eq!(source.text(), "one two one two one");
        assert!(!source.can_undo());
        assert_eq!(source.cursor(), 19);

        assert!(source.redo());
        assert_eq!(source.text(), "three two three two three");
        assert!(!source.can_redo());
    }

    #[test]
    fn consecutive_typing_coalesces() {
        let mut buffer = buffer("");
        for ch in "abc".chars() {
            buffer.insert_char(ch);
        }
        assert_eq!(buffer.text(), "abc");
        buffer.undo();
        assert_eq!(buffer.text(), "");
    }

    #[test]
    fn backspace_coalesces() {
        let mut buffer = buffer("abcd");
        buffer.backspace();
        buffer.backspace();
        buffer.backspace();
        assert_eq!(buffer.text(), "a");
        assert!(buffer.undo());
        assert_eq!(buffer.text(), "abcd");
        assert!(!buffer.can_undo());
        assert!(buffer.redo());
        assert_eq!(buffer.text(), "a");
    }

    #[test]
    fn repeated_forward_deletes_coalesce() {
        let mut buffer = buffer("abcd");
        buffer.set_cursor(0);
        buffer.delete_forward();
        buffer.delete_forward();
        buffer.delete_forward();
        assert_eq!(buffer.text(), "d");
        assert!(buffer.undo());
        assert_eq!(buffer.text(), "abcd");
        assert!(buffer.redo());
        assert_eq!(buffer.text(), "d");

        let mut multibyte = NoteBuffer::new("aé🌏b");
        multibyte.set_cursor(0);
        multibyte.delete_forward();
        multibyte.delete_forward();
        multibyte.delete_forward();
        assert_eq!(multibyte.text(), "b");
        assert!(multibyte.undo());
        assert_eq!(multibyte.text(), "aé🌏b");
        assert!(multibyte.redo());
        assert_eq!(multibyte.text(), "b");
    }

    #[test]
    fn delete_word_backward_removes_word_and_trailing_space() {
        let mut buffer = buffer("alpha beta gamma ");
        buffer.delete_word_backward();
        assert_eq!(buffer.text(), "alpha beta ");
        buffer.delete_word_backward();
        assert_eq!(buffer.text(), "alpha ");
        buffer.undo();
        assert_eq!(buffer.text(), "alpha beta ");
        buffer.undo();
        assert_eq!(buffer.text(), "alpha beta gamma ");
        assert!(buffer.redo());
        assert_eq!(buffer.text(), "alpha beta ");
    }

    #[test]
    fn delete_word_backward_removes_selection() {
        let mut buffer = buffer("hello world");
        buffer.select(0, 5);
        buffer.delete_word_backward();
        assert_eq!(buffer.text(), " world");
    }

    #[test]
    fn line_and_column_are_character_based() {
        let buffer = buffer("héllo\nwörld");
        assert_eq!(buffer.line_col(2), (0, 1));
        assert_eq!(buffer.line_col(6), (0, 5));
        assert_eq!(buffer.line_col(7), (1, 0));
        assert_eq!(buffer.offset_for_line_col(1, 1), 8);
        assert_eq!(buffer.line_count(), 2);
    }

    #[test]
    fn newline_continues_unordered_list() {
        let mut buffer = buffer("- one");
        buffer.set_cursor(5);
        buffer.insert_newline();
        assert_eq!(buffer.text(), "- one\n- ");
        buffer.insert_text("two");
        assert_eq!(buffer.text(), "- one\n- two");
    }

    #[test]
    fn newline_increments_ordered_list() {
        let mut buffer = buffer("1. one");
        buffer.set_cursor(6);
        buffer.insert_newline();
        assert_eq!(buffer.text(), "1. one\n2. ");
    }

    #[test]
    fn newline_resets_checkbox() {
        let mut buffer = buffer("- [x] done");
        buffer.set_cursor(10);
        buffer.insert_newline();
        assert_eq!(buffer.text(), "- [x] done\n- [ ] ");
    }

    #[test]
    fn newline_on_empty_item_exits_list() {
        let mut buffer = buffer("- ");
        buffer.set_cursor(2);
        buffer.insert_newline();
        assert_eq!(buffer.text(), "\n");
    }

    #[test]
    fn newline_before_first_item_character_keeps_the_item_in_the_list() {
        let mut bullet = NoteBuffer::new("- item");
        bullet.set_cursor(2);
        bullet.insert_newline();
        assert_eq!(bullet.text(), "- \n- item");
        assert!(bullet.undo());
        assert_eq!(bullet.text(), "- item");

        let mut numbered = NoteBuffer::new("1. item");
        numbered.set_cursor(3);
        numbered.insert_newline();
        assert_eq!(numbered.text(), "1. \n2. item");

        let mut task = NoteBuffer::new("- [ ] task");
        task.set_cursor(6);
        task.insert_newline();
        assert_eq!(task.text(), "- [ ] \n- [ ] task");

        let mut crlf = NoteBuffer::new("- item\r\nnext");
        crlf.set_cursor(2);
        crlf.insert_newline();
        assert_eq!(crlf.text(), "- \r\n- item\r\nnext");

        let mut empty = NoteBuffer::new("- ");
        empty.set_cursor(2);
        empty.insert_newline();
        assert_eq!(empty.text(), "\n");
    }

    #[test]
    fn greek_sigma_find_and_replace_round_trips() {
        let text = "α ΟΣ β";
        let ranges = crate::search::find::find_all(text, "ΟΣ");
        assert_eq!(ranges, vec![3..7]);
        let mut buffer = NoteBuffer::new(text);
        assert_eq!(buffer.replace_ranges(&ranges, "οσ", EditKind::Replace), 1);
        assert_eq!(buffer.text(), "α οσ β");
        assert!(buffer.undo());
        assert_eq!(buffer.text(), text);
    }

    #[test]
    fn newline_continues_blockquote() {
        let mut buffer = buffer("> quoted");
        buffer.set_cursor(8);
        buffer.insert_newline();
        assert_eq!(buffer.text(), "> quoted\n> ");
    }

    #[test]
    fn crlf_end_typing_and_enter_stay_on_crlf_boundaries() {
        // End stops before \r, so typing stays on the line; undo/redo round-trip.
        let mut crlf_end = NoteBuffer::new("a\r\nb");
        crlf_end.set_cursor(0);
        crlf_end.move_end();
        assert_eq!(crlf_end.cursor(), 1);
        crlf_end.insert_text("X");
        assert_eq!(crlf_end.text(), "aX\r\nb");
        assert!(crlf_end.undo());
        assert_eq!(crlf_end.text(), "a\r\nb");
        assert!(crlf_end.redo());
        assert_eq!(crlf_end.text(), "aX\r\nb");

        // Line selection excludes the CRLF terminator; deletion undo restores it.
        let mut crlf_line = NoteBuffer::new("a\r\nb");
        crlf_line.select_line_at(0);
        assert_eq!(crlf_line.selected_text(), "a");
        crlf_line.backspace();
        assert_eq!(crlf_line.text(), "\r\nb");
        assert!(crlf_line.undo());
        assert_eq!(crlf_line.text(), "a\r\nb");

        // Line boundaries stay valid inside the CRLF pair.
        let crlf_lines = NoteBuffer::new("a\r\nb");
        assert_eq!(crlf_lines.line_end(0), 1);
        assert_eq!(crlf_lines.line_end(1), 1);
        assert_eq!(crlf_lines.line_end(2), 2);
        assert_eq!(crlf_lines.line_end(3), 4);

        // Enter at EOF preserves CRLF instead of mixing endings.
        let mut crlf_eof = NoteBuffer::new("a\r\nb");
        crlf_eof.insert_newline();
        assert_eq!(crlf_eof.text(), "a\r\nb\r\n");

        let mut crlf_plain = NoteBuffer::new("a\r\nb");
        crlf_plain.insert_newline_plain();
        assert_eq!(crlf_plain.text(), "a\r\nb\r\n");

        // List continuation uses CRLF.
        let mut crlf_list = NoteBuffer::new("- one\r\n- two");
        crlf_list.set_cursor(5);
        crlf_list.insert_newline();
        assert_eq!(crlf_list.text(), "- one\r\n- \r\n- two");

        // Enter on an empty CRLF list item exits with CRLF.
        let mut crlf_empty_item = NoteBuffer::new("- one\r\n- ");
        crlf_empty_item.insert_newline();
        assert_eq!(crlf_empty_item.text(), "- one\r\n\r\n");

        // LF notes are unchanged for End, typing, and Enter.
        let mut lf_note = NoteBuffer::new("a\nb");
        lf_note.set_cursor(0);
        lf_note.move_end();
        assert_eq!(lf_note.cursor(), 1);
        lf_note.insert_text("X");
        assert_eq!(lf_note.text(), "aX\nb");
        lf_note.set_cursor(lf_note.len());
        lf_note.insert_newline();
        assert_eq!(lf_note.text(), "aX\nb\n");
    }

    #[test]
    fn indent_and_outdent_selected_lines() {
        let mut buffer = buffer("a\nb\nc");
        buffer.select(0, 3);
        buffer.indent();
        assert_eq!(buffer.text(), "    a\n    b\nc");
        buffer.outdent();
        assert_eq!(buffer.text(), "a\nb\nc");
    }

    #[test]
    fn toggle_inline_wraps_and_unwraps() {
        let mut buffer = buffer("word");
        buffer.select(0, 4);
        buffer.toggle_inline("**", "**");
        assert_eq!(buffer.text(), "**word**");
        assert_eq!(buffer.selected_text(), "word");
        buffer.toggle_inline("**", "**");
        assert_eq!(buffer.text(), "word");
    }

    #[test]
    fn reload_keeps_the_cursor_on_a_utf8_boundary() {
        let mut buffer = buffer("abc");
        buffer.set_cursor(2);
        buffer.reload("🌏abc");
        assert_eq!(buffer.selection(), 0..0);
        buffer.insert_text("!");
        assert_eq!(buffer.text(), "!🌏abc");
    }

    #[test]
    fn reload_resets_undo_and_dirty() {
        let mut buffer = buffer("old");
        buffer.insert_text("!");
        assert!(buffer.is_dirty());
        buffer.reload("new");
        assert_eq!(buffer.text(), "new");
        assert!(!buffer.is_dirty());
        assert!(!buffer.can_undo());
    }

    #[test]
    fn utf8_cursor_is_safe() {
        let mut buffer = buffer("aé");
        buffer.set_cursor(3);
        buffer.backspace();
        assert_eq!(buffer.text(), "a");
    }

    #[test]
    fn separated_deletions_do_not_coalesce_into_one_undo_step() {
        // Forward deletes separated by a cursor move.
        let mut buf = NoteBuffer::new("abcd");
        buf.set_cursor(0);
        buf.delete_forward();
        buf.move_right();
        buf.delete_forward();
        assert_eq!(buf.text(), "bd");
        while buf.undo() {}
        assert_eq!(buf.text(), "abcd");
        while buf.redo() {}
        assert_eq!(buf.text(), "bd");

        // Backspaces separated by moving the cursor.
        let mut buf = NoteBuffer::new("abcd");
        buf.backspace();
        buf.set_cursor(1);
        buf.backspace();
        assert_eq!(buf.text(), "bc");
        while buf.undo() {}
        assert_eq!(buf.text(), "abcd");
        while buf.redo() {}
        assert_eq!(buf.text(), "bc");

        // Returning to the same offset is still a cursor move.
        let mut buf = NoteBuffer::new("abcd");
        buf.backspace();
        buf.move_left();
        buf.move_right();
        buf.backspace();
        assert_eq!(buf.text(), "ab");
        assert!(buf.undo());
        assert_eq!(buf.text(), "abc");
        assert!(buf.can_undo());
        assert!(buf.undo());
        assert_eq!(buf.text(), "abcd");
        assert!(!buf.can_undo());

        // Multibyte characters separated by a cursor move.
        let mut buf = NoteBuffer::new("aé🌏b");
        buf.set_cursor(0);
        buf.delete_forward();
        buf.move_right();
        buf.delete_forward();
        assert_eq!(buf.text(), "éb");
        while buf.undo() {}
        assert_eq!(buf.text(), "aé🌏b");
        while buf.redo() {}
        assert_eq!(buf.text(), "éb");
    }
}
