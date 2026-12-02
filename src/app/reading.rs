use std::path::{Path, PathBuf};

use gpui::{
    AnyElement, Context, InteractiveText, StyledText, TextRun, UnderlineStyle, div, font, img,
    prelude::*, px,
};

use crate::app::{NodusRoot, state::ToastKind, theme::Theme};
use crate::markdown::reading::{Block, Inline, ReadingDocument};
use crate::notes::NoteId;

pub fn render(
    note: &NoteId,
    document: &ReadingDocument,
    root: &Path,
    theme: Theme,
    cx: &mut Context<NodusRoot>,
) -> AnyElement {
    let mut renderer = ReadingRenderer {
        note,
        root,
        theme,
        next_id: 0,
        root_entity: cx.entity(),
    };
    let blocks: Vec<_> = document
        .blocks
        .iter()
        .map(|block| renderer.block(block))
        .collect();
    div().id("markdown-preview-scroll").flex_1().min_h_0().overflow_y_scroll()
        .flex().flex_col().items_center().p(px(28.0))
        .child(div().w_full().max_w(px(780.0)).flex().flex_col().gap(px(10.0)).children(blocks)
            .when(document.truncated, |el| el.child(div().text_xs().text_color(theme.muted)
                .child("Preview is limited to the first 500 source lines. Open Source mode to read the rest."))))
        .into_any_element()
}

struct ReadingRenderer<'a> {
    note: &'a NoteId,
    root: &'a Path,
    theme: Theme,
    next_id: usize,
    root_entity: gpui::Entity<NodusRoot>,
}

impl ReadingRenderer<'_> {
    fn id(&mut self) -> usize {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    fn block(&mut self, block: &Block) -> AnyElement {
        let t = self.theme;
        match block {
            Block::Paragraph(content) => {
                let content = self.content(content, false);
                div().text_base().child(content).into_any_element()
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
                        let marker = match item.checked {
                            Some(true) => "☑".to_string(),
                            Some(false) => "☐".to_string(),
                            None => start
                                .map(|start| format!("{}.", start.saturating_add(index as u64)))
                                .unwrap_or_else(|| "•".into()),
                        };
                        let blocks: Vec<_> =
                            item.blocks.iter().map(|block| self.block(block)).collect();
                        div()
                            .flex()
                            .items_start()
                            .gap(px(8.0))
                            .child(div().min_w(px(26.0)).text_color(t.muted).child(marker))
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
            .line_height(px(if heading { 40.0 } else { 27.0 }))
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
            let color = if style.link.is_some() { t.link } else { t.fg };
            runs.push(TextRun {
                len: span.text.len(),
                font: text_font,
                color,
                background_color: style.code.then_some(t.code_bg),
                underline: style.link.as_ref().map(|_| UnderlineStyle {
                    thickness: px(1.0),
                    color: Some(color),
                    wavy: false,
                }),
                strikethrough: style.strike.then_some(gpui::StrikethroughStyle {
                    thickness: px(1.0),
                    color: Some(color),
                }),
            });
            if let Some(target) = &style.link {
                ranges.push(start..text.len());
                targets.push(target.clone());
            }
        }
        let note = self.note.clone();
        let id = self.id();
        let styled = StyledText::new(text).with_runs(runs);
        let root_entity = self.root_entity.clone();
        div()
            .child(InteractiveText::new(("reading-text", id), styled).on_click(
                ranges,
                move |index, window, cx| {
                    if let Some(target) = targets.get(index) {
                        root_entity.update(cx, |this, cx| {
                            this.open_reading_link(&note, target, window, cx)
                        });
                    }
                },
            ))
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
    let decoded = String::from_utf8(bytes).ok()?.replace('\\', "/");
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

impl NodusRoot {
    fn open_reading_link(
        &mut self,
        note: &NoteId,
        target: &str,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        let lower = target.to_ascii_lowercase();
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
                    self.open_note(note, true, window, cx);
                }
            }
            crate::workspace::FileKind::Image => self.open_image(&relative, cx),
            _ => self.push_toast(
                ToastKind::Info,
                "Open this attachment from the file explorer",
                cx,
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
