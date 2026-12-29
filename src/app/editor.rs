//! GPUI source editor view backed by [`NoteBuffer`].
//!
//! The editor is the source of truth for a note's text. Text input flows
//! through [`EntityInputHandler`] (typing, paste, IME), and editing commands
//! (undo, redo, indent, toggles) are bound as actions. Every mutation emits
//! [`EditorEvent::Edited`] so the shell can autosave and re-index.

#[path = "editor_writing.rs"]
mod writing;

use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use crate::app::actions::*;
use crate::app::{
    theme,
    typography::{self, Metrics, caret_position, range_bounds},
};
use crate::markdown::highlight::{HighlightCache, LineChange};
use crate::markdown::live_preview::{LineProjection, reveal_line};
use crate::markdown::{HighlightedLine, Role};
use crate::notes::{BufferEpoch, EditKind, NoteBuffer, TextChanges};
use crate::preferences::{DEFAULT_EDITOR_WIDTH, DEFAULT_FONT_SIZE, DEFAULT_LINE_HEIGHT};
use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, ElementId, ElementInputHandler, Entity,
    EntityInputHandler, EventEmitter, FocusHandle, Focusable, Font, GlobalElementId, Hsla,
    LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point,
    ScrollDelta, ScrollWheelEvent, Style, TextAlign, TextRun, UTF16Selection, UnderlineStyle,
    Window, WrappedLine, div, fill, font, point, prelude::*, px,
};

#[derive(Clone, Debug)]
pub enum EditorEvent {
    Edited,
    Suggest(crate::notes::writing::Request),
    CreateLinkedNote {
        title: String,
        request: crate::notes::writing::Request,
        revision: u64,
    },
    PasteImage(gpui::Image),
    ContextMenu(Point<Pixels>),
}

impl EventEmitter<EditorEvent> for NoteEditor {}

const GUTTER_WIDTH: f32 = 30.0;
const SCROLLBAR_SPACE: f32 = 10.0;

#[derive(Clone, Copy)]
enum ScrollTarget {
    Line(usize),
    Offset(usize),
}

#[derive(Clone, Copy)]
struct LineMeasurement {
    height: f32,
    width: f32,
    revealed: bool,
}

pub struct NoteEditor {
    font_size: f32,
    line_height_factor: f32,
    editor_max_width: f32,
    live_preview: bool,
    reading_cache: crate::markdown::reading::ReadingCache,
    focus_handle: FocusHandle,
    buffer: NoteBuffer,
    composition: crate::notes::composition::Composition,
    highlighted: HighlightCache,
    line_offsets: Arc<Vec<usize>>,
    highlighted_revision: u64,
    highlighted_epoch: BufferEpoch,
    recovery_changes: Option<TextChanges>,

    content_width: f32,
    content_height: f32,
    shapes_dirty: bool,
    layout_dirty: bool,
    measurements: Vec<Option<LineMeasurement>>,
    layout_anchor: Option<(usize, f32)>,
    layout_measurement_count: u64,
    // A source line can span several visual rows. The last entry is the
    // bottom of the document, so each height is a difference of two tops.
    line_tops: Vec<f32>,
    revealed: Range<usize>,
    wrap_width: Pixels,
    scroll_target: Option<ScrollTarget>,
    last_cursor: Option<usize>,
    scroll_y: f32,
    viewport_height: f32,
    viewport_origin: Point<Pixels>,
    drag_selecting: bool,
    drag_start: Option<usize>,
    find_query: String,
    find_options: crate::search::find::FindOptions,
    find_initial_selection: Range<usize>,
    find_matches: Arc<Vec<Range<usize>>>,
    find_cache: crate::search::find::FindCache,
    find_active: Option<usize>,
    writing: writing::State,
}

impl Focusable for NoteEditor {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

/// UI-independent preparation for opening a note on a worker.
pub(super) struct PreparedEditor {
    buffer: NoteBuffer,
    highlighted: HighlightCache,
}

impl PreparedEditor {
    pub(super) fn new(text: String) -> Self {
        let buffer = NoteBuffer::new(text);
        let highlighted = HighlightCache::new(buffer.text());
        Self {
            buffer,
            highlighted,
        }
    }
}

impl NoteEditor {
    pub fn new(text: impl Into<String>, cx: &mut Context<Self>) -> Self {
        Self::from_prepared(PreparedEditor::new(text.into()), cx)
    }

    pub(super) fn from_prepared(prepared: PreparedEditor, cx: &mut Context<Self>) -> Self {
        let PreparedEditor {
            mut buffer,
            highlighted,
        } = prepared;
        let changes = buffer.take_changes();
        let line_offsets = highlighted.offsets().clone();
        let measurements = vec![None; highlighted.len()];
        let content_height = buffer.line_count() as f32
            * Metrics::prose(DEFAULT_FONT_SIZE, DEFAULT_LINE_HEIGHT)
                .code()
                .height;
        Self {
            font_size: DEFAULT_FONT_SIZE,
            line_height_factor: DEFAULT_LINE_HEIGHT,
            editor_max_width: DEFAULT_EDITOR_WIDTH,
            live_preview: false,
            reading_cache: Default::default(),
            focus_handle: cx.focus_handle(),
            buffer,
            composition: Default::default(),
            highlighted,
            line_offsets,
            highlighted_revision: changes.after_revision(),
            highlighted_epoch: changes.epoch().clone(),
            recovery_changes: None,

            content_width: GUTTER_WIDTH,
            content_height,
            shapes_dirty: true,
            layout_dirty: true,
            measurements,
            layout_anchor: None,
            layout_measurement_count: 0,
            line_tops: Vec::new(),
            revealed: 0..0,
            wrap_width: px(DEFAULT_EDITOR_WIDTH),
            scroll_target: None,
            last_cursor: None,
            scroll_y: 0.0,
            viewport_height: 0.0,
            viewport_origin: point(px(0.0), px(0.0)),
            drag_selecting: false,
            drag_start: None,
            find_query: String::new(),
            find_options: Default::default(),
            find_initial_selection: 0..0,
            find_matches: Arc::default(),
            find_cache: Default::default(),
            find_active: None,
            writing: Default::default(),
        }
    }

    pub fn set_font_size(&mut self, size: f32, cx: &mut Context<Self>) {
        let size = if size.is_finite() {
            size.clamp(12.0, 28.0)
        } else {
            DEFAULT_FONT_SIZE
        };
        if (self.font_size - size).abs() > f32::EPSILON {
            self.font_size = size;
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
            self.line_height_factor = factor;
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
        self.last_cursor = Some(self.cursor());
        self.scroll_target = None;
        self.layout_anchor = None;
        cx.notify();
    }

    /// Replace the editor's find query and recompute highlighted matches.
    pub fn begin_find(&mut self) {
        self.find_initial_selection = self.buffer.selection();
        self.find_options.selection = None;
    }

    pub fn find_options(&self) -> &crate::search::find::FindOptions {
        &self.find_options
    }

    pub fn find_error(&self) -> Option<&str> {
        self.find_cache.error()
    }

    pub fn toggle_find_option(&mut self, option: usize, cx: &mut Context<Self>) {
        match option {
            0 => self.find_options.match_case = !self.find_options.match_case,
            1 => self.find_options.whole_word = !self.find_options.whole_word,
            2 => {
                self.find_options.selection = if self.find_options.selection.is_some() {
                    None
                } else {
                    Some(self.find_initial_selection.clone())
                }
            }
            3 => self.find_options.regex = !self.find_options.regex,
            _ => return,
        }
        self.find_active = None;
        self.refresh_find_matches();
        cx.notify();
    }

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
        self.find_matches = Arc::default();
        self.find_cache = Default::default();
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
        let next = if let Some(index) = active {
            Some(if forward {
                (index + 1) % self.find_matches.len()
            } else {
                (index + self.find_matches.len() - 1) % self.find_matches.len()
            })
        } else {
            crate::search::find::next_index(&self.find_matches, cursor, forward)
        };
        let Some(index) = next else {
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
        let Ok(Some((range, replacement, _))) = crate::search::find::replacement_edit(
            self.buffer.text(),
            &self.find_query,
            &self.find_options,
            std::slice::from_ref(&selection),
            replacement,
        ) else {
            return self.find_next(true, cx);
        };
        let next_cursor = selection.start + replacement.len();
        self.buffer
            .replace_range(range, &replacement, EditKind::Replace);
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
        let Ok(Some((range, text, replaced))) = crate::search::find::replacement_edit(
            self.buffer.text(),
            &self.find_query,
            &self.find_options,
            &self.find_matches,
            replacement,
        ) else {
            return 0;
        };
        self.buffer.begin_undo_group();
        self.buffer.replace_range(range, &text, EditKind::Replace);
        self.buffer.end_undo_group();
        self.buffer.set_cursor(first);
        self.note_edited(cx);
        self.refresh_find_matches();
        self.find_active = None;
        cx.notify();
        replaced
    }

    fn refresh_find_matches(&mut self) {
        self.find_matches = self.find_cache.matches_with_options(
            self.buffer.text(),
            self.buffer.revision(),
            &self.find_query,
            &self.find_options,
        );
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
        self.scroll_target = Some(ScrollTarget::Offset(range.start));
    }

    fn metrics(&self) -> Metrics {
        let prose = Metrics::prose(self.font_size, self.line_height_factor);
        if self.live_preview {
            prose
        } else {
            prose.code()
        }
    }

    fn line_height(&self) -> f32 {
        self.metrics().height
    }

    fn line_metrics(&self, index: usize) -> Metrics {
        let metrics = self.metrics();
        if !self.live_preview {
            return metrics;
        }
        match self.highlighted[index].base.role {
            Role::Code => metrics.code(),
            Role::Heading => {
                let level = self
                    .line_text(index)
                    .trim_start()
                    .bytes()
                    .take_while(|&b| b == b'#')
                    .count();
                metrics.heading(level as u8)
            }
            _ => metrics,
        }
    }

    fn text_x(&self) -> f32 {
        if self.live_preview {
            return 0.0;
        }
        let digits = self.line_offsets.len().max(1).ilog10() + 1;
        GUTTER_WIDTH.max((digits + 2) as f32 * self.font_size * 0.65)
    }

    pub fn text(&self) -> &str {
        self.buffer.text()
    }

    pub(crate) fn source_snapshot(&self) -> Vec<Arc<String>> {
        self.highlighted.source_snapshot()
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

    pub(super) fn mark_saved_if_revision(&mut self, revision: u64) -> bool {
        !self.is_composing() && self.buffer.mark_saved_if_revision(revision)
    }

    pub(crate) fn reading_block_for_offset(&self, offset: usize) -> usize {
        self.reading_cache
            .block_for_offset(self.text(), self.revision(), offset)
    }

    pub(crate) fn reveal_source_offset(&mut self, offset: usize, cx: &mut Context<Self>) {
        self.buffer.set_cursor(offset);
        self.scroll_target = Some(ScrollTarget::Line(self.buffer.line_col(self.cursor()).0));
        self.dismiss_writing(cx);
        cx.notify();
    }

    pub fn reading_document(&self) -> Rc<crate::markdown::reading::ReadingDocument> {
        self.reading_cache
            .document(self.buffer.text(), self.revision())
    }

    pub fn load_more_reading(&self) -> bool {
        self.reading_cache
            .load_more(self.buffer.text(), self.revision())
    }

    pub fn reading_heading(&self, heading: &str) -> Option<usize> {
        self.reading_cache
            .heading(self.buffer.text(), self.revision(), heading)
    }

    pub fn reading_lines(&self) -> usize {
        self.reading_cache.loaded_lines()
    }

    pub fn reading_matches(&self, query: &str) -> Rc<Vec<crate::markdown::reading::ReadingMatch>> {
        self.reading_cache
            .matches(self.buffer.text(), self.revision(), query)
    }

    pub fn restore_reading_lines(&self, lines: usize) {
        self.reading_cache.restore_loaded_lines(lines);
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
        let text = text.into();
        self.buffer.reload(text);
        self.highlighted.update(self.buffer.text());
        self.line_offsets = self.highlighted.offsets().clone();
        let changes = self.buffer.take_changes();
        self.highlighted_revision = changes.after_revision();
        self.highlighted_epoch = changes.epoch().clone();
        self.recovery_changes = None;
        self.measurements = vec![None; self.highlighted.len()];
        self.layout_dirty = true;
        self.layout_anchor = None;
        self.shapes_dirty = true;
        // The buffer reload already restores a collapsed, UTF-8-safe cursor.
        self.find_initial_selection = 0..0;
        if self.find_options.selection.is_some() {
            self.find_options.selection = Some(0..0);
        }
        self.refresh_find_matches();
    }

    pub fn cursor(&self) -> usize {
        self.buffer.cursor()
    }

    pub(crate) fn take_recovery_changes(&mut self) -> TextChanges {
        self.recovery_changes
            .take()
            .unwrap_or_else(|| self.buffer.take_changes())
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
        self.line_offsets.len()
    }

    pub fn line_col(&self, offset: usize) -> (usize, usize) {
        self.buffer.line_col(offset)
    }

    pub fn offset_for_line_col(&self, line: usize, column: usize) -> usize {
        self.buffer.offset_for_line_col(line, column)
    }

    /// Scroll so the given line is at the top of the viewport.
    pub fn scroll_to_line(&mut self, line: usize) {
        self.scroll_target = Some(ScrollTarget::Line(line));
    }

    pub fn reveal_line(&mut self, line: usize) {
        let line = line.min(self.buffer.line_count().saturating_sub(1));
        self.buffer
            .set_cursor(self.buffer.offset_for_line_col(line, 0));
        self.scroll_to_line(line);
    }

    /// Reveal a workspace search match in source mode without editing text.
    pub fn reveal_search_match(
        &mut self,
        note: &crate::notes::NoteId,
        query: &str,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(range) = crate::search::body_match_for_note(self.buffer.text(), query, note)
        else {
            return false;
        };
        self.set_live_preview(false, cx);
        self.composition.clear();
        self.scroll_target = Some(ScrollTarget::Offset(range.start));
        self.buffer.select(range.start, range.end);
        cx.notify();
        true
    }

    pub fn content_width(&self) -> f32 {
        self.content_width
    }

    pub fn content_height(&self) -> f32 {
        self.content_height
    }

    pub fn layout_measurement_count(&self) -> u64 {
        self.layout_measurement_count
    }

    pub fn last_highlighted_lines(&self) -> usize {
        self.highlighted.last_reparsed_lines()
    }

    pub fn scroll_offset(&self) -> f32 {
        self.scroll_y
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
        self.line_offsets
            .partition_point(|&start| start <= offset)
            .saturating_sub(1)
    }

    fn line_at_y(&self, y: f32) -> usize {
        self.line_tops
            .partition_point(|&top| top <= y)
            .saturating_sub(1)
            .min(self.line_count().saturating_sub(1))
    }

    fn line_top(&self, index: usize) -> f32 {
        self.line_tops
            .get(index)
            .copied()
            .unwrap_or_else(|| index as f32 * self.line_height())
    }

    fn clamp_scroll(&mut self) {
        self.scroll_y = self
            .scroll_y
            .clamp(0.0, (self.content_height - self.viewport_height).max(0.0));
    }

    /// Hit testing uses the same projected text, font runs and wrap boundaries as paint.
    fn byte_for_point(&self, window: &Window, position: Point<Pixels>) -> usize {
        let position = position - self.viewport_origin;
        let y = f32::from(position.y) + self.scroll_y;
        if y >= self.content_height {
            return self.buffer.text().len();
        }
        let index = self.line_at_y(y);
        let projection = self.projection(index);
        let line = self.shape(index, &projection, window);
        let point = point(
            position.x - px(self.text_x()),
            px((y - self.line_top(index)).max(0.0)),
        );
        let byte = line
            .closest_index_for_position(point, px(self.line_metrics(index).height))
            .unwrap_or_else(|boundary| boundary);
        self.line_offsets[index] + projection.display_to_source(byte)
    }

    fn offset_position(&self, offset: usize, window: &Window) -> (Point<Pixels>, Pixels) {
        let index = self.line_index_for_offset(offset);
        let projection = self.projection(index);
        let line = self.shape(index, &projection, window);
        let height = px(self.line_metrics(index).height);
        let byte = projection.source_to_display(offset - self.line_offsets[index]);
        let row = caret_position(&line, byte, height);
        let origin = self.viewport_origin
            + point(px(self.text_x()), px(self.line_top(index) - self.scroll_y));
        (origin + row, height)
    }

    fn layout_lines(&mut self, window: &Window, viewport: Bounds<Pixels>) {
        self.viewport_origin = viewport.origin;
        self.viewport_height = f32::from(viewport.size.height);
        let width = (viewport.size.width - px(self.text_x() + SCROLLBAR_SPACE)).max(px(1.0));
        let selection = self.buffer.selection();
        let revealed = if self.live_preview {
            self.line_index_for_offset(selection.start)
                ..self.line_index_for_offset(selection.end) + 1
        } else {
            0..0
        };
        let rebuild = self.shapes_dirty || self.wrap_width != width;
        if rebuild || self.layout_dirty || self.revealed != revealed {
            let anchor = self.layout_anchor.take().or_else(|| {
                if self.line_tops.is_empty() {
                    return None;
                }
                let index = self.line_at_y(self.scroll_y);
                let top = self.line_top(index);
                let height = self.line_top(index + 1) - top;
                Some((
                    index,
                    if height > 0.0 {
                        ((self.scroll_y - top) / height).clamp(0.0, 1.0)
                    } else {
                        0.0
                    },
                ))
            });
            self.wrap_width = width;
            let mut tops = Vec::with_capacity(self.line_count() + 1);
            let mut y = 0.0;
            let mut max_width = self.text_x();
            for index in 0..self.line_count() {
                tops.push(y);
                let reveal = revealed.contains(&index);
                let cached = self.measurements[index]
                    .filter(|measurement| !rebuild && measurement.revealed == reveal);
                let measurement = if let Some(measurement) = cached {
                    measurement
                } else {
                    self.layout_measurement_count = self.layout_measurement_count.saturating_add(1);
                    let metrics = self.line_metrics(index);
                    let (height, width) = if self.line_text(index).is_empty() {
                        (metrics.height, self.text_x())
                    } else {
                        let line = self.shape(index, &self.projection(index), window);
                        (
                            f32::from(line.size(px(metrics.height)).height),
                            f32::from(line.width()) + self.text_x(),
                        )
                    };
                    let measurement = LineMeasurement {
                        height,
                        width,
                        revealed: reveal,
                    };
                    self.measurements[index] = Some(measurement);
                    measurement
                };
                y += measurement.height;
                max_width = max_width.max(measurement.width);
            }
            tops.push(y);
            if let Some((index, fraction)) = anchor {
                let index = index.min(self.line_count().saturating_sub(1));
                self.scroll_y = tops[index] + fraction * (tops[index + 1] - tops[index]);
            }
            self.line_tops = tops;
            self.content_height = y;
            self.content_width = max_width;
            self.revealed = revealed;
            self.shapes_dirty = false;
            self.layout_dirty = false;
        }

        let cursor = self.cursor();
        let moved = self
            .last_cursor
            .replace(cursor)
            .is_some_and(|old| old != cursor);
        let target = self
            .scroll_target
            .take()
            .or_else(|| moved.then_some(ScrollTarget::Offset(cursor)));
        match target {
            Some(ScrollTarget::Line(index)) => {
                self.scroll_y = self.line_top(index.min(self.line_count().saturating_sub(1)));
            }
            Some(ScrollTarget::Offset(offset)) => {
                let (position, height) = self.offset_position(offset, window);
                let top = f32::from(position.y - self.viewport_origin.y);
                let bottom = top + f32::from(height);
                if top < 0.0 {
                    self.scroll_y += top;
                } else if bottom > self.viewport_height {
                    self.scroll_y += bottom - self.viewport_height;
                }
            }
            None => {}
        }
        self.clamp_scroll();
    }

    fn shape(&self, index: usize, projection: &LineProjection, window: &Window) -> WrappedLine {
        let metrics = self.line_metrics(index);
        let base_font = metrics.face(
            !self.live_preview || projection.highlighted.base.role == Role::Code,
            metrics.weight,
        );
        let runs = Self::build_runs(
            &projection.text,
            &projection.highlighted,
            base_font,
            theme::active().fg,
        );
        window
            .text_system()
            .shape_text(
                projection.text.clone().into(),
                px(metrics.size),
                &runs,
                Some(self.wrap_width),
                None,
            )
            .ok()
            .and_then(|mut lines| lines.pop())
            .unwrap_or_default()
    }

    fn build_runs(
        text: &str,
        hl: &HighlightedLine,
        base_font: Font,
        base_color: Hsla,
    ) -> Vec<TextRun> {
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
                let mut font = match span.style.role {
                    Role::Fenced(_) => typography::face(true, typography::REGULAR),
                    Role::Code => typography::face(true, typography::MEDIUM),
                    _ => base_font.clone(),
                };
                if span.style.bold {
                    font.weight = typography::STRONG;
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
                    // Code fills are painted underneath selection and search.
                    background_color: None,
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

    /// Replay small edits into the source caches; large batches use one
    /// comparison pass. Recovery consumes the same bounded edit batch.
    fn note_edited(&mut self, cx: &mut Context<Self>) {
        let changes = self.buffer.take_changes();
        update_find_scope(&mut self.find_initial_selection, changes.patches());
        if let Some(scope) = &mut self.find_options.selection {
            update_find_scope(scope, changes.patches());
        }
        if changes.epoch() == &self.highlighted_epoch
            && changes.after_revision() == self.highlighted_revision
            && changes.patches().is_some_and(|patches| patches.is_empty())
        {
            cx.notify();
            return;
        }
        if changes.epoch() == &self.highlighted_epoch
            && changes.before_revision() == self.highlighted_revision
            && let Some(patches) = changes.patches().filter(|patches| patches.len() <= 8)
        {
            for patch in patches {
                let change = self
                    .highlighted
                    .apply_edit(patch.range.clone(), &patch.inserted);
                self.invalidate_measurements(change);
            }
        } else {
            let change = self.highlighted.update(self.buffer.text());
            self.invalidate_measurements(change);
        }
        self.highlighted_revision = changes.after_revision();
        self.highlighted_epoch = changes.epoch().clone();
        self.line_offsets = self.highlighted.offsets().clone();
        if let Some(pending) = &mut self.recovery_changes {
            pending.append(changes);
        } else {
            self.recovery_changes = Some(changes);
        }
        if !self.find_query.is_empty() {
            self.refresh_find_matches();
        }
        cx.notify();
        cx.emit(EditorEvent::Edited);
        self.update_writing_request(cx);
    }

    fn invalidate_measurements(&mut self, change: LineChange) {
        if change.old.is_empty() && change.new.is_empty() {
            return;
        }
        let anchor = self.layout_anchor.or_else(|| {
            if self.line_tops.is_empty() {
                return None;
            }
            let index = self.line_at_y(self.scroll_y);
            let top = self.line_top(index);
            let height = self.line_top(index + 1) - top;
            Some((
                index,
                if height > 0.0 {
                    ((self.scroll_y - top) / height).clamp(0.0, 1.0)
                } else {
                    0.0
                },
            ))
        });
        self.layout_anchor = anchor.map(|(index, fraction)| {
            let index = if index >= change.old.end {
                index
                    .saturating_add(change.new.len())
                    .saturating_sub(change.old.len())
            } else if index >= change.old.start {
                change.new.start
                    + (index - change.old.start).min(change.new.len().saturating_sub(1))
            } else {
                index
            };
            (
                index.min(self.highlighted.len().saturating_sub(1)),
                fraction,
            )
        });
        drop(
            self.measurements
                .splice(change.old, std::iter::repeat_n(None, change.new.len())),
        );
        self.layout_dirty = true;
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
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.accept_writing(window, cx) {
            return;
        }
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
        self.dismiss_writing(cx);
        self.buffer.move_left();
        cx.notify();
    }

    fn move_right(&mut self, _: &EditorMoveRight, _window: &mut Window, cx: &mut Context<Self>) {
        self.dismiss_writing(cx);
        self.buffer.move_right();
        cx.notify();
    }

    fn move_up(&mut self, _: &EditorMoveUp, window: &mut Window, cx: &mut Context<Self>) {
        if self.move_writing_selection(false, cx) {
            return;
        }
        self.move_vertical(false, window, cx);
    }

    fn move_down(&mut self, _: &EditorMoveDown, window: &mut Window, cx: &mut Context<Self>) {
        if self.move_writing_selection(true, cx) {
            return;
        }
        self.move_vertical(true, window, cx);
    }

    fn move_vertical(&mut self, down: bool, window: &Window, cx: &mut Context<Self>) {
        let (mut position, height) = self.offset_position(self.cursor(), window);
        // Sample just across the row boundary. Adjacent headings, prose and
        // code may each have a different line height in Live Preview.
        position.y += if down { height + px(1.0) } else { -px(1.0) };
        let y = f32::from(position.y - self.viewport_origin.y) + self.scroll_y;
        if (0.0..self.content_height).contains(&y) {
            self.buffer
                .set_cursor(self.byte_for_point(window, position));
            cx.notify();
        }
    }

    fn move_word_left(
        &mut self,
        _: &EditorMoveWordLeft,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.dismiss_writing(cx);
        self.buffer.move_word_left();
        cx.notify();
    }

    fn move_word_right(
        &mut self,
        _: &EditorMoveWordRight,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.dismiss_writing(cx);
        self.buffer.move_word_right();
        cx.notify();
    }

    fn move_home(&mut self, _: &EditorMoveHome, _window: &mut Window, cx: &mut Context<Self>) {
        self.dismiss_writing(cx);
        self.buffer.move_home();
        cx.notify();
    }

    fn move_end(&mut self, _: &EditorMoveEnd, _window: &mut Window, cx: &mut Context<Self>) {
        self.dismiss_writing(cx);
        self.buffer.move_end();
        cx.notify();
    }

    fn extend_selection(&mut self, movement: impl FnOnce(&mut Self)) {
        let selection = self.buffer.selection();
        let anchor = if self.buffer.selection_reversed() {
            selection.end
        } else {
            selection.start
        };
        self.buffer.set_cursor(self.buffer.cursor());
        movement(self);
        self.buffer.select(anchor, self.buffer.cursor());
    }

    fn select_left(&mut self, _: &EditorSelectLeft, _window: &mut Window, cx: &mut Context<Self>) {
        self.extend_selection(|this| this.buffer.move_left());
        cx.notify();
    }

    fn select_right(
        &mut self,
        _: &EditorSelectRight,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.extend_selection(|this| this.buffer.move_right());
        cx.notify();
    }

    fn select_up(&mut self, _: &EditorSelectUp, window: &mut Window, cx: &mut Context<Self>) {
        self.extend_selection(|this| this.move_vertical(false, window, cx));
        cx.notify();
    }

    fn select_down(&mut self, _: &EditorSelectDown, window: &mut Window, cx: &mut Context<Self>) {
        self.extend_selection(|this| this.move_vertical(true, window, cx));
        cx.notify();
    }

    fn select_home(&mut self, _: &EditorSelectHome, _window: &mut Window, cx: &mut Context<Self>) {
        self.extend_selection(|this| this.buffer.move_home());
        cx.notify();
    }

    fn select_end(&mut self, _: &EditorSelectEnd, _window: &mut Window, cx: &mut Context<Self>) {
        self.extend_selection(|this| this.buffer.move_end());
        cx.notify();
    }

    fn select_word_left(
        &mut self,
        _: &EditorSelectWordLeft,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.extend_selection(|this| this.buffer.move_word_left());
        cx.notify();
    }

    fn select_word_right(
        &mut self,
        _: &EditorSelectWordRight,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.extend_selection(|this| this.buffer.move_word_right());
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
        if let Some(item) = cx.read_from_clipboard() {
            if let Some(image) = item.entries().iter().find_map(|entry| match entry {
                gpui::ClipboardEntry::Image(image) => Some(image.clone()),
                _ => None,
            }) {
                cx.emit(EditorEvent::PasteImage(image));
                return;
            }
            if let Some(text) = item.text() {
                self.buffer.insert_text(&text);
                self.note_edited(cx);
                #[cfg(windows)]
                return;
            }
        }
        #[cfg(windows)]
        if let Some(image) = crate::app::clipboard::bitmap_image() {
            cx.emit(EditorEvent::PasteImage(image));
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
        self.dismiss_writing(cx);
        self.composition.clear();
        window.focus(&self.focus_handle);
        let byte = self.byte_for_point(window, event.position);
        if event.click_count >= 3 {
            self.buffer.select_line_at(byte);
        } else if event.click_count == 2 {
            self.buffer.select_word_at(byte);
        } else if event.modifiers.shift {
            let selection = self.buffer.selection();
            let anchor = if self.buffer.selection_reversed() {
                selection.end
            } else {
                selection.start
            };
            self.buffer.select(anchor, byte);
        } else {
            self.drag_start = Some(byte);
            self.buffer.set_cursor(byte);
        }
        self.drag_selecting = event.click_count == 1;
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
        Role::Code => theme::active().inline_code_fg(),
        Role::Fenced(token) => theme::active().token_color(token),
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
        let (start, height) = self.offset_position(range.start, window);
        let (end, _) = self.offset_position(range.end, window);
        let right = if end.y == start.y {
            end.x
        } else {
            bounds.right()
        };
        Some(Bounds::from_corners(
            start,
            point(right.max(start.x + px(1.0)), start.y + height),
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
    line: WrappedLine,
    height: Pixels,
    projection: LineProjection,
}

impl EditorSlot {
    fn highlight(
        &self,
        origin: Point<Pixels>,
        range: Range<usize>,
        color: Hsla,
        window: &mut Window,
    ) {
        for bounds in range_bounds(&self.line, origin, self.height, range) {
            window.paint_quad(fill(bounds, color));
        }
    }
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
        let mut style = Style::default();
        style.size.width = gpui::relative(1.0).into();
        style.size.height = gpui::relative(1.0).into();
        (window.request_layout(style, [], cx), ())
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
            editor.layout_lines(window, bounds);
            let first = editor.line_at_y(editor.scroll_y);
            let last = editor.line_at_y(editor.scroll_y + editor.viewport_height);
            let mut slots = Vec::with_capacity(last - first + 1);
            for index in first..=last {
                let projection = editor.projection(index);
                let line = editor.shape(index, &projection, window);
                let height = px(editor.line_metrics(index).height);
                let origin = point(
                    bounds.left(),
                    bounds.top() + px(editor.line_top(index) - editor.scroll_y),
                );
                let slot_bounds = Bounds::new(
                    origin,
                    gpui::size(bounds.size.width, line.size(height).height),
                );
                slots.push(EditorSlot {
                    index,
                    bounds: slot_bounds,
                    line,
                    height,
                    projection,
                });
            }
            EditorPrepaint {
                slots,
                viewport: bounds,
                scroll_y: editor.scroll_y,
                content_height: editor.content_height,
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
        let font_size = self.editor.read(cx).metrics().size;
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

        if !self.editor.read(cx).live_preview {
            for slot in &prepaint.slots {
                let number = format!("{}", slot.index + 1);
                let font = font(typography::MONO_FONT);
                let runs = vec![TextRun {
                    len: number.len(),
                    font,
                    color: theme::active().dim,
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                }];
                let number_line = window.text_system().shape_line(
                    number.clone().into(),
                    px(font_size),
                    &runs,
                    None,
                );
                let _ = number_line.paint(
                    point(prepaint.viewport.origin.x + px(6.0), slot.bounds.origin.y),
                    px(line_height),
                    window,
                    cx,
                );
            }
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

            if hl.base.role == Role::Code {
                window.paint_quad(fill(
                    Bounds::from_corners(origin, slot.bounds.bottom_right()),
                    theme::active().code_block_bg,
                ));
            } else {
                for span in &hl.spans {
                    if span.style.background {
                        for bounds in
                            range_bounds(&slot.line, origin, slot.height, span.range.clone())
                        {
                            window.paint_quad(typography::inline_code_background(
                                bounds,
                                theme::active().code_bg,
                            ));
                        }
                    }
                }
            }

            let display_range = |range: &Range<usize>| {
                let start = range.start.max(ls).saturating_sub(ls);
                let end = range.end.min(le).saturating_sub(ls);
                slot.projection.source_to_display(start)..slot.projection.source_to_display(end)
            };
            // Paint find results before the selection so both remain visible.
            let first_match = find_matches.partition_point(|range| range.end <= ls);
            for (offset, range) in find_matches[first_match..].iter().enumerate() {
                if range.start >= le {
                    break;
                }
                let color = if find_active == Some(first_match + offset) {
                    theme::active().match_active_bg
                } else {
                    theme::active().match_bg
                };
                slot.highlight(origin, display_range(range), color, window);
            }
            if selection.start < le && selection.end > ls {
                slot.highlight(
                    origin,
                    display_range(&selection),
                    theme::active().selection,
                    window,
                );
            }

            let _ = slot
                .line
                .paint(origin, slot.height, TextAlign::Left, None, window, cx);
            if focused && cursor_line == slot.index {
                let byte = slot.projection.source_to_display(cursor_in_line);
                let caret = origin + caret_position(&slot.line, byte, slot.height);
                window.paint_quad(fill(
                    Bounds::from_corners(
                        caret + point(px(0.0), px(2.0)),
                        caret + point(px(1.5), slot.height - px(2.0)),
                    ),
                    theme::active().fg,
                ));
            }
        }

        // Keep the scroll indicator clear of the text and its selection.
        let viewport_height = f32::from(prepaint.viewport.size.height);
        let max_scroll = prepaint.content_height - viewport_height;
        if max_scroll > 0.0 && viewport_height > 0.0 {
            let height = (viewport_height * viewport_height / prepaint.content_height)
                .max(20.0)
                .min(viewport_height);
            let y = (prepaint.scroll_y / max_scroll) * (viewport_height - height);
            let thumb = Bounds::new(
                point(
                    prepaint.viewport.right() - px(4.0),
                    prepaint.viewport.top() + px(y),
                ),
                gpui::size(px(3.0), px(height)),
            );
            window
                .paint_quad(fill(thumb, theme::active().muted.opacity(0.26)).corner_radii(px(1.5)));
        }
    }
}

impl Render for NoteEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let suggestions = self.render_writing_suggestions(window, cx);
        let toolbar = self.render_selection_toolbar(window, cx);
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
            .on_action(cx.listener(|this, _: &EditorOpenWritingMenu, _, cx| {
                let start = this.buffer.line_start(this.cursor());
                let end = this.buffer.line_end(this.cursor());
                let prefix = if this.text()[start..end].trim().is_empty() {
                    "/"
                } else if this.text().contains("\r\n") {
                    "\r\n/"
                } else {
                    "\n/"
                };
                this.buffer.insert_text(prefix);
                this.note_edited(cx);
            }))
            .on_action(cx.listener(|this, _: &EditorContextMenu, window, cx| {
                let (position, height) = this.offset_position(this.cursor(), window);
                cx.emit(EditorEvent::ContextMenu(point(
                    position.x,
                    position.y + height,
                )));
            }))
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
            .on_action(cx.listener(|this, _: &EditorMoveDocumentStart, _, cx| {
                this.dismiss_writing(cx);
                this.buffer.set_cursor(0);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &EditorMoveDocumentEnd, _, cx| {
                this.dismiss_writing(cx);
                this.buffer.set_cursor(this.buffer.len());
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &EditorSelectDocumentStart, _, cx| {
                this.dismiss_writing(cx);
                this.extend_selection(|this| this.buffer.set_cursor(0));
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &EditorSelectDocumentEnd, _, cx| {
                this.dismiss_writing(cx);
                this.extend_selection(|this| this.buffer.set_cursor(this.buffer.len()));
                cx.notify();
            }))
            .on_action(cx.listener(Self::move_home))
            .on_action(cx.listener(Self::move_end))
            .on_action(cx.listener(Self::select_left))
            .on_action(cx.listener(Self::select_right))
            .on_action(cx.listener(Self::select_up))
            .on_action(cx.listener(Self::select_down))
            .on_action(cx.listener(Self::select_home))
            .on_action(cx.listener(Self::select_end))
            .on_action(cx.listener(Self::select_word_left))
            .on_action(cx.listener(Self::select_word_right))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::backspace))
            .on_action(cx.listener(Self::delete_word_backward))
            .on_action(cx.listener(Self::delete_forward))
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(|this, _: &EditorAcceptSuggestion, window, cx| {
                if !this.accept_writing(window, cx) {
                    cx.propagate();
                }
            }))
            .on_action(cx.listener(|this, _: &EditorDismissSuggestion, _, cx| {
                if !this.dismiss_writing(cx) {
                    cx.propagate();
                }
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    this.dismiss_writing(cx);
                    cx.emit(EditorEvent::ContextMenu(event.position));
                    cx.stop_propagation();
                }),
            )
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_scroll_wheel(cx.listener(|this, ev: &ScrollWheelEvent, _, cx| {
                let delta = match ev.delta {
                    ScrollDelta::Pixels(p) => p.y.to_f64() as f32,
                    ScrollDelta::Lines(l) => l.y * this.line_height(),
                };
                this.scroll_y -= delta;
                this.clamp_scroll();
                cx.notify();
            }))
            .child(
                div()
                    .w_full()
                    .h_full()
                    .px(px(24.0))
                    .py(px(14.0))
                    .flex()
                    .justify_center()
                    .child(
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
            .children(toolbar)
            .children(suggestions)
            .into_any_element()
    }
}

/// Track both the active scope and the remembered scope through the same edits.
/// A replacement snapshot has no reliable mapping, so keep the scope empty.
fn update_find_scope(scope: &mut Range<usize>, patches: Option<&[crate::notes::TextPatch]>) {
    let Some(patches) = patches else {
        *scope = 0..0;
        return;
    };
    for patch in patches {
        let delta = patch.inserted.len() as isize - patch.range.len() as isize;
        let map = |offset: usize, end: bool| {
            if offset < patch.range.start || (offset == patch.range.start && !end) {
                offset
            } else if offset >= patch.range.end {
                offset.saturating_add_signed(delta)
            } else {
                patch.range.start + if end { patch.inserted.len() } else { 0 }
            }
        };
        *scope = map(scope.start, false)..map(scope.end, true);
    }
}

#[cfg(test)]
mod find_scope_tests {
    use super::*;
    #[test]
    fn scope_moves_with_edits_before_it_and_excludes_following_text() {
        let mut buffer = crate::notes::NoteBuffer::new("prefix cat suffix");
        buffer.take_changes();
        let mut scope = 7..10;
        buffer.replace_range(0..6, "p", EditKind::Replace);
        update_find_scope(&mut scope, buffer.take_changes().patches());
        assert_eq!(&buffer.text()[scope.clone()], "cat");
        let before = scope.clone();
        buffer.set_cursor(buffer.len());
        buffer.insert_text("!");
        update_find_scope(&mut scope, buffer.take_changes().patches());
        assert_eq!(scope, before);
    }

    #[test]
    fn remembered_scope_tracks_replacements_undo_and_unmapped_reload() {
        let mut buffer = crate::notes::NoteBuffer::new("cat cat cat");
        buffer.take_changes();
        let mut scope = 0..7;
        buffer.replace_range(0..7, "x x", EditKind::Replace);
        update_find_scope(&mut scope, buffer.take_changes().patches());
        assert_eq!(scope, 0..3);
        assert!(
            crate::search::find::find_with_options(
                buffer.text(),
                "cat",
                &crate::search::find::FindOptions {
                    selection: Some(scope.clone()),
                    ..Default::default()
                }
            )
            .is_empty()
        );
        buffer.undo();
        update_find_scope(&mut scope, buffer.take_changes().patches());
        assert_eq!(scope, 0..7);
        buffer.reload("different text");
        update_find_scope(&mut scope, buffer.take_changes().patches());
        assert_eq!(scope, 0..0);
    }
}
