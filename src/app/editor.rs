//! GPUI source editor view backed by [`NoteBuffer`].
//!
//! The editor is the source of truth for a note's text. Text input flows
//! through [`EntityInputHandler`] (typing, paste, IME), and editing commands
//! (undo, redo, indent, toggles) are bound as actions. Every mutation emits
//! [`EditorEvent::Edited`] so the shell can autosave and re-index.

use std::ops::Range;
use std::{cell::OnceCell, rc::Rc};

use crate::app::actions::*;
use crate::app::theme;
use crate::markdown::live_preview::{LineProjection, reveal_line};
use crate::markdown::{HighlightedLine, Role, highlight_document};
use crate::notes::{EditKind, NoteBuffer};
use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, ElementId, ElementInputHandler, Entity,
    EntityInputHandler, EventEmitter, FocusHandle, Focusable, Font, GlobalElementId, Hsla,
    LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point,
    ScrollDelta, ScrollWheelEvent, ShapedLine, Style, TextRun, UTF16Selection, UnderlineStyle,
    Window, div, fill, font, point, prelude::*, px,
};

#[derive(Clone, Debug)]
pub enum EditorEvent {
    Edited,
}

impl EventEmitter<EditorEvent> for NoteEditor {}

const DEFAULT_FONT_SIZE: f32 = 15.0;
const DEFAULT_LINE_HEIGHT: f32 = 1.6;
const DEFAULT_EDITOR_WIDTH: f32 = 860.0;
const GUTTER_WIDTH: f32 = 30.0;

pub struct NoteEditor {
    font_size: f32,
    line_height_factor: f32,
    editor_max_width: f32,
    live_preview: bool,
    reading_document: OnceCell<Rc<crate::markdown::reading::ReadingDocument>>,
    focus_handle: FocusHandle,
    buffer: NoteBuffer,
    composition: crate::notes::composition::Composition,
    highlighted: Vec<HighlightedLine>,
    line_offsets: Vec<usize>,
    #[allow(dead_code)]
    shaped: Vec<ShapedLine>,
    content_width: f32,
    content_height: f32,
    shapes_dirty: bool,
    scroll_y: f32,
    viewport_height: f32,
    viewport_origin: Point<Pixels>,
    drag_selecting: bool,
    drag_start: Option<usize>,
    find_query: String,
    find_matches: Vec<Range<usize>>,
    find_active: Option<usize>,
}

impl Focusable for NoteEditor {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl NoteEditor {
    pub fn new(text: impl Into<String>, cx: &mut Context<Self>) -> Self {
        let buffer = NoteBuffer::new(text);
        let (highlighted, line_offsets) = Self::analyze(buffer.text());
        let content_height = buffer.line_count() as f32 * DEFAULT_FONT_SIZE * 1.6;
        Self {
            font_size: DEFAULT_FONT_SIZE,
            line_height_factor: DEFAULT_LINE_HEIGHT,
            editor_max_width: DEFAULT_EDITOR_WIDTH,
            live_preview: false,
            reading_document: OnceCell::new(),
            focus_handle: cx.focus_handle(),
            buffer,
            composition: Default::default(),
            highlighted,
            line_offsets,
            shaped: Vec::new(),
            content_width: GUTTER_WIDTH,
            content_height,
            shapes_dirty: true,
            scroll_y: 0.0,
            viewport_height: 0.0,
            viewport_origin: point(px(0.0), px(0.0)),
            drag_selecting: false,
            drag_start: None,
            find_query: String::new(),
            find_matches: Vec::new(),
            find_active: None,
        }
    }

    pub fn set_font_size(&mut self, size: f32, cx: &mut Context<Self>) {
        let size = if size.is_finite() {
            size.clamp(12.0, 28.0)
        } else {
            DEFAULT_FONT_SIZE
        };
        if (self.font_size - size).abs() > f32::EPSILON {
            let first_visible_line = self.scroll_y / self.line_height();
            self.font_size = size;
            self.scroll_y = first_visible_line * self.line_height();
            self.content_height = self.buffer.line_count() as f32 * self.line_height();
            self.shapes_dirty = true;
            cx.notify();
        }
    }

    pub fn set_line_height(&mut self, factor: f32, cx: &mut Context<Self>) {
        let factor = if factor.is_finite() {
            factor.clamp(1.2, 2.2)
        } else {
            DEFAULT_LINE_HEIGHT
        };
        if (self.line_height_factor - factor).abs() > f32::EPSILON {
            let first_visible_line = self.scroll_y / self.line_height();
            self.line_height_factor = factor;
            self.scroll_y = first_visible_line * self.line_height();
            self.content_height = self.buffer.line_count() as f32 * self.line_height();
            self.shapes_dirty = true;
            cx.notify();
        }
    }

    pub fn set_editor_width(&mut self, max_width: f32, cx: &mut Context<Self>) {
        let max_width = if max_width.is_finite() {
            max_width.clamp(480.0, 1600.0)
        } else {
            DEFAULT_EDITOR_WIDTH
        };
        if (self.editor_max_width - max_width).abs() > f32::EPSILON {
            self.editor_max_width = max_width;
            cx.notify();
        }
    }

    /// Restore a per-note cursor and scroll offset from a saved session.
    pub fn restore_position(&mut self, cursor: usize, scroll_y: f32, cx: &mut Context<Self>) {
        let cursor = cursor.min(self.buffer.text().len());
        self.buffer.set_cursor(cursor);
        self.scroll_y = if scroll_y.is_finite() {
            scroll_y.max(0.0)
        } else {
            0.0
        };
        self.clamp_scroll();
        cx.notify();
    }

    /// Replace the editor's find query and recompute highlighted matches.
    pub fn set_find_query(&mut self, query: &str, cx: &mut Context<Self>) {
        if self.find_query == query {
            return;
        }
        self.find_query.clear();
        self.find_query.push_str(query);
        self.find_active = None;
        self.refresh_find_matches();
        cx.notify();
    }

    pub fn clear_find(&mut self, cx: &mut Context<Self>) {
        if self.find_query.is_empty() && self.find_matches.is_empty() {
            return;
        }
        self.find_query.clear();
        self.find_matches.clear();
        self.find_active = None;
        cx.notify();
    }

    pub fn find_match_count(&self) -> usize {
        self.find_matches.len()
    }

    pub fn find_active_match(&self) -> Option<usize> {
        self.find_active
    }

    /// Current vertical scroll offset, used to persist a session position.
    pub fn scroll_position(&self) -> f32 {
        self.scroll_y
    }

    /// Select the next/previous match, wrapping at the end of the note.
    pub fn find_next(&mut self, forward: bool, cx: &mut Context<Self>) -> bool {
        if self.find_query.is_empty() {
            self.clear_find(cx);
            return false;
        }
        self.refresh_find_matches();
        if self.find_matches.is_empty() {
            cx.notify();
            return false;
        }
        let selection = self.buffer.selection();
        let active = self
            .find_active
            .filter(|index| self.find_matches.get(*index) == Some(&selection));
        let cursor = match active.and_then(|index| self.find_matches.get(index)) {
            Some(range) if forward => range.end,
            Some(range) => range.start,
            None => self.buffer.cursor(),
        };
        let Some(index) = crate::search::find::next_index(&self.find_matches, cursor, forward)
        else {
            return false;
        };
        self.activate_find_match(index);
        cx.notify();
        true
    }

    /// Replace the selected match, then select the following match.
    pub fn replace_current(&mut self, replacement: &str, cx: &mut Context<Self>) -> bool {
        if self.find_query.is_empty() {
            return false;
        }
        self.refresh_find_matches();
        let selection = self.buffer.selection();
        if !self.find_matches.contains(&selection) {
            self.find_next(true, cx);
            return false;
        }
        let next_cursor = selection.start + replacement.len();
        self.buffer
            .replace_range(selection, replacement, EditKind::Replace);
        self.note_edited(cx);
        self.refresh_find_matches();
        self.find_active = None;
        if let Some(next) = crate::search::find::next_index(&self.find_matches, next_cursor, true) {
            self.activate_find_match(next);
        }
        cx.notify();
        true
    }

    /// Replace every match in one undoable edit and return how many changed.
    pub fn replace_all(&mut self, replacement: &str, cx: &mut Context<Self>) -> usize {
        if self.find_query.is_empty() {
            return 0;
        }
        self.refresh_find_matches();
        if self.find_matches.is_empty() {
            return 0;
        }
        let first = self.find_matches[0].start;
        let replaced =
            self.buffer
                .replace_ranges(&self.find_matches, replacement, EditKind::Replace);
        self.buffer.set_cursor(first);
        self.note_edited(cx);
        self.refresh_find_matches();
        self.find_active = None;
        cx.notify();
        replaced
    }

    fn refresh_find_matches(&mut self) {
        self.find_matches = crate::search::find::find_all(self.buffer.text(), &self.find_query);
        if self
            .find_active
            .is_some_and(|index| index >= self.find_matches.len())
        {
            self.find_active = None;
        }
    }

    fn activate_find_match(&mut self, index: usize) {
        let Some(range) = self.find_matches.get(index).cloned() else {
            return;
        };
        self.find_active = Some(index);
        self.buffer.select(range.start, range.end);
        self.reveal_offset(range.start);
    }

    fn reveal_offset(&mut self, offset: usize) {
        let line = self.line_index_for_offset(offset);
        let top = line as f32 * self.line_height();
        let bottom = top + self.line_height();
        let viewport = self.viewport_height.max(self.line_height() * 3.0);
        if top < self.scroll_y || bottom > self.scroll_y + viewport {
            self.scroll_y = (top - viewport / 2.0).max(0.0);
            self.clamp_scroll();
        }
        self.shapes_dirty = true;
    }

    fn line_height(&self) -> f32 {
        self.font_size * self.line_height_factor
    }

    fn text_x(&self) -> f32 {
        let digits = self.buffer.line_count().max(1).ilog10() + 1;
        GUTTER_WIDTH.max((digits + 2) as f32 * self.font_size * 0.65)
    }

    pub fn text(&self) -> &str {
        self.buffer.text()
    }

    pub fn is_live_preview(&self) -> bool {
        self.live_preview
    }

    pub fn set_live_preview(&mut self, enabled: bool, cx: &mut Context<Self>) {
        if self.live_preview != enabled {
            self.live_preview = enabled;
            self.shapes_dirty = true;
            cx.notify();
        }
    }

    fn projection(&self, index: usize) -> LineProjection {
        let text = self.line_text(index);
        let start = self.line_offsets.get(index).copied().unwrap_or(0);
        let reveal = !self.live_preview
            || reveal_line(
                start..start + text.len(),
                self.buffer.selection(),
                self.buffer.cursor(),
            );
        LineProjection::new(
            text,
            &self.highlighted.get(index).cloned().unwrap_or_default(),
            reveal,
        )
    }

    pub fn is_dirty(&self) -> bool {
        self.buffer.is_dirty()
    }

    pub fn is_composing(&self) -> bool {
        self.composition.range(&self.buffer).is_some()
    }

    pub fn mark_saved(&mut self) {
        self.buffer.mark_saved();
    }

    pub fn reading_document(&self) -> Rc<crate::markdown::reading::ReadingDocument> {
        self.reading_document
            .get_or_init(|| Rc::new(crate::markdown::reading::parse(self.buffer.text())))
            .clone()
    }

    pub fn revision(&self) -> u64 {
        self.buffer.revision()
    }

    pub fn toggle_task(
        &mut self,
        marker: &crate::markdown::reading::TaskMarker,
        expected_revision: u64,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.buffer.revision() != expected_revision {
            return false;
        }
        let Some((range, replacement)) =
            crate::markdown::reading::task_toggle_edit(self.buffer.text(), marker)
        else {
            return false;
        };
        self.buffer
            .replace_range(range, replacement, EditKind::Format);
        self.note_edited(cx);
        true
    }

    /// Replace the document text (e.g. after an external reload).
    pub fn reload(&mut self, text: impl Into<String>) {
        self.composition.clear();
        self.reading_document.take();
        let text = text.into();
        self.buffer.reload(text);
        let (highlighted, line_offsets) = Self::analyze(self.buffer.text());
        self.highlighted = highlighted;
        self.line_offsets = line_offsets;
        self.content_height = self.buffer.line_count() as f32 * self.line_height();
        self.shapes_dirty = true;
        let len = self.buffer.text().len();
        self.buffer
            .select(0, len.min(self.buffer.selection().start));
    }

    pub fn cursor(&self) -> usize {
        self.buffer.cursor()
    }

    pub fn selection(&self) -> Range<usize> {
        self.buffer.selection().clone()
    }

    pub fn word_count(&self) -> usize {
        self.buffer.word_count()
    }

    pub fn char_count(&self) -> usize {
        self.buffer.char_count()
    }

    pub fn line_count(&self) -> usize {
        self.buffer.line_count()
    }

    pub fn line_col(&self, offset: usize) -> (usize, usize) {
        self.buffer.line_col(offset)
    }

    pub fn offset_for_line_col(&self, line: usize, column: usize) -> usize {
        self.buffer.offset_for_line_col(line, column)
    }

    /// Scroll so the given line is at the top of the viewport.
    pub fn scroll_to_line(&mut self, line: usize) {
        self.scroll_y = (line as f32) * self.line_height();
        self.clamp_scroll();
    }

    pub fn reveal_line(&mut self, line: usize) {
        let line = line.min(self.buffer.line_count().saturating_sub(1));
        self.buffer
            .set_cursor(self.buffer.offset_for_line_col(line, 0));
        self.scroll_to_line(line);
    }

    pub fn content_width(&self) -> f32 {
        self.content_width
    }

    pub fn content_height(&self) -> f32 {
        self.content_height
    }

    pub fn scroll_offset(&self) -> f32 {
        self.scroll_y
    }

    fn analyze(text: &str) -> (Vec<HighlightedLine>, Vec<usize>) {
        let highlighted = highlight_document(text);
        let mut line_offsets = vec![0usize];
        for (pos, ch) in text.char_indices() {
            if ch == '\n' {
                line_offsets.push(pos + 1);
            }
        }
        (highlighted, line_offsets)
    }

    fn line_text(&self, index: usize) -> &str {
        let text = self.buffer.text();
        let start = *self.line_offsets.get(index).unwrap_or(&0);
        let mut end = self
            .line_offsets
            .get(index + 1)
            .copied()
            .unwrap_or(text.len())
            .min(text.len());
        if end > start && text.as_bytes().get(end - 1) == Some(&b'\n') {
            end -= 1;
            if end > start && text.as_bytes().get(end - 1) == Some(&b'\r') {
                end -= 1;
            }
        }
        if end < start {
            ""
        } else {
            text[start..end].trim_end_matches(['\r', '\n'])
        }
    }

    fn line_index_for_offset(&self, offset: usize) -> usize {
        let mut line = 0;
        for &next in self.line_offsets.iter().skip(1) {
            if offset < next {
                break;
            }
            line += 1;
        }
        line
    }

    fn clamp_scroll(&mut self) {
        self.scroll_y = self.scroll_y.clamp(0.0, self.content_height);
    }

    /// Map a window point to a utf-8 byte offset into the buffer.
    fn byte_for_point(&self, window: &mut Window, position: Point<Pixels>) -> usize {
        let position = position - self.viewport_origin;
        let line = if self.line_height() > 0.0 {
            ((position.y.to_f64() as f32 + self.scroll_y) / self.line_height()).floor() as usize
        } else {
            0
        }
        .min(self.buffer.line_count().saturating_sub(1));
        let projection = self.projection(line);
        let line_text = projection.text.clone();
        let base_style = window.text_style();
        let base_font = base_style.font();
        let base_color = base_style.color;
        let hl = projection.highlighted.clone();
        let runs = Self::build_runs(&line_text, &hl, base_font, base_color, window);
        let shaped = window.text_system().shape_line(
            line_text.clone().into(),
            px(self.font_size),
            &runs,
            None,
        );
        let x = px(position.x.to_f64() as f32 - self.text_x()).max(px(0.0));
        let byte = shaped.closest_index_for_x(x).min(line_text.len());
        *self.line_offsets.get(line).unwrap_or(&0) + projection.display_to_source(byte)
    }

    fn ensure_shaped(&mut self, window: &mut Window) {
        if !self.shapes_dirty {
            return;
        }
        let base_style = window.text_style();
        let base_font = base_style.font();
        let base_color = base_style.color;
        let mut width = self.text_x();
        for (index, hl) in self.highlighted.iter().enumerate() {
            let line_text: String = self.line_text(index).to_string();
            let runs = Self::build_runs(&line_text, hl, base_font.clone(), base_color, window);
            let line =
                window
                    .text_system()
                    .shape_line(line_text.into(), px(self.font_size), &runs, None);
            width = width.max(line.width.to_f64() as f32 + self.text_x());
        }
        self.content_width = width;
        self.content_height = self.buffer.line_count() as f32 * self.line_height();
        self.shapes_dirty = false;
    }

    fn build_runs(
        text: &str,
        hl: &HighlightedLine,
        base_font: Font,
        base_color: Hsla,
        window: &mut Window,
    ) -> Vec<TextRun> {
        let _ = window;
        let mut runs = Vec::new();
        let mut cursor = 0usize;
        for span in &hl.spans {
            if span.range.start > cursor && span.range.start <= text.len() {
                runs.push(TextRun {
                    len: span.range.start - cursor,
                    font: base_font.clone(),
                    color: base_color,
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                });
            }
            if span.range.end > span.range.start && span.range.end <= text.len() {
                let segment = &text[span.range.clone()];
                let mut font = base_font.clone();
                if span.style.bold {
                    font = font.bold();
                }
                if span.style.italic {
                    font = font.italic();
                }
                let color = role_color(span.style.role);
                let underline = span.style.underline.then_some(UnderlineStyle {
                    color: Some(color),
                    thickness: px(1.0),
                    wavy: false,
                });
                runs.push(TextRun {
                    len: segment.len(),
                    font,
                    color,
                    background_color: if span.style.background {
                        Some(theme::active().code_bg)
                    } else {
                        None
                    },
                    underline,
                    strikethrough: span.style.strike.then_some(gpui::StrikethroughStyle {
                        thickness: px(1.0),
                        color: Some(color),
                    }),
                });
                cursor = span.range.end;
            }
        }
        if cursor < text.len() {
            runs.push(TextRun {
                len: text.len() - cursor,
                font: base_font,
                color: base_color,
                background_color: None,
                underline: None,
                strikethrough: None,
            });
        }
        runs
    }

    /// Recompute highlights and mark shapes stale after any text mutation.
    fn note_edited(&mut self, cx: &mut Context<Self>) {
        self.reading_document.take();
        let text = self.buffer.text();
        let (highlighted, line_offsets) = Self::analyze(text);
        self.highlighted = highlighted;
        self.line_offsets = line_offsets;
        self.content_height = self.buffer.line_count() as f32 * self.line_height();
        self.shapes_dirty = true;
        if !self.find_query.is_empty() {
            self.refresh_find_matches();
        }
        cx.notify();
        cx.emit(EditorEvent::Edited);
    }

    // --- Editing actions ---

    pub(super) fn undo(&mut self, _: &EditorUndo, _window: &mut Window, cx: &mut Context<Self>) {
        if self.buffer.undo() {
            self.note_edited(cx);
        }
    }

    pub(super) fn redo(&mut self, _: &EditorRedo, _window: &mut Window, cx: &mut Context<Self>) {
        if self.buffer.redo() {
            self.note_edited(cx);
        }
    }

    fn insert_newline(
        &mut self,
        _: &EditorInsertNewline,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.buffer.insert_newline();
        self.note_edited(cx);
    }

    fn indent(&mut self, _: &EditorIndent, _window: &mut Window, cx: &mut Context<Self>) {
        self.buffer.indent();
        self.note_edited(cx);
    }

    fn outdent(&mut self, _: &EditorOutdent, _window: &mut Window, cx: &mut Context<Self>) {
        self.buffer.outdent();
        self.note_edited(cx);
    }

    fn toggle_bold(&mut self, _: &EditorToggleBold, _window: &mut Window, cx: &mut Context<Self>) {
        self.buffer.toggle_inline("**", "**");
        self.note_edited(cx);
    }

    fn toggle_italic(
        &mut self,
        _: &EditorToggleItalic,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.buffer.toggle_inline("*", "*");
        self.note_edited(cx);
    }

    fn toggle_code(&mut self, _: &EditorToggleCode, _window: &mut Window, cx: &mut Context<Self>) {
        self.buffer.toggle_inline("`", "`");
        self.note_edited(cx);
    }

    fn move_left(&mut self, _: &EditorMoveLeft, _window: &mut Window, cx: &mut Context<Self>) {
        self.buffer.move_left();
        cx.notify();
    }

    fn move_right(&mut self, _: &EditorMoveRight, _window: &mut Window, cx: &mut Context<Self>) {
        self.buffer.move_right();
        cx.notify();
    }

    fn move_up(&mut self, _: &EditorMoveUp, _window: &mut Window, cx: &mut Context<Self>) {
        let cursor = self.buffer.cursor();
        let (line, col) = self.buffer.line_col(cursor);
        let target = line.saturating_sub(1);
        let offset = self.buffer.offset_for_line_col(target, col);
        self.buffer.set_cursor(offset);
        cx.notify();
    }

    fn move_down(&mut self, _: &EditorMoveDown, _window: &mut Window, cx: &mut Context<Self>) {
        let cursor = self.buffer.cursor();
        let (line, col) = self.buffer.line_col(cursor);
        let target = (line + 1).min(self.buffer.line_count().saturating_sub(1));
        let offset = self.buffer.offset_for_line_col(target, col);
        self.buffer.set_cursor(offset);
        cx.notify();
    }

    fn move_word_left(
        &mut self,
        _: &EditorMoveWordLeft,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.buffer.move_word_left();
        cx.notify();
    }

    fn move_word_right(
        &mut self,
        _: &EditorMoveWordRight,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.buffer.move_word_right();
        cx.notify();
    }

    fn move_home(&mut self, _: &EditorMoveHome, _window: &mut Window, cx: &mut Context<Self>) {
        self.buffer.move_home();
        cx.notify();
    }

    fn move_end(&mut self, _: &EditorMoveEnd, _window: &mut Window, cx: &mut Context<Self>) {
        self.buffer.move_end();
        cx.notify();
    }

    fn select_all(&mut self, _: &EditorSelectAll, _window: &mut Window, cx: &mut Context<Self>) {
        self.buffer.select_all();
        cx.notify();
    }

    fn backspace(&mut self, _: &EditorBackspace, _window: &mut Window, cx: &mut Context<Self>) {
        self.buffer.backspace();
        self.note_edited(cx);
    }

    fn delete_word_backward(
        &mut self,
        _: &EditorDeleteWordBackward,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.buffer.delete_word_backward();
        self.note_edited(cx);
    }

    fn delete_forward(&mut self, _: &EditorDelete, _window: &mut Window, cx: &mut Context<Self>) {
        self.buffer.delete_forward();
        self.note_edited(cx);
    }

    fn copy(&mut self, _: &EditorCopy, _window: &mut Window, cx: &mut Context<Self>) {
        if self.buffer.has_selection() {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.buffer.selected_text().to_string(),
            ));
        }
    }

    fn paste(&mut self, _: &EditorPaste, _window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            self.buffer.insert_text(&text);
            self.note_edited(cx);
        }
    }

    fn cut(&mut self, _: &EditorCut, _window: &mut Window, cx: &mut Context<Self>) {
        if self.buffer.has_selection() {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.buffer.selected_text().to_string(),
            ));
            self.buffer.backspace();
            self.note_edited(cx);
        }
    }

    // --- UTF-16 helpers for the input handler ---

    fn offset_from_utf16(&self, offset: usize) -> usize {
        let mut utf8_offset = 0;
        let mut utf16_count = 0;
        for ch in self.buffer.text().chars() {
            if utf16_count >= offset {
                break;
            }
            utf16_count += ch.len_utf16();
            utf8_offset += ch.len_utf8();
        }
        utf8_offset
    }

    fn offset_to_utf16(&self, offset: usize) -> usize {
        let mut utf16_offset = 0;
        let mut utf8_count = 0;
        for ch in self.buffer.text().chars() {
            if utf8_count >= offset {
                break;
            }
            utf8_count += ch.len_utf8();
            utf16_offset += ch.len_utf16();
        }
        utf16_offset
    }

    fn range_to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.offset_to_utf16(range.start)..self.offset_to_utf16(range.end)
    }

    fn range_from_utf16(&self, range_utf16: &Range<usize>) -> Range<usize> {
        self.offset_from_utf16(range_utf16.start)..self.offset_from_utf16(range_utf16.end)
    }

    // --- Mouse ---

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.composition.clear();
        window.focus(&self.focus_handle);
        let byte = self.byte_for_point(window, event.position);
        if event.modifiers.shift {
            let anchor = self.drag_start.unwrap_or(self.buffer.cursor());
            self.buffer.select(anchor, byte);
        } else {
            self.drag_start = Some(byte);
            self.buffer.set_cursor(byte);
        }
        self.drag_selecting = true;
        cx.notify();
    }

    fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.drag_selecting {
            let byte = self.byte_for_point(window, event.position);
            if let Some(anchor) = self.drag_start {
                self.buffer.select(anchor, byte);
            }
            cx.notify();
        }
    }

    fn on_mouse_up(&mut self, _: &MouseUpEvent, _: &mut Window, _: &mut Context<Self>) {
        self.drag_selecting = false;
    }
}

fn role_color(role: Role) -> Hsla {
    match role {
        Role::Text => theme::active().fg,
        Role::Muted => theme::active().muted,
        Role::Heading => theme::active().fg,
        Role::Accent => theme::active().accent,
        Role::Link => theme::active().link,
        Role::WikiLink => theme::active().wikilink,
        Role::Code => theme::active().code_fg,
        Role::Quote => theme::active().muted,
        Role::Success => theme::active().success,
        Role::Danger => theme::active().danger,
    }
}

impl EntityInputHandler for NoteEditor {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.range_from_utf16(&range_utf16);
        actual_range.replace(self.range_to_utf16(&range));
        Some(self.buffer.text()[range].to_string())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let range = self.buffer.selection();
        Some(UTF16Selection {
            range: self.range_to_utf16(&range),
            reversed: self.buffer.selection_reversed(),
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.composition
            .range(&self.buffer)
            .map(|range| self.range_to_utf16(&range))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.composition.clear();
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16
            .as_ref()
            .map(|range| self.range_from_utf16(range));
        self.composition
            .replace(&mut self.buffer, range, new_text, None, false);
        self.note_edited(cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16
            .as_ref()
            .map(|range| self.range_from_utf16(range));
        self.composition.replace(
            &mut self.buffer,
            range,
            new_text,
            new_selected_range_utf16,
            true,
        );
        self.note_edited(cx);
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let range = self.range_from_utf16(&range_utf16);
        if range.is_empty() {
            return None;
        }
        let line = self.line_index_for_offset(range.start);
        let projection = self.projection(line);
        let line_text = projection.text.clone();
        let base_style = window.text_style();
        let base_font = base_style.font();
        let base_color = base_style.color;
        let hl = projection.highlighted.clone();
        let runs = Self::build_runs(&line_text, &hl, base_font, base_color, window);
        let shaped = window.text_system().shape_line(
            line_text.clone().into(),
            px(self.font_size),
            &runs,
            None,
        );
        let line_start = *self.line_offsets.get(line).unwrap_or(&0);
        let start_in = range.start.saturating_sub(line_start);
        let end_in = range.end.saturating_sub(line_start);
        let x1 = shaped.x_for_index(projection.source_to_display(start_in).min(shaped.len()));
        let x2 = shaped.x_for_index(projection.source_to_display(end_in).min(shaped.len()));
        let top =
            bounds.origin.y.to_f64() as f32 + (line as f32 * self.line_height()) - self.scroll_y;
        Some(Bounds::from_corners(
            point(bounds.origin.x + px(self.text_x()) + x1, px(top)),
            point(
                bounds.origin.x + px(self.text_x()) + x2,
                px(top + self.line_height()),
            ),
        ))
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        window: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let byte = self.byte_for_point(window, point);
        Some(self.offset_to_utf16(byte))
    }
}

struct EditorTextElement {
    editor: Entity<NoteEditor>,
}

struct EditorPrepaint {
    slots: Vec<EditorSlot>,
    viewport: Bounds<Pixels>,
    scroll_y: f32,
    content_height: f32,
}

struct EditorSlot {
    index: usize,
    bounds: Bounds<Pixels>,
    line: ShapedLine,
    projection: LineProjection,
}

impl IntoElement for EditorTextElement {
    type Element = Self;
    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for EditorTextElement {
    type RequestLayoutState = ();
    type PrepaintState = EditorPrepaint;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let (layout_id, state) = self.editor.update(cx, |editor, cx| {
            editor.ensure_shaped(window);
            let mut style = Style::default();
            style.size.width = px(editor.content_width).into();
            style.size.height = px(editor.content_height).into();
            (window.request_layout(style, [], cx), ())
        });
        (layout_id, state)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        self.editor.update(cx, |editor, _cx| {
            editor.viewport_origin = bounds.origin;
            editor.viewport_height = bounds.size.height.to_f64() as f32;
            editor.ensure_shaped(window);
            let scroll_y = editor.scroll_y;
            let viewport = bounds;
            let line_count = editor.buffer.line_count();
            let content_height = line_count as f32 * editor.line_height();

            let first = if editor.line_height() > 0.0 {
                (scroll_y / editor.line_height()).floor() as usize
            } else {
                0
            }
            .min(line_count.saturating_sub(1));
            let last = if editor.line_height() > 0.0 {
                ((scroll_y + viewport.size.height.to_f64() as f32) / editor.line_height()).ceil()
                    as usize
                    + 1
            } else {
                line_count
            }
            .min(line_count);

            let base_style = window.text_style();
            let base_font = base_style.font();
            let base_color = base_style.color;
            let _text = editor.buffer.text();

            let mut slots = Vec::with_capacity(last.saturating_sub(first));
            let mut y = first as f32 * editor.line_height() - scroll_y;
            for index in first..last {
                let projection = editor.projection(index);
                let line_text = projection.text.clone();
                let hl = projection.highlighted.clone();
                let runs =
                    NoteEditor::build_runs(&line_text, &hl, base_font.clone(), base_color, window);
                let line = window.text_system().shape_line(
                    line_text.into(),
                    px(editor.font_size),
                    &runs,
                    None,
                );
                let slot_bounds = Bounds::from_corners(
                    point(viewport.origin.x, viewport.origin.y + px(y)),
                    point(
                        viewport.origin.x + viewport.size.width,
                        viewport.origin.y + px(y + editor.line_height()),
                    ),
                );
                slots.push(EditorSlot {
                    index,
                    bounds: slot_bounds,
                    line,
                    projection,
                });
                y += editor.line_height();
            }

            EditorPrepaint {
                slots,
                viewport,
                scroll_y,
                content_height,
            }
        })
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let font_size = self.editor.read(cx).font_size;
        let line_height = self.editor.read(cx).line_height();
        let text_x = self.editor.read(cx).text_x();
        let focus_handle = self.editor.read(cx).focus_handle.clone();
        window.handle_input(
            &focus_handle,
            ElementInputHandler::new(bounds, self.editor.clone()),
            cx,
        );
        let (
            focused,
            _cursor,
            cursor_line,
            cursor_in_line,
            selection,
            line_offsets,
            buffer_len,
            find_matches,
            find_active,
        ) = {
            let editor = self.editor.read(cx);
            let cursor = editor.cursor();
            let cursor_line = editor.line_index_for_offset(cursor);
            let cursor_in_line =
                cursor.saturating_sub(*editor.line_offsets.get(cursor_line).unwrap_or(&0));
            (
                editor.focus_handle.is_focused(window),
                cursor,
                cursor_line,
                cursor_in_line,
                editor.selection(),
                editor.line_offsets.clone(),
                editor.buffer.text().len(),
                editor.find_matches.clone(),
                editor.find_active,
            )
        };

        for slot in &prepaint.slots {
            let number = format!("{}", slot.index + 1);
            let _base_style = window.text_style();
            let font = font(theme::MONO_FONT);
            let runs = vec![TextRun {
                len: number.len(),
                font,
                color: theme::active().dim,
                background_color: None,
                underline: None,
                strikethrough: None,
            }];
            let number_line =
                window
                    .text_system()
                    .shape_line(number.clone().into(), px(font_size), &runs, None);
            let _ = number_line.paint(
                point(prepaint.viewport.origin.x + px(6.0), slot.bounds.origin.y),
                px(line_height),
                window,
                cx,
            );
        }

        for slot in &prepaint.slots {
            let origin = point(
                prepaint.viewport.origin.x + px(text_x),
                slot.bounds.origin.y,
            );
            let hl = &slot.projection.highlighted;
            let ls = *line_offsets.get(slot.index).unwrap_or(&0);
            let le = line_offsets
                .get(slot.index + 1)
                .copied()
                .unwrap_or(buffer_len);

            // Find/replace match highlights (before selection so the active
            // match remains visible through the selection color). Matches are
            // sorted, so binary-search the first one that can overlap this line
            // instead of scanning every match for every rendered line.
            let first_match = find_matches.partition_point(|range| range.end <= ls);
            for (offset, range) in find_matches[first_match..].iter().enumerate() {
                if range.start >= le {
                    break;
                }
                let index = first_match + offset;
                let start = range.start.max(ls) - ls;
                let end = range.end.min(le) - ls;
                let x1 = slot.line.x_for_index(
                    slot.projection
                        .source_to_display(start)
                        .min(slot.line.len()),
                );
                let x2 = slot
                    .line
                    .x_for_index(slot.projection.source_to_display(end).min(slot.line.len()));
                if x2 <= x1 {
                    continue;
                }
                window.paint_quad(fill(
                    Bounds::from_corners(
                        point(origin.x + x1, slot.bounds.origin.y),
                        point(origin.x + x2, slot.bounds.origin.y + px(line_height)),
                    ),
                    if find_active == Some(index) {
                        theme::active().match_active_bg
                    } else {
                        theme::active().match_bg
                    },
                ));
            }

            // Selection background.
            if selection.start < selection.end {
                let s = selection.start.max(ls);
                let e = selection.end.min(le);
                if s < e {
                    let x1 = slot.line.x_for_index(
                        slot.projection
                            .source_to_display(s - ls)
                            .min(slot.line.len()),
                    );
                    let x2 = slot.line.x_for_index(
                        slot.projection
                            .source_to_display(e - ls)
                            .min(slot.line.len()),
                    );
                    window.paint_quad(fill(
                        Bounds::from_corners(
                            point(origin.x + x1, slot.bounds.origin.y),
                            point(origin.x + x2, slot.bounds.origin.y + px(line_height)),
                        ),
                        theme::active().selection,
                    ));
                }
            }

            // Code backgrounds.
            for span in &hl.spans {
                if span.style.background && span.range.end > span.range.start {
                    let x1 = slot.line.x_for_index(span.range.start.min(slot.line.len()));
                    let x2 = slot.line.x_for_index(span.range.end.min(slot.line.len()));
                    window.paint_quad(fill(
                        Bounds::from_corners(
                            point(origin.x + x1, slot.bounds.origin.y),
                            point(origin.x + x2, slot.bounds.origin.y + px(line_height)),
                        ),
                        theme::active().code_bg,
                    ));
                }
            }

            // Cursor.
            if focused && cursor_line == slot.index {
                let cx_ = slot.line.x_for_index(
                    slot.projection
                        .source_to_display(cursor_in_line)
                        .min(slot.line.len()),
                );
                window.paint_quad(fill(
                    Bounds::from_corners(
                        point(origin.x + cx_, slot.bounds.origin.y + px(2.0)),
                        point(
                            origin.x + cx_ + px(1.5),
                            slot.bounds.origin.y + px(line_height - 4.0),
                        ),
                    ),
                    theme::active().accent,
                ));
            }

            let _ = slot.line.paint(origin, px(line_height), window, cx);
        }

        // Scrollbar thumb.
        let viewport_height = prepaint.viewport.size.height.to_f64() as f32;
        let content_height = prepaint.content_height;
        if content_height > viewport_height {
            let ratio = viewport_height / content_height;
            let thumb_height = (viewport_height * ratio).max(20.0);
            let max_scroll = content_height - viewport_height;
            let thumb_y = if max_scroll > 0.0 {
                (prepaint.scroll_y / max_scroll) * (viewport_height - thumb_height)
            } else {
                0.0
            };
            window.paint_quad(fill(
                Bounds::from_corners(
                    point(
                        prepaint.viewport.origin.x + prepaint.viewport.size.width - px(8.0),
                        prepaint.viewport.origin.y + px(thumb_y),
                    ),
                    point(
                        prepaint.viewport.origin.x + prepaint.viewport.size.width,
                        prepaint.viewport.origin.y + px(thumb_y + thumb_height),
                    ),
                ),
                theme::active().border_strong,
            ));
        }
    }
}

impl Render for NoteEditor {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("note-editor")
            .w_full()
            .h_full()
            .bg(theme::active().bg)
            .text_color(theme::active().fg)
            .key_context("NodusEditor")
            .track_focus(&self.focus_handle)
            .cursor(CursorStyle::IBeam)
            .overflow_hidden()
            .on_action(cx.listener(Self::undo))
            .on_action(cx.listener(Self::redo))
            .on_action(cx.listener(Self::insert_newline))
            .on_action(cx.listener(Self::indent))
            .on_action(cx.listener(Self::outdent))
            .on_action(cx.listener(Self::toggle_bold))
            .on_action(cx.listener(Self::toggle_italic))
            .on_action(cx.listener(Self::toggle_code))
            .on_action(cx.listener(Self::move_left))
            .on_action(cx.listener(Self::move_right))
            .on_action(cx.listener(Self::move_up))
            .on_action(cx.listener(Self::move_down))
            .on_action(cx.listener(Self::move_word_left))
            .on_action(cx.listener(Self::move_word_right))
            .on_action(cx.listener(Self::move_home))
            .on_action(cx.listener(Self::move_end))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::backspace))
            .on_action(cx.listener(Self::delete_word_backward))
            .on_action(cx.listener(Self::delete_forward))
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::cut))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_scroll_wheel(cx.listener(|this, ev: &ScrollWheelEvent, _, cx| {
                let delta = match ev.delta {
                    ScrollDelta::Pixels(p) => p.y.to_f64() as f32,
                    ScrollDelta::Lines(l) => l.y * this.line_height(),
                };
                this.scroll_y = (this.scroll_y + delta).clamp(0.0, this.content_height);
                cx.notify();
            }))
            .child(
                div().w_full().h_full().flex().justify_center().child(
                    div()
                        .w_full()
                        .h_full()
                        .max_w(px(self.editor_max_width))
                        .overflow_hidden()
                        .child(EditorTextElement {
                            editor: cx.entity(),
                        }),
                ),
            )
            .into_any_element()
    }
}
