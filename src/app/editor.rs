//! GPUI source editor view backed by [`NoteBuffer`].
//!
//! The editor is the source of truth for a note's text. Text input flows
//! through [`EntityInputHandler`] (typing, paste, IME), and editing commands
//! (undo, redo, indent, toggles) are bound as actions. Every mutation emits
//! [`EditorEvent::Edited`] so the shell can autosave and re-index.

use std::ops::Range;

use crate::app::actions::*;
use crate::app::live_preview::{PresentedLine, present_line};
use crate::app::theme;
use crate::markdown::{HighlightedLine, Role, highlight_document};
use crate::notes::{EditKind, NoteBuffer};
use crate::persistence::EditorMode;
use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, ElementId, ElementInputHandler, Entity,
    EntityInputHandler, EventEmitter, FocusHandle, Focusable, Font, GlobalElementId, Hsla,
    LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point,
    ScrollDelta, ScrollWheelEvent, ShapedLine, StrikethroughStyle, Style, TextRun, UTF16Selection,
    UnderlineStyle, Window, div, fill, font, point, prelude::*, px,
};

#[derive(Clone, Debug)]
pub enum EditorEvent {
    Edited,
    PositionChanged { cursor: usize, scroll_y: f32 },
    OpenWikiLink(String),
}

impl EventEmitter<EditorEvent> for NoteEditor {}

const FONT_SIZE: f32 = 15.0;
const LINE_HEIGHT: f32 = 24.0;
const GUTTER_WIDTH: f32 = 30.0;
const TEXT_X: f32 = GUTTER_WIDTH;

pub struct NoteEditor {
    focus_handle: FocusHandle,
    buffer: NoteBuffer,
    highlighted: Vec<HighlightedLine>,
    line_offsets: Vec<usize>,
    #[allow(dead_code)]
    shaped: Vec<ShapedLine>,
    content_width: f32,
    content_height: f32,
    shapes_dirty: bool,
    scroll_y: f32,
    drag_selecting: bool,
    drag_start: Option<usize>,
    editor_mode: EditorMode,
    view_origin: (f32, f32),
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
        let content_height = buffer.line_count() as f32 * LINE_HEIGHT;
        Self {
            focus_handle: cx.focus_handle(),
            buffer,
            highlighted,
            line_offsets,
            shaped: Vec::new(),
            content_width: GUTTER_WIDTH,
            content_height,
            shapes_dirty: true,
            scroll_y: 0.0,
            drag_selecting: false,
            drag_start: None,
            editor_mode: EditorMode::LivePreview,
            view_origin: (0.0, 0.0),
        }
    }

    pub fn text(&self) -> &str {
        self.buffer.text()
    }

    pub fn focus_handle(&self) -> FocusHandle {
        self.focus_handle.clone()
    }

    pub fn editor_mode(&self) -> EditorMode {
        self.editor_mode
    }

    pub fn set_editor_mode(&mut self, mode: EditorMode) {
        if self.editor_mode != mode {
            self.editor_mode = mode;
            self.shapes_dirty = true;
        }
    }

    pub fn restore_position(&mut self, cursor: usize, scroll_y: f32) {
        self.buffer.set_cursor(cursor.min(self.buffer.len()));
        self.scroll_y = if scroll_y.is_finite() {
            scroll_y.max(0.0)
        } else {
            0.0
        };
        self.clamp_scroll();
        self.shapes_dirty = true;
    }

    pub fn is_dirty(&self) -> bool {
        self.buffer.is_dirty()
    }

    pub fn mark_saved(&mut self) {
        self.buffer.mark_saved();
    }

    /// Replace the document text (e.g. after an external reload).
    pub fn reload(&mut self, text: impl Into<String>) {
        let text = text.into();
        self.buffer.reload(text);
        let (highlighted, line_offsets) = Self::analyze(self.buffer.text());
        self.highlighted = highlighted;
        self.line_offsets = line_offsets;
        self.content_height = self.buffer.line_count() as f32 * LINE_HEIGHT;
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
        self.scroll_y = (line as f32) * LINE_HEIGHT;
        self.clamp_scroll();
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

    fn presented_line(&self, index: usize) -> PresentedLine {
        let source = self.line_text(index);
        let highlighted = self.highlighted.get(index).cloned().unwrap_or_default();
        let active_line = self.line_index_for_offset(self.buffer.cursor()) == index;
        present_line(
            source,
            &highlighted,
            self.editor_mode == EditorMode::LivePreview,
            active_line,
        )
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
        let line = if LINE_HEIGHT > 0.0 {
            ((position.y.to_f64() as f32 - self.view_origin.1 + self.scroll_y) / LINE_HEIGHT)
                .floor() as usize
        } else {
            0
        }
        .min(self.buffer.line_count().saturating_sub(1));
        let presented = self.presented_line(line);
        let base_style = window.text_style();
        let base_font = base_style.font();
        let base_color = base_style.color;
        let runs = Self::build_runs(
            &presented.text,
            &presented.highlighted,
            base_font,
            base_color,
            window,
        );
        let shaped = window.text_system().shape_line(
            presented.text.clone().into(),
            px(FONT_SIZE),
            &runs,
            None,
        );
        let x = px(position.x.to_f64() as f32 - self.view_origin.0 - TEXT_X).max(px(0.0));
        let byte = shaped.index_for_x(x).unwrap_or(0).min(presented.text.len());
        *self.line_offsets.get(line).unwrap_or(&0) + presented.source_offset(byte)
    }

    fn ensure_shaped(&mut self, window: &mut Window) {
        if !self.shapes_dirty {
            return;
        }
        let base_style = window.text_style();
        let base_font = base_style.font();
        let base_color = base_style.color;
        let mut width = GUTTER_WIDTH;
        for index in 0..self.highlighted.len() {
            let presented = self.presented_line(index);
            let runs = Self::build_runs(
                &presented.text,
                &presented.highlighted,
                base_font.clone(),
                base_color,
                window,
            );
            let line =
                window
                    .text_system()
                    .shape_line(presented.text.into(), px(FONT_SIZE), &runs, None);
            width = width.max(line.width.to_f64() as f32 + TEXT_X);
        }
        self.content_width = width;
        self.content_height = self.buffer.line_count() as f32 * LINE_HEIGHT;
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
                        Some(theme::CODE_BG)
                    } else {
                        None
                    },
                    underline,
                    strikethrough: span.style.strike.then_some(StrikethroughStyle {
                        color: Some(color),
                        thickness: px(1.0),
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
        let text = self.buffer.text();
        let (highlighted, line_offsets) = Self::analyze(text);
        self.highlighted = highlighted;
        self.line_offsets = line_offsets;
        self.content_height = self.buffer.line_count() as f32 * LINE_HEIGHT;
        self.shapes_dirty = true;
        cx.notify();
        cx.emit(EditorEvent::Edited);
        self.emit_position_changed(cx);
    }

    fn emit_position_changed(&self, cx: &mut Context<Self>) {
        cx.emit(EditorEvent::PositionChanged {
            cursor: self.buffer.cursor(),
            scroll_y: self.scroll_y,
        });
    }

    // --- Editing actions ---

    fn undo(&mut self, _: &EditorUndo, _window: &mut Window, cx: &mut Context<Self>) {
        if self.buffer.undo() {
            self.note_edited(cx);
        }
    }

    fn redo(&mut self, _: &EditorRedo, _window: &mut Window, cx: &mut Context<Self>) {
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
        self.shapes_dirty = true;
        cx.notify();
        self.emit_position_changed(cx);
    }

    fn move_right(&mut self, _: &EditorMoveRight, _window: &mut Window, cx: &mut Context<Self>) {
        self.buffer.move_right();
        self.shapes_dirty = true;
        cx.notify();
        self.emit_position_changed(cx);
    }

    fn move_up(&mut self, _: &EditorMoveUp, _window: &mut Window, cx: &mut Context<Self>) {
        let cursor = self.buffer.cursor();
        let (line, col) = self.buffer.line_col(cursor);
        let target = line.saturating_sub(1);
        let offset = self.buffer.offset_for_line_col(target, col);
        self.buffer.set_cursor(offset);
        self.shapes_dirty = true;
        cx.notify();
        self.emit_position_changed(cx);
    }

    fn move_down(&mut self, _: &EditorMoveDown, _window: &mut Window, cx: &mut Context<Self>) {
        let cursor = self.buffer.cursor();
        let (line, col) = self.buffer.line_col(cursor);
        let target = (line + 1).min(self.buffer.line_count().saturating_sub(1));
        let offset = self.buffer.offset_for_line_col(target, col);
        self.buffer.set_cursor(offset);
        self.shapes_dirty = true;
        cx.notify();
        self.emit_position_changed(cx);
    }

    fn move_word_left(
        &mut self,
        _: &EditorMoveWordLeft,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.buffer.move_word_left();
        self.shapes_dirty = true;
        cx.notify();
        self.emit_position_changed(cx);
    }

    fn move_word_right(
        &mut self,
        _: &EditorMoveWordRight,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.buffer.move_word_right();
        self.shapes_dirty = true;
        cx.notify();
        self.emit_position_changed(cx);
    }

    fn move_home(&mut self, _: &EditorMoveHome, _window: &mut Window, cx: &mut Context<Self>) {
        self.buffer.move_home();
        self.shapes_dirty = true;
        cx.notify();
        self.emit_position_changed(cx);
    }

    fn move_end(&mut self, _: &EditorMoveEnd, _window: &mut Window, cx: &mut Context<Self>) {
        self.buffer.move_end();
        self.shapes_dirty = true;
        cx.notify();
        self.emit_position_changed(cx);
    }

    fn select_all(&mut self, _: &EditorSelectAll, _window: &mut Window, cx: &mut Context<Self>) {
        self.buffer.select_all();
        self.shapes_dirty = true;
        cx.notify();
        self.emit_position_changed(cx);
    }

    fn backspace(&mut self, _: &EditorBackspace, _window: &mut Window, cx: &mut Context<Self>) {
        self.buffer.backspace();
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
        window.focus(&self.focus_handle);
        let line = if LINE_HEIGHT > 0.0 {
            ((event.position.y.to_f64() as f32 - self.view_origin.1 + self.scroll_y) / LINE_HEIGHT)
                .floor() as usize
        } else {
            0
        }
        .min(self.buffer.line_count().saturating_sub(1));
        let presented = self.presented_line(line);
        let base_style = window.text_style();
        let runs = Self::build_runs(
            &presented.text,
            &presented.highlighted,
            base_style.font(),
            base_style.color,
            window,
        );
        let shaped = window.text_system().shape_line(
            presented.text.clone().into(),
            px(FONT_SIZE),
            &runs,
            None,
        );
        let x = px(event.position.x.to_f64() as f32 - self.view_origin.0 - TEXT_X).max(px(0.0));
        let display_byte = shaped.index_for_x(x).unwrap_or(0).min(presented.text.len());

        if self.editor_mode == EditorMode::LivePreview
            && let Some(task) = &presented.task
            && task.display.contains(&display_byte)
        {
            let replacement = if task.checked { "[ ]" } else { "[x]" };
            let line_start = *self.line_offsets.get(line).unwrap_or(&0);
            self.buffer.replace_range(
                (line_start + task.source.start)..(line_start + task.source.end),
                replacement,
                EditKind::Replace,
            );
            self.note_edited(cx);
            return;
        }

        let link_modifier = if cfg!(target_os = "macos") {
            event.modifiers.platform
        } else {
            event.modifiers.control
        };
        if self.editor_mode == EditorMode::LivePreview
            && link_modifier
            && let Some(link) = presented
                .wiki_links
                .iter()
                .find(|link| link.display.contains(&display_byte))
        {
            cx.emit(EditorEvent::OpenWikiLink(link.target.clone()));
            return;
        }

        let byte =
            *self.line_offsets.get(line).unwrap_or(&0) + presented.source_offset(display_byte);
        if event.modifiers.shift {
            let anchor = self.drag_start.unwrap_or(self.buffer.cursor());
            self.buffer.select(anchor, byte);
        } else {
            self.drag_start = Some(byte);
            self.buffer.set_cursor(byte);
        }
        self.drag_selecting = true;
        self.shapes_dirty = true;
        cx.notify();
        self.emit_position_changed(cx);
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
            self.shapes_dirty = true;
            cx.notify();
            self.emit_position_changed(cx);
        }
    }

    fn on_mouse_up(&mut self, _: &MouseUpEvent, _: &mut Window, _: &mut Context<Self>) {
        self.drag_selecting = false;
    }
}

fn role_color(role: Role) -> Hsla {
    match role {
        Role::Text => theme::FG,
        Role::Muted => theme::MUTED,
        Role::Heading => theme::FG,
        Role::Accent => theme::ACCENT,
        Role::Link => theme::LINK,
        Role::WikiLink => theme::WIKILINK,
        Role::Code => theme::CODE_FG,
        Role::Quote => theme::MUTED,
        Role::Success => theme::SUCCESS,
        Role::Danger => theme::DANGER,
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
        None
    }

    fn unmark_text(&mut self, _: &mut Window, _: &mut Context<Self>) {}

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16
            .as_ref()
            .map(|range_utf16| self.range_from_utf16(range_utf16))
            .unwrap_or_else(|| self.buffer.selection());

        let clean = new_text.to_string();
        let kind = if clean.is_empty() {
            EditKind::Delete
        } else if range.is_empty() {
            EditKind::Insert
        } else {
            EditKind::Replace
        };
        self.buffer.replace_range(range, &clean, kind);
        self.note_edited(cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        _new_selected_range_utf16: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16
            .as_ref()
            .map(|range_utf16| self.range_from_utf16(range_utf16))
            .unwrap_or_else(|| self.buffer.selection());
        self.buffer
            .replace_range(range, new_text, EditKind::Replace);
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
        let presentation = self.presented_line(line);
        let base_style = window.text_style();
        let runs = Self::build_runs(
            &presentation.text,
            &presentation.highlighted,
            base_style.font(),
            base_style.color,
            window,
        );
        let shaped = window.text_system().shape_line(
            presentation.text.clone().into(),
            px(FONT_SIZE),
            &runs,
            None,
        );
        let line_start = *self.line_offsets.get(line).unwrap_or(&0);
        let start_in = presentation.display_offset(range.start.saturating_sub(line_start));
        let end_in = presentation.display_offset(range.end.saturating_sub(line_start));
        let x1 = shaped.x_for_index(start_in.min(shaped.len()));
        let x2 = shaped.x_for_index(end_in.min(shaped.len()));
        let top = bounds.origin.y.to_f64() as f32 + (line as f32 * LINE_HEIGHT) - self.scroll_y;
        Some(Bounds::from_corners(
            point(bounds.origin.x + px(TEXT_X) + x1, px(top)),
            point(bounds.origin.x + px(TEXT_X) + x2, px(top + LINE_HEIGHT)),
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
    presentation: PresentedLine,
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
            editor.ensure_shaped(window);
            let scroll_y = editor.scroll_y;
            let viewport = bounds;
            editor.view_origin = (
                viewport.origin.x.to_f64() as f32,
                viewport.origin.y.to_f64() as f32,
            );
            let line_count = editor.buffer.line_count();
            let content_height = line_count as f32 * LINE_HEIGHT;

            let first = if LINE_HEIGHT > 0.0 {
                (scroll_y / LINE_HEIGHT).floor() as usize
            } else {
                0
            }
            .min(line_count.saturating_sub(1));
            let last = if LINE_HEIGHT > 0.0 {
                ((scroll_y + viewport.size.height.to_f64() as f32) / LINE_HEIGHT).ceil() as usize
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
            let mut y = first as f32 * LINE_HEIGHT - scroll_y;
            for index in first..last {
                let presentation = editor.presented_line(index);
                let runs = NoteEditor::build_runs(
                    &presentation.text,
                    &presentation.highlighted,
                    base_font.clone(),
                    base_color,
                    window,
                );
                let line = window.text_system().shape_line(
                    presentation.text.clone().into(),
                    px(FONT_SIZE),
                    &runs,
                    None,
                );
                let slot_bounds = Bounds::from_corners(
                    point(viewport.origin.x, viewport.origin.y + px(y)),
                    point(
                        viewport.origin.x + viewport.size.width,
                        viewport.origin.y + px(y + LINE_HEIGHT),
                    ),
                );
                slots.push(EditorSlot {
                    index,
                    bounds: slot_bounds,
                    line,
                    presentation,
                });
                y += LINE_HEIGHT;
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
        let focus_handle = self.editor.read(cx).focus_handle.clone();
        window.handle_input(
            &focus_handle,
            ElementInputHandler::new(bounds, self.editor.clone()),
            cx,
        );
        let (focused, _cursor, cursor_line, cursor_in_line, selection, line_offsets, buffer_len) = {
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
            )
        };

        for slot in &prepaint.slots {
            let number = format!("{}", slot.index + 1);
            let _base_style = window.text_style();
            let font = font(theme::MONO_FONT);
            let runs = vec![TextRun {
                len: number.len(),
                font,
                color: theme::DIM,
                background_color: None,
                underline: None,
                strikethrough: None,
            }];
            let number_line =
                window
                    .text_system()
                    .shape_line(number.clone().into(), px(FONT_SIZE), &runs, None);
            let _ = number_line.paint(
                point(prepaint.viewport.origin.x + px(6.0), slot.bounds.origin.y),
                px(LINE_HEIGHT),
                window,
                cx,
            );
        }

        for slot in &prepaint.slots {
            let origin = point(
                prepaint.viewport.origin.x + px(TEXT_X),
                slot.bounds.origin.y,
            );
            let hl = slot.presentation.highlighted.clone();

            // Selection background.
            if selection.start < selection.end {
                let ls = *line_offsets.get(slot.index).unwrap_or(&0);
                let le = line_offsets
                    .get(slot.index + 1)
                    .copied()
                    .unwrap_or(buffer_len);
                let s = selection.start.max(ls);
                let e = selection.end.min(le);
                if s < e {
                    let x1 = slot.line.x_for_index(
                        slot.presentation
                            .display_offset(s - ls)
                            .min(slot.line.len()),
                    );
                    let x2 = slot.line.x_for_index(
                        slot.presentation
                            .display_offset(e - ls)
                            .min(slot.line.len()),
                    );
                    window.paint_quad(fill(
                        Bounds::from_corners(
                            point(origin.x + x1, slot.bounds.origin.y),
                            point(origin.x + x2, slot.bounds.origin.y + px(LINE_HEIGHT)),
                        ),
                        theme::SELECTION,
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
                            point(origin.x + x2, slot.bounds.origin.y + px(LINE_HEIGHT)),
                        ),
                        theme::CODE_BG,
                    ));
                }
            }

            // Cursor.
            if focused && cursor_line == slot.index {
                let cx_ = slot.line.x_for_index(cursor_in_line.min(slot.line.len()));
                window.paint_quad(fill(
                    Bounds::from_corners(
                        point(origin.x + cx_, slot.bounds.origin.y + px(2.0)),
                        point(
                            origin.x + cx_ + px(1.5),
                            slot.bounds.origin.y + px(LINE_HEIGHT - 4.0),
                        ),
                    ),
                    theme::ACCENT,
                ));
            }

            let _ = slot.line.paint(origin, px(LINE_HEIGHT), window, cx);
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
                theme::BORDER_STRONG,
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
            .bg(theme::BG)
            .text_color(theme::FG)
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
                    ScrollDelta::Lines(l) => l.y * LINE_HEIGHT,
                };
                this.scroll_y = (this.scroll_y + delta).clamp(0.0, this.content_height);
                cx.notify();
                this.emit_position_changed(cx);
            }))
            .child(EditorTextElement {
                editor: cx.entity(),
            })
            .into_any_element()
    }
}
