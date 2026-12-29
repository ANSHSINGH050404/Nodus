use std::path::{Path, PathBuf};

use gpui::{
    AnyElement, Context, InteractiveText, StyledText, TextAlign, TextRun, UnderlineStyle, canvas,
    div, img, prelude::*, px,
};

use crate::app::{
    NodusRoot,
    assets::icon,
    components::secondary_button,
    state::{ModalKind, ToastKind},
    theme::Theme,
    typography::{self, Metrics},
};
use crate::backlinks::LinkIndex;
use crate::markdown::code::Code;
use crate::markdown::reading::{
    Block, Inline, ReadingDocument, ReadingMatch, TableAlignment, WikiEmbed,
};
use crate::notes::NoteId;

pub struct ReadingView<'a> {
    pub note: &'a NoteId,
    pub document: std::rc::Rc<ReadingDocument>,
    pub index: crate::index::SharedNoteIndex,
    pub root: &'a Path,
    pub theme: Theme,
    pub revision: u64,
    pub scroll: &'a super::reading_scroll::ReadingScroll,
    pub callouts: &'a std::collections::HashMap<(NoteId, u64, usize, usize), bool>,
    pub font_size: f32,
    pub line_height: f32,
    pub max_width: f32,
    pub pane_width: gpui::Pixels,
    /// Distinguishes element IDs when two panes render reading views at once.
    pub instance: usize,
    pub find_matches: std::rc::Rc<Vec<ReadingMatch>>,
    pub active_match: Option<usize>,
}

pub fn render(view: ReadingView<'_>, cx: &mut Context<NodusRoot>) -> AnyElement {
    use std::hash::{Hash, Hasher};
    let ReadingView {
        note,
        document,
        index,
        root,
        theme,
        revision,
        scroll,
        callouts,
        font_size,
        line_height,
        max_width,
        pane_width,
        instance,
        find_matches,
        active_match,
    } = view;
    let prose = Metrics::prose(font_size, line_height);
    let padding = px(super::theme::SPACE_6);
    let column = (pane_width - padding * 2.0).clamp(px(1.0), px(max_width));
    let mut folds = std::collections::hash_map::DefaultHasher::new();
    for (key, value) in callouts {
        key.hash(&mut folds);
        value.hash(&mut folds);
    }
    let math_starts = scroll.synchronize(
        super::reading_scroll::LayoutKey {
            revision,
            width: f32::from(column).to_bits(),
            font: font_size.to_bits(),
            line_height: line_height.to_bits(),
            index: index.revision_token(),
            folds: folds.finish(),
        },
        document.blocks.len(),
        document.truncated,
        || {
            crate::markdown::reading::math_prefixes(
                &document,
                index.links(),
                note,
                super::math::MAX_DOCUMENT_EXPRESSIONS,
            )
        },
    );
    let note = note.clone();
    let root = root.to_path_buf();
    let viewport = scroll.clone();
    let entity = cx.entity();
    let document = std::rc::Rc::downgrade(&document);
    let rows = gpui::list(scroll.list(), move |block_index, _, cx| {
        let Some(document) = document.upgrade() else {
            return div().into_any_element();
        };
        viewport.built_row();
        entity.update(cx, |app, cx| {
            // Frame closures retain neither the corpus nor a full parsed AST.
            // Borrow the current corpus only while constructing this row.
            let Some(runtime) = app.runtime.as_ref() else {
                return div().into_any_element();
            };
            let content = if let Some(block) = document.blocks.get(block_index) {
                let start = find_matches.partition_point(|hit| hit.block < block_index);
                let end = find_matches.partition_point(|hit| hit.block <= block_index);
                let mut renderer = ReadingRenderer {
                    note: note.clone(),
                    stack: vec![note.clone()],
                    links: runtime.index.links(),
                    root: &root,
                    theme,
                    revision,
                    next_id: 0,
                    block_index,
                    math_count: math_starts[block_index],
                    root_entity: entity.clone(),
                    callouts: &app.reading_callouts,
                    prose,
                    find_matches: &find_matches,
                    find_active: active_match,
                    find_cursor: start,
                    find_block_end: end,
                    find_offset: 0,
                    text_align: None,
                    cx,
                };
                let block = renderer.block(block);
                div().child(block).into_any_element()
            } else {
                let load_note = note.clone();
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(super::theme::SPACE_3))
                    .text_xs()
                    .text_color(theme.muted)
                    .child(format!(
                        "Showing the first {} source lines.",
                        document.next_line
                    ))
                    .child(
                        secondary_button(("reading-load-more", instance), "Load more", theme)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.load_more_reading(load_note.clone(), cx)
                            })),
                    )
                    .into_any_element()
            };
            let measured = viewport.clone();
            let extra = if document
                .blocks
                .get(block_index)
                .is_some_and(|block| matches!(block, Block::Code { .. }))
            {
                super::theme::SPACE_3
            } else {
                0.0
            };
            div()
                .on_children_prepainted(move |bounds, _, _| {
                    if let Some(bounds) = bounds.first() {
                        measured.measured(block_index, f32::from(bounds.size.height));
                    }
                })
                .id(("reading-row", block_index))
                .on_click(cx.listener({
                    let note = note.clone();
                    move |this, event: &gpui::ClickEvent, window, cx| {
                        if event.click_count() == 2 {
                            this.edit_reading_block(
                                &note,
                                block_index,
                                instance,
                                revision,
                                window,
                                cx,
                            );
                        }
                    }
                }))
                .w_full()
                .flex()
                .justify_center()
                .child(
                    div()
                        .w(column)
                        .max_w_full()
                        .flex_shrink_0()
                        .when(block_index == 0, |el| el.pt(padding))
                        .pb(px(super::theme::SPACE_3 + extra))
                        .child(content),
                )
                .into_any_element()
        })
    })
    .size_full();
    div()
        .id(("markdown-preview-scroll", instance))
        .flex_1()
        .min_h_0()
        .overflow_hidden()
        .font_family(typography::UI_FONT)
        .font_weight(prose.weight)
        .text_size(px(prose.size))
        .line_height(px(prose.height))
        .child(rows)
        .into_any_element()
}

struct ReadingRenderer<'a, 'b, 'c> {
    note: NoteId,
    stack: Vec<NoteId>,
    links: &'a LinkIndex,
    root: &'a Path,
    theme: Theme,
    revision: u64,
    next_id: usize,
    block_index: usize,
    math_count: usize,
    root_entity: gpui::Entity<NodusRoot>,
    callouts: &'a std::collections::HashMap<(NoteId, u64, usize, usize), bool>,
    prose: Metrics,
    find_matches: &'a [ReadingMatch],
    find_active: Option<usize>,
    find_cursor: usize,
    find_block_end: usize,
    find_offset: usize,
    text_align: Option<TextAlign>,
    cx: &'b mut Context<'c, NodusRoot>,
}

impl ReadingRenderer<'_, '_, '_> {
    fn math(&mut self, source: &str, display: bool) -> AnyElement {
        self.math_count += 1;
        if self.math_count > super::math::MAX_DOCUMENT_EXPRESSIONS {
            return div().text_xs().text_color(self.theme.muted)
                .child("Math preview limit reached for this document. View additional formulas in Source mode.").into_any_element();
        }
        super::math::render_math(source, display, self.theme, self.cx)
    }
    fn id(&mut self) -> usize {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    /// Split one rendered text range into plain (0), matched (1), and active
    /// match (2) pieces. The match cursor advances in block order.
    fn highlight_pieces(&mut self, start: usize, len: usize) -> Vec<(usize, usize, u8)> {
        let end = start + len;
        let mut pieces = Vec::new();
        let mut pos = 0usize;
        while self.find_cursor < self.find_block_end {
            let hit = &self.find_matches[self.find_cursor];
            if hit.range.end <= start {
                self.find_cursor += 1;
                continue;
            }
            if hit.range.start >= end {
                break;
            }
            let local_start = hit.range.start.max(start) - start;
            let local_end = hit.range.end.min(end) - start;
            if local_start > pos {
                pieces.push((pos, local_start, 0));
            }
            if local_end > local_start {
                let kind = if self.find_active == Some(self.find_cursor) {
                    2
                } else {
                    1
                };
                pieces.push((local_start, local_end, kind));
            }
            pos = pos.max(local_end);
            if hit.range.end <= end {
                self.find_cursor += 1;
            } else {
                break;
            }
        }
        if pos < len {
            pieces.push((pos, len, 0));
        }
        pieces
    }

    fn match_background(&self, kind: u8) -> Option<gpui::Hsla> {
        match kind {
            2 => Some(self.theme.match_active_bg),
            1 => Some(self.theme.match_bg),
            _ => None,
        }
    }

    fn nested_block(&mut self, block: &Block) -> AnyElement {
        let element = self.block(block);
        self.find_offset += 1;
        element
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
                let key = (self.note.clone(), self.revision, self.block_index, id);
                let folded = self
                    .callouts
                    .get(&key)
                    .or_else(|| {
                        self.callouts.get(&(
                            self.note.clone(),
                            self.revision,
                            self.block_index,
                            usize::MAX,
                        ))
                    })
                    .copied()
                    .unwrap_or(collapsed.unwrap_or(false));
                let title = self.content(
                    title,
                    Metrics {
                        weight: typography::STRONG,
                        ..self.prose
                    },
                );
                self.find_offset += 1;
                let children: Vec<_> = blocks
                    .iter()
                    .map(|block| self.nested_block(block))
                    .collect();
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
                                                    |(note, revision, _, _), _| {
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
            Block::Paragraph(content) => self.content(content, self.prose),
            Block::Heading { level, content } => {
                let metrics = self.prose.heading(*level);
                div()
                    .pt(px(8.0))
                    .child(self.content(content, metrics))
                    .into_any_element()
            }
            Block::Code { language, text } => {
                let id = self.id();
                let metrics = self.prose.code();
                let mut code = Code::new(language);
                div()
                    .rounded(px(6.0))
                    .bg(t.code_block_bg)
                    .border_1()
                    .border_color(t.border)
                    .overflow_hidden()
                    .when(!language.is_empty(), |el| {
                        el.child(
                            div()
                                .px(px(12.0))
                                .pt(px(8.0))
                                .text_size(px(12.0))
                                .line_height(px(16.0))
                                .text_color(t.muted)
                                .child(language.clone()),
                        )
                    })
                    .child(
                        div()
                            .id(("reading-code", id))
                            .overflow_x_scroll()
                            .p(px(12.0))
                            .font_family(typography::MONO_FONT)
                            .text_size(px(metrics.size))
                            .line_height(px(metrics.height))
                            .children({
                                let mut line_offset = 0usize;
                                text.split_inclusive('\n')
                                    .map(|raw| {
                                        let line = raw.trim_end_matches(['\r', '\n']);
                                        let pieces = self.highlight_pieces(line_offset, line.len());
                                        line_offset += raw.len();
                                        let font = typography::face(true, metrics.weight);
                                        let mut runs = Vec::new();
                                        for (range, token) in code.line(line) {
                                            let mut start = range.start;
                                            while start < range.end {
                                                let (piece_end, kind) = pieces
                                                    .iter()
                                                    .find(|(piece_start, piece_end, _)| {
                                                        start >= *piece_start && start < *piece_end
                                                    })
                                                    .map(|(_, end, kind)| (*end, *kind))
                                                    .unwrap_or((range.end, 0));
                                                let end = piece_end.min(range.end);
                                                if end <= start {
                                                    break;
                                                }
                                                runs.push(TextRun {
                                                    len: end - start,
                                                    font: font.clone(),
                                                    color: t.token_color(token),
                                                    background_color: self.match_background(kind),
                                                    underline: None,
                                                    strikethrough: None,
                                                });
                                                start = end;
                                            }
                                        }
                                        div().min_h(px(metrics.height)).whitespace_nowrap().when(
                                            !line.is_empty(),
                                            |el| {
                                                el.child(
                                                    StyledText::new(line.to_owned())
                                                        .with_runs(runs),
                                                )
                                            },
                                        )
                                    })
                                    .collect::<Vec<_>>()
                            }),
                    )
                    .into_any_element()
            }
            Block::Quote(blocks) => {
                let children: Vec<_> = blocks
                    .iter()
                    .map(|block| self.nested_block(block))
                    .collect();
                div()
                    .border_l_1()
                    .border_color(t.border_strong)
                    .pl(px(8.0))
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
                        let blocks: Vec<_> = item
                            .blocks
                            .iter()
                            .map(|block| self.nested_block(block))
                            .collect();
                        let marker = if let Some(task) = &item.task {
                            let checked = task.checked;
                            if self.embedded() {
                                div()
                                    .w(px(20.0))
                                    .h(px(20.0))
                                    .mt(px(3.0))
                                    .border_1()
                                    .border_color(if checked { t.accent } else { t.muted })
                                    .rounded(px(3.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .when(checked, |el| el.child(icon("check", 14.0, t.accent)))
                                    .into_any_element()
                            } else {
                                let task = task.clone();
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
                            }
                        } else {
                            div()
                                .min_w(px(16.0))
                                .text_right()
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
                    .gap(px(8.0))
                    .children(children)
                    .into_any_element()
            }
            Block::Rule => div()
                .my(px(10.0))
                .border_t_1()
                .border_color(t.border)
                .into_any_element(),
            Block::Table {
                alignments,
                head,
                rows,
            } => {
                let id = self.id();
                let mut rendered_rows = vec![self.table_row(head, true, alignments)];
                rendered_rows.extend(
                    rows.iter()
                        .map(|row| self.table_row(row, false, alignments)),
                );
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
            Block::Html(text) => {
                let pieces = self.highlight_pieces(0, text.len());
                let font = typography::face(false, self.prose.weight);
                let runs = pieces
                    .into_iter()
                    .map(|(start, end, kind)| TextRun {
                        len: end - start,
                        font: font.clone(),
                        color: t.muted,
                        background_color: self.match_background(kind),
                        underline: None,
                        strikethrough: None,
                    })
                    .collect();
                div()
                    .text_color(t.muted)
                    .child(StyledText::new(text.clone()).with_runs(runs))
                    .into_any_element()
            }
        }
    }

    fn table_row(
        &mut self,
        cells: &[Vec<Inline>],
        heading: bool,
        alignments: &[TableAlignment],
    ) -> AnyElement {
        let t = self.theme;
        let children: Vec<_> = cells
            .iter()
            .enumerate()
            .map(|(index, cell)| {
                let metrics = if heading {
                    Metrics {
                        weight: typography::STRONG,
                        ..self.prose
                    }
                } else {
                    self.prose
                };
                let align = match alignments.get(index) {
                    Some(TableAlignment::Left) => Some(TextAlign::Left),
                    Some(TableAlignment::Center) => Some(TextAlign::Center),
                    Some(TableAlignment::Right) => Some(TextAlign::Right),
                    Some(TableAlignment::None) | None => None,
                };
                let previous = self.text_align;
                self.text_align = align;
                let content = self.content(cell, metrics);
                self.find_offset += 1;
                self.text_align = previous;
                div()
                    .flex_1()
                    .min_w(px(140.0))
                    .p(px(8.0))
                    .border_r_1()
                    .border_color(t.border)
                    .when_some(align, |el, align| el.text_align(align))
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

    fn embedded(&self) -> bool {
        self.stack.len() > 1
    }

    fn embed_title(embed: &WikiEmbed) -> String {
        let mut label = embed.target.clone();
        if let Some(heading) = &embed.heading {
            label.push('#');
            label.push_str(heading);
        }
        label
    }

    fn render_embed(&mut self, embed: &WikiEmbed) -> AnyElement {
        let links = self.links;
        let resolution = crate::markdown::reading::resolve_note_embed(
            embed,
            &self.stack,
            |target| links.resolve(target),
            |note| links.source(note).map(str::to_owned),
        );
        match resolution {
            Ok(resolved) => {
                let heading = resolved.heading.clone();
                let mut title = resolved.note.to_string();
                if let Some(heading) = &heading {
                    title.push('#');
                    title.push_str(heading);
                }
                let open = Some((resolved.note.clone(), heading));
                let children = self.embed_blocks(resolved.note, resolved.document);
                self.embed_card(title, open, children)
            }
            Err(error) => {
                let t = self.theme;
                let title = Self::embed_title(embed);
                let open = match &error {
                    crate::markdown::reading::NoteEmbedError::Cycle { note, .. }
                    | crate::markdown::reading::NoteEmbedError::DepthExceeded { note, .. }
                    | crate::markdown::reading::NoteEmbedError::SourceUnavailable { note } => {
                        Some((note.clone(), embed.heading.clone()))
                    }
                    crate::markdown::reading::NoteEmbedError::HeadingMissing { note, .. } => {
                        Some((note.clone(), None))
                    }
                    crate::markdown::reading::NoteEmbedError::Missing { .. }
                    | crate::markdown::reading::NoteEmbedError::Ambiguous { .. } => None,
                };
                let mut children = vec![
                    div()
                        .flex()
                        .items_start()
                        .gap(px(6.0))
                        .text_sm()
                        .text_color(t.muted)
                        .child(icon("alert-triangle", 14.0, t.warning))
                        .child(div().flex_1().min_w_0().child(error.message()))
                        .into_any_element(),
                ];
                if let crate::markdown::reading::NoteEmbedError::Ambiguous { candidates, .. } =
                    &error
                {
                    for candidate in candidates {
                        let id = self.id();
                        let root_entity = self.root_entity.clone();
                        let note = candidate.clone();
                        let heading = embed.heading.clone();
                        let label = candidate.to_string();
                        children.push(
                            div()
                                .id(("embed-candidate", id))
                                .flex()
                                .items_center()
                                .gap(px(5.0))
                                .px(px(6.0))
                                .py(px(2.0))
                                .rounded(px(3.0))
                                .cursor_pointer()
                                .hover(|s| s.bg(t.surface_hover))
                                .text_xs()
                                .text_color(t.link)
                                .child(icon("file-text", 12.0, t.link))
                                .child(label)
                                .on_click(move |_, window, cx| {
                                    root_entity.update(cx, |this, cx| {
                                        this.finish_reading_navigation(
                                            note.clone(),
                                            heading.as_deref(),
                                            window,
                                            cx,
                                        );
                                    });
                                })
                                .into_any_element(),
                        );
                    }
                }
                self.embed_card(title, open, children)
            }
        }
    }

    fn embed_blocks(&mut self, note: NoteId, document: ReadingDocument) -> Vec<AnyElement> {
        let truncated = document.truncated;
        let previous_note = self.note.clone();
        let previous_stack_len = self.stack.len();
        // Embedded blocks are not part of the host note's flattened find text,
        // so render them without consuming or offsetting host matches.
        let previous_find_cursor = self.find_cursor;
        let previous_find_block_end = self.find_block_end;
        let previous_find_offset = self.find_offset;
        self.find_cursor = self.find_block_end;
        self.find_offset = 0;
        self.note = note.clone();
        self.stack.push(note);
        let mut blocks: Vec<AnyElement> = document
            .blocks
            .iter()
            .map(|block| self.block(block))
            .collect();
        self.stack.truncate(previous_stack_len);
        self.note = previous_note;
        self.find_cursor = previous_find_cursor;
        self.find_block_end = previous_find_block_end;
        self.find_offset = previous_find_offset;
        if truncated {
            blocks.push(
                div()
                    .text_xs()
                    .text_color(self.theme.muted)
                    .child("Embedded preview is limited to its first 500 source lines. Open the note to read the rest.")
                    .into_any_element(),
            );
        }
        blocks
    }

    fn embed_card(
        &mut self,
        title: String,
        open: Option<(NoteId, Option<String>)>,
        children: Vec<AnyElement>,
    ) -> AnyElement {
        let t = self.theme;
        let id = self.id();
        let root_entity = self.root_entity.clone();
        let header = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(icon("file-text", 13.0, t.muted))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .line_clamp(1)
                    .text_ellipsis()
                    .text_xs()
                    .text_color(t.muted)
                    .child(title),
            )
            .when_some(open, move |el, (note, heading)| {
                el.child(
                    div()
                        .id(("embed-open", id))
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .px(px(6.0))
                        .py(px(2.0))
                        .rounded(px(3.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(t.surface_hover))
                        .text_xs()
                        .text_color(t.accent)
                        .child("Open note")
                        .child(icon("external-link", 12.0, t.accent))
                        .on_click(move |_, window, cx| {
                            let note = note.clone();
                            let heading = heading.clone();
                            root_entity.update(cx, |this, cx| {
                                this.finish_reading_navigation(
                                    note.clone(),
                                    heading.as_deref(),
                                    window,
                                    cx,
                                );
                            });
                        }),
                )
            });
        div()
            .w_full()
            .p(px(12.0))
            .rounded(px(6.0))
            .border_1()
            .border_color(t.border)
            .bg(t.surface_2)
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(header)
            .when(!children.is_empty(), |el| {
                el.child(div().flex().flex_col().gap(px(8.0)).children(children))
            })
            .into_any_element()
    }

    fn image_span(&mut self, target: &str, alt: &str) -> AnyElement {
        let image_path = [
            local_target(&self.note, target),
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
        if let Some(path) = image_path {
            div()
                .py(px(6.0))
                .child(img(path).max_w_full().max_h(px(520.0)).rounded(px(5.0)))
                .when(!alt.is_empty(), |el| {
                    el.child(div().text_xs().text_color(t.muted).child(alt.to_owned()))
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
        }
    }

    fn content(&mut self, spans: &[Inline], metrics: Metrics) -> AnyElement {
        if spans.iter().any(|span| span.style.math.is_some()) {
            let mut pieces = Vec::new();
            for span in spans {
                if let Some(source) = &span.style.math {
                    pieces.push(self.math(source, false));
                } else if let Some(embed) = &span.style.note_embed {
                    pieces.push(self.render_embed(embed));
                } else if let Some(target) = &span.style.image {
                    pieces.push(self.image_span(target, &span.text));
                } else {
                    for word in span.text.split_inclusive(char::is_whitespace) {
                        let word = Inline {
                            text: word.into(),
                            style: span.style.clone(),
                        };
                        pieces.push(self.text(&[word], metrics));
                    }
                }
            }
            return div()
                .flex()
                .flex_wrap()
                .text_size(px(metrics.size))
                .line_height(px(metrics.height))
                .items_center()
                .gap(px(2.0))
                .children(pieces)
                .into_any_element();
        }
        let mut children = Vec::new();
        let mut text_spans = Vec::new();
        for span in spans {
            if let Some(embed) = &span.style.note_embed {
                if !text_spans.is_empty() {
                    children.push(self.text(&text_spans, metrics));
                    text_spans.clear();
                }
                children.push(self.render_embed(embed));
            } else if let Some(target) = &span.style.image {
                if !text_spans.is_empty() {
                    children.push(self.text(&text_spans, metrics));
                    text_spans.clear();
                }
                children.push(self.image_span(target, &span.text));
            } else {
                text_spans.push(span.clone());
            }
        }
        if !text_spans.is_empty() {
            children.push(self.text(&text_spans, metrics));
        }
        div()
            .text_color(self.theme.fg)
            .text_size(px(metrics.size))
            .line_height(px(metrics.height))
            .flex()
            .flex_col()
            .gap(px(4.0))
            .children(children)
            .into_any_element()
    }

    fn text(&mut self, spans: &[Inline], metrics: Metrics) -> AnyElement {
        let t = self.theme;
        let mut text = String::new();
        let mut runs = Vec::new();
        let mut ranges = Vec::new();
        let mut targets = Vec::new();
        let mut code_ranges = Vec::new();
        let mut line_start = 0;
        // A quarter-em space in the prose face gives inline code a small
        // horizontal inset. These spaces only exist in the rendered text.
        let code_padding = |text: &mut String, runs: &mut Vec<TextRun>| {
            let space = '\u{2005}';
            text.push(space);
            runs.push(TextRun {
                len: space.len_utf8(),
                font: typography::face(false, metrics.weight),
                color: t.fg,
                background_color: None,
                underline: None,
                strikethrough: None,
            });
        };
        for span in spans {
            if span.text.is_empty() {
                continue;
            }
            let start = text.len();
            let style = &span.style;
            if style.code {
                code_padding(&mut text, &mut runs);
            }
            let weight = if style.bold {
                typography::STRONG
            } else if style.code {
                typography::MEDIUM
            } else {
                metrics.weight
            };
            let mut text_font = metrics.face(style.code, weight);
            if style.italic {
                text_font = text_font.italic();
            }
            let color = if style.wiki_link.is_some() {
                t.wikilink
            } else if style.link.is_some() {
                t.link
            } else if style.code {
                t.inline_code_fg()
            } else {
                t.fg
            };
            let underline =
                (style.link.is_some() || style.wiki_link.is_some()).then_some(UnderlineStyle {
                    thickness: px(1.0),
                    color: Some(color),
                    wavy: false,
                });
            let strikethrough = style.strike.then_some(gpui::StrikethroughStyle {
                thickness: px(1.0),
                color: Some(color),
            });
            let span_offset = self.find_offset;
            self.find_offset += span.text.len();
            for (piece_start, piece_end, kind) in
                self.highlight_pieces(span_offset, span.text.len())
            {
                text.push_str(&span.text[piece_start..piece_end]);
                runs.push(TextRun {
                    len: piece_end - piece_start,
                    font: text_font.clone(),
                    color,
                    background_color: self.match_background(kind),
                    underline,
                    strikethrough,
                });
            }
            if style.code {
                code_padding(&mut text, &mut runs);
                code_ranges.push((line_start, start - line_start..text.len() - line_start));
            }
            if let Some(newline) = text[start..].rfind('\n') {
                line_start = start + newline + 1;
            }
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
        let layout = styled.layout().clone();
        let root_entity = self.root_entity.clone();
        let preview_root = root_entity.clone();
        let preview_targets = targets.clone();
        let preview_ranges = ranges.clone();
        let preview_note = note.clone();
        let text_align = self.text_align;
        div()
            .relative()
            .when_some(text_align, |el, align| el.text_align(align))
            .when(!code_ranges.is_empty(), |el| {
                el.child(
                    canvas(
                        |_, _, _| (),
                        move |_, _, window, _| {
                            for (offset, range) in code_ranges {
                                let Some(line) = layout.line_layout_for_index(offset) else {
                                    continue;
                                };
                                let Some(origin) = layout.position_for_index(offset) else {
                                    continue;
                                };
                                for bounds in typography::range_bounds(
                                    &line,
                                    origin,
                                    layout.line_height(),
                                    range,
                                ) {
                                    window.paint_quad(typography::inline_code_background(
                                        bounds, t.code_bg,
                                    ));
                                }
                            }
                        },
                    )
                    .absolute()
                    .inset_0(),
                )
            })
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

use crate::markdown::paths::decode_destination;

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
                .filter(|((path, old_revision, _, _), _)| path == note && *old_revision == revision)
                .map(|((_, _, block, id), folded)| ((*block, *id), *folded))
                .collect();
            self.reading_callouts
                .retain(|(path, _, _, _), _| path != note);
            for ((block, id), folded) in folds {
                self.reading_callouts
                    .insert((note.clone(), next_revision, block, id), folded);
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
                if let Some((parent, title)) =
                    crate::notes::link_completion::new_destination(target)
                {
                    self.open_text_modal(
                        super::state::ModalKind::NewNote { parent },
                        "Create linked note...",
                        &title,
                        false,
                        window,
                        cx,
                    );
                } else {
                    self.push_toast(ToastKind::Error, format!("Note not found: {target}"), cx);
                }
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
        let heading = heading.map(str::to_owned);
        self.open_note_then(note.clone(), true, true, window, cx, move |this, _, cx| {
            let heading = heading.as_deref();

            if this.active_note() != Some(&note) {
                return;
            }
            let Some(tab) = this.active_tab_item_mut().and_then(|tab| tab.note_mut()) else {
                return;
            };
            tab.reading = true;
            let editor = tab.editor.clone();
            if let (Some(heading), Some(editor)) = (heading, editor) {
                let editor = editor.read(cx);
                let index = editor.reading_heading(heading);
                if let Some(index) = index {
                    // Reveal folded containers in the destination row. Specific
                    // user fold choices subsequently override this row default.
                    let revision = editor.revision();
                    tab.reading_scroll.scroll_to_top_of_item(index);
                    this.reading_callouts
                        .retain(|(path, _, block, _), _| path != &note || *block != index);
                    this.reading_callouts
                        .insert((note.clone(), revision, index, usize::MAX), false);
                } else {
                    this.push_toast(
                        ToastKind::Info,
                        format!("Heading not found in the preview: {heading}"),
                        cx,
                    );
                }
            }
            this.save_session_state(cx);
            cx.notify();
        });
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

#[cfg(test)]
fn heading_block(document: &ReadingDocument, heading: &str) -> Option<usize> {
    crate::markdown::reading::heading_index(document, heading)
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

    #[test]
    fn embedded_note_context_resolves_relative_links_and_images() {
        let host = NoteId::parse("Notes/Host.md").unwrap();
        let embedded = NoteId::parse("Guides/Embed.md").unwrap();
        assert_eq!(
            local_target(&embedded, "diagram.png"),
            Some(PathBuf::from("Guides/diagram.png"))
        );
        assert_eq!(
            local_target(&embedded, "diagram.png#Overview"),
            Some(PathBuf::from("Guides/diagram.png"))
        );
        assert_eq!(
            local_target(&embedded, "../Shared.md"),
            Some(PathBuf::from("Shared.md"))
        );
        assert_eq!(
            local_target(&host, "diagram.png"),
            Some(PathBuf::from("Notes/diagram.png"))
        );
        assert_ne!(
            local_target(&embedded, "diagram.png"),
            local_target(&host, "diagram.png")
        );
    }
}
