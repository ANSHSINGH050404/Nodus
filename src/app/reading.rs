use std::path::{Path, PathBuf};

use gpui::{
    AnyElement, Context, InteractiveText, StyledText, TextRun, UnderlineStyle, div, font, img,
    prelude::*, px,
};

use crate::app::{
    NodusRoot,
    assets::icon,
    state::{ModalKind, ToastKind},
    theme::Theme,
};
use crate::markdown::reading::{Block, Inline, ReadingDocument};
use crate::notes::NoteId;

pub struct ReadingView<'a> {
    pub note: &'a NoteId,
    pub document: &'a ReadingDocument,
    pub root: &'a Path,
    pub theme: Theme,
    pub revision: u64,
    pub scroll: &'a gpui::ScrollHandle,
    pub callouts: &'a std::collections::HashMap<(NoteId, u64, usize), bool>,
    pub font_size: f32,
    pub line_height: f32,
    pub max_width: f32,
}

pub fn render(view: ReadingView<'_>, cx: &mut Context<NodusRoot>) -> AnyElement {
    let ReadingView {
        note,
        document,
        root,
        theme,
        revision,
        scroll,
        callouts,
        font_size,
        line_height,
        max_width,
    } = view;
    let line_height = (font_size * line_height).max(1.0);
    let root_entity = cx.entity();
    let mut renderer = ReadingRenderer {
        note,
        root,
        theme,
        revision,
        next_id: 0,
        math_count: 0,
        root_entity,
        callouts,
        font_size,
        line_height,
        cx,
    };
    let blocks: Vec<_> = document
        .blocks
        .iter()
        .map(|block| {
            div()
                .w_full()
                .flex_shrink_0()
                .max_w(px(max_width))
                .child(renderer.block(block))
                .into_any_element()
        })
        .collect();
    div().id("markdown-preview-scroll").flex_1().min_h_0().overflow_y_scroll()
        .track_scroll(scroll).flex().flex_col().items_center().gap(px(10.0)).p(px(28.0))
        .children(blocks)
        .when(document.truncated, |el| el.child(div().text_xs().text_color(theme.muted)
                .child("Preview is limited to the first 500 source lines. Open Source mode to read the rest.")))
        .into_any_element()
}

struct ReadingRenderer<'a, 'b, 'c> {
    note: &'a NoteId,
    root: &'a Path,
    theme: Theme,
    revision: u64,
    next_id: usize,
    math_count: usize,
    root_entity: gpui::Entity<NodusRoot>,
    callouts: &'a std::collections::HashMap<(NoteId, u64, usize), bool>,
    font_size: f32,
    line_height: f32,
    cx: &'b mut Context<'c, NodusRoot>,
}

impl ReadingRenderer<'_, '_, '_> {
    fn math(&mut self, source: &str, display: bool) -> AnyElement {
        self.math_count += 1;
        if self.math_count > super::math::MAX_DOCUMENT_EXPRESSIONS {
            return div().text_xs().text_color(self.theme.muted)
                .child("Math preview limit reached (64 expressions). View the remaining formulas in Source mode.").into_any_element();
        }
        super::math::render_math(source, display, self.theme, self.cx)
    }
    fn id(&mut self) -> usize {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    fn block(&mut self, block: &Block) -> AnyElement {
        let t = self.theme;
        match block {
            Block::Math(source) => self.math(source, true),
            Block::Callout {
                kind,
                title,
                collapsed,
                blocks,
            } => {
                let id = self.id();
                let key = (self.note.clone(), self.revision, id);
                let folded = self
                    .callouts
                    .get(&key)
                    .copied()
                    .unwrap_or(collapsed.unwrap_or(false));
                let title = self.content(title, true);
                let children: Vec<_> = blocks.iter().map(|block| self.block(block)).collect();
                let color = match kind.as_str() {
                    "warning" | "caution" | "attention" => t.warning,
                    "danger" | "error" | "failure" | "bug" => t.danger,
                    "success" | "done" | "check" => t.success,
                    "info" | "note" | "tip" | "hint" => t.link,
                    _ => t.accent,
                };
                let root_entity = self.root_entity.clone();
                div()
                    .w_full()
                    .p(px(12.0))
                    .rounded(px(6.0))
                    .bg(t.surface_2)
                    .border_l_2()
                    .border_color(color)
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .when(collapsed.is_some(), |el| {
                                el.child(
                                    div()
                                        .id(("callout-fold", id))
                                        .cursor_pointer()
                                        .p(px(4.0))
                                        .hover(|s| s.bg(t.surface_hover))
                                        .child(icon(
                                            if folded {
                                                "chevron-right"
                                            } else {
                                                "chevron-down"
                                            },
                                            14.0,
                                            color,
                                        ))
                                        .on_click(move |_, _, cx| {
                                            root_entity.update(cx, |root, cx| {
                                                root.reading_callouts.retain(
                                                    |(note, revision, _), _| {
                                                        note != &key.0 || *revision == key.1
                                                    },
                                                );
                                                root.reading_callouts.insert(key.clone(), !folded);
                                                cx.notify();
                                            })
                                        }),
                                )
                            })
                            .child(div().flex_1().min_w_0().child(title)),
                    )
                    .when(!folded, |el| el.children(children))
                    .into_any_element()
            }
            Block::Paragraph(content) => {
                let content = self.content(content, false);
                div()
                    .text_size(px(self.font_size))
                    .child(content)
                    .into_any_element()
            }
            Block::Heading { level, content } => {
                let content = self.content(content, true);
                div()
                    .pt(px(10.0))
                    .text_size(px(match level {
                        1 => 30.0,
                        2 => 25.0,
                        3 => 21.0,
                        _ => 18.0,
                    }))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(content)
                    .into_any_element()
            }
            Block::Code { language, text } => {
                let id = self.id();
                div()
                    .rounded(px(6.0))
                    .bg(t.code_bg)
                    .border_1()
                    .border_color(t.border)
                    .when(!language.is_empty(), |el| {
                        el.child(
                            div()
                                .px(px(12.0))
                                .py(px(5.0))
                                .text_xs()
                                .text_color(t.dim)
                                .child(language.clone()),
                        )
                    })
                    .child(
                        div()
                            .id(("reading-code", id))
                            .overflow_x_scroll()
                            .p(px(12.0))
                            .font_family(super::theme::MONO_FONT)
                            .text_sm()
                            .text_color(t.fg)
                            .children(text.lines().map(|line| {
                                div()
                                    .min_h(px(22.0))
                                    .whitespace_nowrap()
                                    .child(if line.is_empty() { " " } else { line }.to_string())
                            })),
                    )
                    .into_any_element()
            }
            Block::Quote(blocks) => {
                let children: Vec<_> = blocks.iter().map(|block| self.block(block)).collect();
                div()
                    .border_l_2()
                    .border_color(t.accent)
                    .pl(px(14.0))
                    .py(px(4.0))
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .children(children)
                    .into_any_element()
            }
            Block::List { start, items } => {
                let children: Vec<_> = items
                    .iter()
                    .enumerate()
                    .map(|(index, item)| {
                        let marker = match item.task.as_ref().map(|task| task.checked) {
                            Some(true) => "☑".to_string(),
                            Some(false) => "☐".to_string(),
                            None => start
                                .map(|start| format!("{}.", start.saturating_add(index as u64)))
                                .unwrap_or_else(|| "•".into()),
                        };
                        let blocks: Vec<_> =
                            item.blocks.iter().map(|block| self.block(block)).collect();
                        let marker = if let Some(task) = &item.task {
                            let task = task.clone();
                            let checked = task.checked;
                            let root_entity = self.root_entity.clone();
                            let note = self.note.clone();
                            let revision = self.revision;
                            let id = self.id();
                            div()
                                .id(("reading-task", id))
                                .w(px(20.0))
                                .h(px(20.0))
                                .mt(px(3.0))
                                .border_1()
                                .border_color(if checked { t.accent } else { t.muted })
                                .rounded(px(3.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(|s| s.bg(t.surface_hover))
                                .when(checked, |el| el.child(icon("check", 14.0, t.accent)))
                                .on_click(move |_, window, cx| {
                                    root_entity.update(cx, |this, cx| {
                                        window.focus(&this.focus_handle);
                                        this.toggle_reading_task(&note, &task, revision, cx)
                                    })
                                })
                                .into_any_element()
                        } else {
                            div()
                                .min_w(px(26.0))
                                .text_color(t.muted)
                                .child(marker)
                                .into_any_element()
                        };
                        div()
                            .flex()
                            .items_start()
                            .gap(px(8.0))
                            .child(marker)
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(px(6.0))
                                    .children(blocks),
                            )
                            .into_any_element()
                    })
                    .collect();
                div()
                    .pl(px(8.0))
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .children(children)
                    .into_any_element()
            }
            Block::Rule => div()
                .my(px(10.0))
                .border_t_1()
                .border_color(t.border)
                .into_any_element(),
            Block::Table { head, rows } => {
                let id = self.id();
                let mut rendered_rows = vec![self.table_row(head, true)];
                rendered_rows.extend(rows.iter().map(|row| self.table_row(row, false)));
                div()
                    .id(("reading-table", id))
                    .overflow_x_scroll()
                    .border_1()
                    .border_color(t.border)
                    .rounded(px(4.0))
                    .child(
                        div()
                            .min_w(px(head.len() as f32 * 140.0))
                            .flex()
                            .flex_col()
                            .children(rendered_rows),
                    )
                    .into_any_element()
            }
            Block::Html(text) => div()
                .text_color(t.muted)
                .child(text.clone())
                .into_any_element(),
        }
    }

    fn table_row(&mut self, cells: &[Vec<Inline>], heading: bool) -> AnyElement {
        let t = self.theme;
        let children: Vec<_> = cells
            .iter()
            .map(|cell| {
                let content = self.content(cell, heading);
                div()
                    .flex_1()
                    .min_w(px(140.0))
                    .p(px(8.0))
                    .border_r_1()
                    .border_color(t.border)
                    .child(content)
                    .into_any_element()
            })
            .collect();
        div()
            .flex()
            .border_b_1()
            .border_color(t.border)
            .when(heading, |el| el.bg(t.surface_2))
            .children(children)
            .into_any_element()
    }

    fn content(&mut self, spans: &[Inline], heading: bool) -> AnyElement {
        if spans.iter().any(|span| span.style.math.is_some()) {
            let mut pieces = Vec::new();
            for span in spans {
                if let Some(source) = &span.style.math {
                    pieces.push(self.math(source, false));
                } else {
                    for word in span.text.split_inclusive(char::is_whitespace) {
                        let word = Inline {
                            text: word.into(),
                            style: span.style.clone(),
                        };
                        pieces.push(self.text(&[word], heading));
                    }
                }
            }
            return div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(2.0))
                .children(pieces)
                .into_any_element();
        }
        let mut children = Vec::new();
        let mut text_spans = Vec::new();
        for span in spans {
            if let Some(target) = &span.style.image {
                if !text_spans.is_empty() {
                    children.push(self.text(&text_spans, heading));
                    text_spans.clear();
                }
                let image_path = [
                    local_target(self.note, target),
                    local_path(Path::new(""), target),
                ]
                .into_iter()
                .flatten()
                .find_map(|relative| {
                    let path = self.root.join(relative);
                    let canonical = path.canonicalize().ok()?;
                    let root = self.root.canonicalize().ok()?;
                    (canonical.starts_with(root)
                        && canonical.is_file()
                        && crate::workspace::is_image_path(&canonical))
                    .then_some(path)
                });
                let t = self.theme;
                children.push(if let Some(path) = image_path {
                    div()
                        .py(px(6.0))
                        .child(img(path).max_w_full().max_h(px(520.0)).rounded(px(5.0)))
                        .when(!span.text.is_empty(), |el| {
                            el.child(div().text_xs().text_color(t.muted).child(span.text.clone()))
                        })
                        .into_any_element()
                } else {
                    div()
                        .p(px(8.0))
                        .border_1()
                        .border_color(t.border)
                        .text_sm()
                        .text_color(t.muted)
                        .child(format!("Image unavailable: {target}"))
                        .into_any_element()
                });
            } else {
                text_spans.push(span.clone());
            }
        }
        if !text_spans.is_empty() {
            children.push(self.text(&text_spans, heading));
        }
        div()
            .text_color(self.theme.fg)
            .line_height(px(if heading {
                self.line_height.max(34.0)
            } else {
                self.line_height
            }))
            .flex()
            .flex_col()
            .gap(px(4.0))
            .children(children)
            .into_any_element()
    }

    fn text(&mut self, spans: &[Inline], heading: bool) -> AnyElement {
        let t = self.theme;
        let mut text = String::new();
        let mut runs = Vec::new();
        let mut ranges = Vec::new();
        let mut targets = Vec::new();
        for span in spans {
            if span.text.is_empty() {
                continue;
            }
            let start = text.len();
            text.push_str(&span.text);
            let style = &span.style;
            let mut text_font = font(if style.code {
                super::theme::MONO_FONT
            } else {
                super::theme::UI_FONT
            });
            if heading || style.bold {
                text_font = text_font.bold();
            }
            if style.italic {
                text_font = text_font.italic();
            }
            let color = if style.wiki_link.is_some() {
                t.wikilink
            } else if style.link.is_some() {
                t.link
            } else {
                t.fg
            };
            runs.push(TextRun {
                len: span.text.len(),
                font: text_font,
                color,
                background_color: style.code.then_some(t.code_bg),
                underline: (style.link.is_some() || style.wiki_link.is_some()).then_some(
                    UnderlineStyle {
                        thickness: px(1.0),
                        color: Some(color),
                        wavy: false,
                    },
                ),
                strikethrough: style.strike.then_some(gpui::StrikethroughStyle {
                    thickness: px(1.0),
                    color: Some(color),
                }),
            });
            if let Some(target) = &style.wiki_link {
                ranges.push(start..text.len());
                targets.push((true, target.clone()));
            } else if let Some(target) = &style.link {
                ranges.push(start..text.len());
                targets.push((false, target.clone()));
            }
        }
        let note = self.note.clone();
        let id = self.id();
        let styled = StyledText::new(text).with_runs(runs);
        let root_entity = self.root_entity.clone();
        let preview_root = root_entity.clone();
        let preview_targets = targets.clone();
        let preview_ranges = ranges.clone();
        let preview_note = note.clone();
        div()
            .child(
                InteractiveText::new(("reading-text", id), styled)
                    .tooltip(move |index, _, cx| {
                        let target = preview_ranges
                            .iter()
                            .position(|range| range.contains(&index))?;
                        let (wiki, target) = preview_targets.get(target)?;
                        let root = preview_root.read(cx);
                        let runtime = root.runtime.as_ref()?;
                        let note = if *wiki {
                            let target = target.split('#').next().unwrap_or(target);
                            if target.trim().is_empty() {
                                preview_note.clone()
                            } else {
                                match runtime.index.resolve(target) {
                                    crate::backlinks::LinkResolution::Note(note) => note,
                                    _ => return None,
                                }
                            }
                        } else {
                            NoteId::parse(local_target(&preview_note, target)?)?
                        };
                        let body = if let Some(editor) =
                            root.editor_for_tab_key(&crate::app::state::TabKey::Note(note.clone()))
                        {
                            super::hover_preview::preview_excerpt(editor.read(cx).text())
                        } else {
                            super::hover_preview::preview_excerpt(
                                runtime.index.links().source(&note)?,
                            )
                        };
                        let theme = root.theme;
                        Some(
                            cx.new(|_| super::hover_preview::NotePreview {
                                title: note.to_string(),
                                body,
                                theme,
                            })
                            .into(),
                        )
                    })
                    .on_click(ranges, move |index, window, cx| {
                        if let Some((wiki, target)) = targets.get(index) {
                            root_entity.update(cx, |this, cx| {
                                if *wiki {
                                    this.open_reading_wikilink(&note, target, window, cx)
                                } else {
                                    this.open_reading_link(&note, target, window, cx)
                                }
                            });
                        }
                    }),
            )
            .into_any_element()
    }
}

fn local_target(note: &NoteId, target: &str) -> Option<PathBuf> {
    local_path(note.as_path().parent()?, target)
}

fn local_path(parent: &Path, target: &str) -> Option<PathBuf> {
    let target = target.split('#').next()?;
    if target.is_empty() || target.contains(':') || target.starts_with(['/', '\\']) {
        return None;
    }
    let decoded = decode_destination(target)?.replace('\\', "/");
    if decoded.contains([':', '\0']) || decoded.starts_with('/') {
        return None;
    }
    let mut relative = parent.to_path_buf();
    for part in decoded.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if !relative.pop() {
                    return None;
                }
            }
            _ => relative.push(part),
        }
    }
    Some(relative)
}

fn decode_destination(target: &str) -> Option<String> {
    let mut bytes = Vec::new();
    let raw = target.as_bytes();
    let mut index = 0;
    while index < raw.len() {
        if raw[index] == b'%' {
            let hex = std::str::from_utf8(raw.get(index + 1..index + 3)?).ok()?;
            bytes.push(u8::from_str_radix(hex, 16).ok()?);
            index += 3;
        } else {
            bytes.push(raw[index]);
            index += 1;
        }
    }
    String::from_utf8(bytes).ok()
}

impl NodusRoot {
    pub(super) fn wiki_link_picker_key(
        &mut self,
        event: &gpui::KeyDownEvent,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        let Some(ModalKind::WikiLinkPicker {
            candidates,
            heading,
            ..
        }) = self.modal.as_ref()
        else {
            return;
        };
        if candidates.is_empty() {
            return;
        }
        match event.keystroke.key.as_str() {
            "down" => {
                self.wiki_link_selected = (self.wiki_link_selected + 1).min(candidates.len() - 1)
            }
            "up" => self.wiki_link_selected = self.wiki_link_selected.saturating_sub(1),
            "enter" => {
                let note = candidates[self.wiki_link_selected.min(candidates.len() - 1)].clone();
                let heading = heading.clone();
                self.dismiss_modal(window, cx);
                self.finish_reading_navigation(note, heading.as_deref(), window, cx);
            }
            _ => return,
        }
        self.wiki_link_scroll
            .scroll_to_item(self.wiki_link_selected);
        cx.stop_propagation();
        cx.notify();
    }
    pub(super) fn undo_reading(
        &mut self,
        action: &super::actions::EditorUndo,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        if self.modal.is_none()
            && self.focus_handle.is_focused(window)
            && let Some(tab) = self.active_tab_item().and_then(|tab| tab.note())
            && tab.reading
            && let Some(editor) = tab.editor.clone()
        {
            editor.update(cx, |editor, cx| editor.undo(action, window, cx));
        }
    }

    pub(super) fn redo_reading(
        &mut self,
        action: &super::actions::EditorRedo,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        if self.modal.is_none()
            && self.focus_handle.is_focused(window)
            && let Some(tab) = self.active_tab_item().and_then(|tab| tab.note())
            && tab.reading
            && let Some(editor) = tab.editor.clone()
        {
            editor.update(cx, |editor, cx| editor.redo(action, window, cx));
        }
    }
    fn toggle_reading_task(
        &mut self,
        note: &NoteId,
        task: &crate::markdown::reading::TaskMarker,
        revision: u64,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self
            .open_tabs
            .iter()
            .filter_map(|tab| tab.note())
            .find(|tab| &tab.note == note)
        else {
            return;
        };
        if tab.conflict.is_some() {
            self.push_toast(
                ToastKind::Error,
                "Resolve this note's file conflict before changing tasks",
                cx,
            );
            return;
        }
        let Some(editor) = tab.editor.clone() else {
            return;
        };
        if !editor.update(cx, |editor, cx| editor.toggle_task(task, revision, cx)) {
            self.push_toast(
                ToastKind::Info,
                "The note changed. Try the task again in the refreshed view.",
                cx,
            );
        } else {
            let next_revision = editor.read(cx).revision();
            let folds: Vec<_> = self
                .reading_callouts
                .iter()
                .filter(|((path, old_revision, _), _)| path == note && *old_revision == revision)
                .map(|((_, _, id), folded)| (*id, *folded))
                .collect();
            self.reading_callouts.retain(|(path, _, _), _| path != note);
            for (id, folded) in folds {
                self.reading_callouts
                    .insert((note.clone(), next_revision, id), folded);
            }
        }
        cx.notify();
    }

    fn open_reading_wikilink(
        &mut self,
        source: &NoteId,
        target: &str,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        let (target, heading) = target
            .split_once('#')
            .map_or((target, None), |(target, heading)| (target, Some(heading)));
        let resolution = if target.trim().is_empty() {
            crate::backlinks::LinkResolution::Note(source.clone())
        } else {
            let Some(runtime) = &self.runtime else {
                return;
            };
            runtime.index.resolve(target)
        };
        match resolution {
            crate::backlinks::LinkResolution::Note(note) => {
                self.finish_reading_navigation(note, heading, window, cx)
            }
            crate::backlinks::LinkResolution::Missing => {
                self.push_toast(ToastKind::Error, format!("Note not found: {target}"), cx)
            }
            crate::backlinks::LinkResolution::Ambiguous(candidates) => {
                self.wiki_link_selected = 0;
                self.wiki_link_scroll = gpui::ScrollHandle::new();
                self.modal_field = None;
                self.modal_subscription = None;
                self.modal = Some(ModalKind::WikiLinkPicker {
                    target: target.into(),
                    candidates,
                    heading: heading.map(str::to_string),
                });
                window.focus(&self.focus_handle);
                cx.notify();
            }
        }
    }

    fn finish_reading_navigation(
        &mut self,
        note: NoteId,
        heading: Option<&str>,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        self.open_note(note.clone(), true, window, cx);
        if self.active_note() != Some(&note) {
            return;
        }
        let Some(tab) = self.active_tab_item_mut().and_then(|tab| tab.note_mut()) else {
            return;
        };
        tab.reading = true;
        let editor = tab.editor.clone();
        if let (Some(heading), Some(editor)) = (heading, editor) {
            let document = editor.read(cx).reading_document();
            if let Some(index) = heading_block(&document, heading) {
                self.reading_scroll.scroll_to_top_of_item(index);
            } else {
                self.push_toast(
                    ToastKind::Info,
                    format!("Heading not found in the preview: {heading}"),
                    cx,
                );
            }
        }
        self.save_session_state(cx);
        cx.notify();
    }

    pub(super) fn render_wiki_link_picker(
        &self,
        target: &str,
        candidates: &[NoteId],
        heading: Option<&str>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme;
        let heading = heading.map(str::to_string);
        let rows: Vec<_> = candidates
            .iter()
            .enumerate()
            .map(|(index, note)| {
                let note = note.clone();
                let path = note.as_path().display().to_string();
                let heading = heading.clone();
                div()
                    .id(("wikilink-choice", index))
                    .when(index == self.wiki_link_selected, |el| el.bg(t.accent_soft))
                    .px(px(12.0))
                    .py(px(10.0))
                    .rounded(px(4.0))
                    .text_sm()
                    .text_color(t.fg)
                    .cursor_pointer()
                    .hover(|s| s.bg(t.surface_hover))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.dismiss_modal(window, cx);
                        this.finish_reading_navigation(
                            note.clone(),
                            heading.as_deref(),
                            window,
                            cx,
                        );
                    }))
                    .child(path)
                    .into_any_element()
            })
            .collect();
        div()
            .w(px(480.0))
            .p(px(18.0))
            .rounded(px(8.0))
            .bg(t.overlay)
            .border_1()
            .border_color(t.border)
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                div()
                    .text_lg()
                    .text_color(t.fg)
                    .child(format!("Choose a note: {target}")),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(t.muted)
                    .child("Several notes have this name. Choose the full path."),
            )
            .child(
                div()
                    .id("wikilink-choices")
                    .track_scroll(&self.wiki_link_scroll)
                    .max_h(px(300.0))
                    .overflow_y_scroll()
                    .children(rows),
            )
            .child(
                super::components::secondary_button("wikilink-cancel", "Cancel", t)
                    .on_click(cx.listener(|this, _, window, cx| this.dismiss_modal(window, cx))),
            )
            .into_any_element()
    }

    fn open_reading_link(
        &mut self,
        note: &NoteId,
        target: &str,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        let lower = target.to_ascii_lowercase();
        if let Some(heading) = target.strip_prefix('#') {
            self.finish_reading_navigation(note.clone(), Some(heading), window, cx);
            return;
        }
        if lower.starts_with("https://")
            || lower.starts_with("http://")
            || lower.starts_with("mailto:")
        {
            cx.open_url(target);
            return;
        }
        let Some(relative) = local_target(note, target) else {
            self.push_toast(
                ToastKind::Info,
                "This link destination is not supported in reading view",
                cx,
            );
            return;
        };
        let Some(runtime) = &self.runtime else {
            return;
        };
        let Some(node) = runtime.workspace.tree().find(&relative) else {
            self.push_toast(
                ToastKind::Error,
                format!("Linked file not found: {}", relative.display()),
                cx,
            );
            return;
        };
        match node.kind {
            crate::workspace::FileKind::Note => {
                if let Some(note) = NoteId::parse(relative) {
                    self.finish_reading_navigation(
                        note,
                        target.split_once('#').map(|(_, heading)| heading),
                        window,
                        cx,
                    );
                }
            }
            crate::workspace::FileKind::Image => self.open_image(&relative, window, cx),
            _ => self.push_toast(
                ToastKind::Info,
                "Open this attachment from the file explorer",
                cx,
            ),
        }
    }
}

fn heading_block(document: &ReadingDocument, heading: &str) -> Option<usize> {
    let normalized = |value: &str| {
        value
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase()
    };
    let heading = normalized(&decode_destination(heading)?);
    if heading.is_empty() {
        return None;
    }
    document.blocks.iter().position(|block| match block {
        Block::Heading { content, .. } => {
            let title = normalized(
                &content
                    .iter()
                    .map(|span| span.text.as_str())
                    .collect::<String>(),
            );
            title == heading || title.replace(' ', "-") == heading
        }
        _ => false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heading_navigation_uses_visible_text_case_and_encoded_fragments() {
        let document =
            crate::markdown::reading::parse("# Start\n\nText\n\n## **Café** notes\n\n## Last");
        assert_eq!(heading_block(&document, "CAFÉ notes"), Some(2));
        assert_eq!(heading_block(&document, "Caf%C3%A9%20notes"), Some(2));
        assert_eq!(heading_block(&document, "café-notes"), Some(2));
        assert_eq!(heading_block(&document, "Last"), Some(3));
        assert_eq!(heading_block(&document, "Missing"), None);
        assert_eq!(heading_block(&document, ""), None);
    }

    #[test]
    fn relative_links_decode_unicode_spaces_and_parent_paths() {
        let note = NoteId::parse("Projects/Plan.md").unwrap();
        assert_eq!(
            local_target(&note, "../Notes/Caf%C3%A9%20notes.md#Summary"),
            Some(PathBuf::from("Notes/Café notes.md"))
        );
        assert_eq!(
            local_target(&note, "images/chart.png"),
            Some(PathBuf::from("Projects/images/chart.png"))
        );
    }

    #[test]
    fn links_cannot_escape_workspace_or_become_executable_schemes() {
        let note = NoteId::parse("Projects/Plan.md").unwrap();
        for target in [
            "../../outside.md",
            "%2Foutside.md",
            "javascript:alert(1)",
            "%43%3A/secret.md",
            "bad%ff.md",
            "bad%",
            "bad%00.md",
        ] {
            assert_eq!(local_target(&note, target), None, "{target}");
        }
    }
}
