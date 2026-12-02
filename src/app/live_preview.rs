//! Source-mapped Markdown presentation for the editable Live Preview.
//!
//! The rendered line is only a view: every visible byte maps back to a byte
//! boundary in the original Markdown buffer so selection and input stay safe.

use std::ops::Range;

use crate::markdown::{HighlightedLine, Role, Span, Style};

#[derive(Clone, Debug)]
pub struct WikiLink {
    pub display: Range<usize>,
    pub target: String,
}

#[derive(Clone, Debug)]
pub struct TaskCheckbox {
    pub display: Range<usize>,
    pub source: Range<usize>,
    pub checked: bool,
}

#[derive(Clone, Debug)]
pub struct PresentedLine {
    pub text: String,
    /// `source_offsets[n]` maps display byte boundary `n` to a source byte.
    pub source_offsets: Vec<usize>,
    pub highlighted: HighlightedLine,
    pub task: Option<TaskCheckbox>,
    pub wiki_links: Vec<WikiLink>,
}

impl PresentedLine {
    pub fn identity(source: &str, highlighted: HighlightedLine) -> Self {
        Self {
            text: source.to_owned(),
            source_offsets: (0..=source.len()).collect(),
            highlighted,
            task: None,
            wiki_links: Vec::new(),
        }
    }

    pub fn source_offset(&self, display_offset: usize) -> usize {
        self.source_offsets
            .get(display_offset.min(self.text.len()))
            .copied()
            .unwrap_or_else(|| *self.source_offsets.last().unwrap_or(&0))
    }

    pub fn display_offset(&self, source_offset: usize) -> usize {
        self.source_offsets
            .partition_point(|offset| *offset < source_offset)
            .min(self.text.len())
    }
}

pub fn present_line(
    source: &str,
    source_highlight: &HighlightedLine,
    live_preview: bool,
    active_line: bool,
) -> PresentedLine {
    if !live_preview || active_line || source_highlight.base.role == Role::Code {
        return PresentedLine::identity(source, source_highlight.clone());
    }

    let mut builder = Builder::new(source);
    let mut start = 0;
    let mut outer_style = Style::new(Role::Text);

    // Keep frontmatter legible, but present code fence boundaries as a quiet
    // language label or a blank separator around the rendered code block.
    if source_highlight.base.role == Role::Muted {
        let leading = source.len() - source.trim_start_matches([' ', '\t']).len();
        let trimmed = &source[leading..];
        let fence = trimmed.chars().next().filter(|ch| matches!(ch, '`' | '~'));
        if let Some(fence) = fence {
            let count = trimmed.chars().take_while(|ch| *ch == fence).count();
            if count >= 3 {
                let language_start = leading + count;
                let language = source[language_start..].trim();
                if !language.is_empty() {
                    builder.inline(language_start..source.len(), Style::new(Role::Muted));
                }
                return builder.finish();
            }
        }
        return PresentedLine::identity(source, source_highlight.clone());
    }

    let leading = source.len() - source.trim_start_matches(' ').len();
    let rest = &source[leading..];
    let hashes = rest.chars().take_while(|ch| *ch == '#').count();
    if (1..=6).contains(&hashes)
        && rest
            .as_bytes()
            .get(hashes)
            .is_some_and(u8::is_ascii_whitespace)
    {
        start = leading + hashes + 1;
        let content_end = trailing_heading_end(source, start);
        outer_style = Style::new(Role::Heading).bold();
        builder.inline(start..content_end, outer_style);
        return builder.finish();
    }

    if let Some((prefix, content_start, ordered)) = list_prefix(source) {
        let marker = if ordered {
            source[prefix.clone()].to_owned()
        } else {
            "• ".to_owned()
        };
        builder.synthetic(&marker, prefix.start, prefix.end, Style::new(Role::Muted));
        start = content_start;
        if source[start..].starts_with("[ ] ")
            || source[start..].starts_with("[x] ")
            || source[start..].starts_with("[X] ")
        {
            let checked = source.as_bytes()[start + 1] != b' ';
            let glyph = if checked { "☑ " } else { "☐ " };
            let source_range = start..start + 3;
            let display_start = builder.text.len();
            builder.synthetic(glyph, start, start + 4, Style::new(Role::Accent));
            builder.task = Some(TaskCheckbox {
                display: display_start..builder.text.len() - 1,
                source: source_range,
                checked,
            });
            start += 4;
        }
    } else if leading < source.len() && source[leading..].starts_with(">") {
        let mut end = leading + 1;
        if source.as_bytes().get(end) == Some(&b' ') {
            end += 1;
        }
        builder.synthetic("│ ", leading, end, Style::new(Role::Quote));
        start = end;
        outer_style = Style::new(Role::Quote);
    }

    builder.inline(start..source.len(), outer_style);
    builder.finish()
}

fn trailing_heading_end(source: &str, start: usize) -> usize {
    let trimmed = source.trim_end();
    let hashes = trimmed.len() - trimmed.trim_end_matches('#').len();
    if hashes > 0 && trimmed.as_bytes().get(trimmed.len() - hashes - 1) == Some(&b' ') {
        trimmed[..trimmed.len() - hashes]
            .trim_end()
            .len()
            .max(start)
    } else {
        source.len()
    }
}

fn list_prefix(source: &str) -> Option<(Range<usize>, usize, bool)> {
    let leading = source.len() - source.trim_start_matches([' ', '\t']).len();
    let bytes = source.as_bytes();
    let mut end = leading;
    if matches!(bytes.get(end), Some(b'-') | Some(b'*') | Some(b'+'))
        && bytes.get(end + 1) == Some(&b' ')
    {
        return Some((leading..end + 2, end + 2, false));
    }
    let digits = end;
    while bytes.get(end).is_some_and(u8::is_ascii_digit) {
        end += 1;
    }
    if end > digits
        && matches!(bytes.get(end), Some(b'.') | Some(b')'))
        && bytes.get(end + 1) == Some(&b' ')
    {
        return Some((leading..end + 2, end + 2, true));
    }
    None
}

struct Builder<'a> {
    source: &'a str,
    text: String,
    offsets: Vec<usize>,
    spans: Vec<Span>,
    task: Option<TaskCheckbox>,
    wiki_links: Vec<WikiLink>,
}

impl<'a> Builder<'a> {
    fn new(source: &'a str) -> Self {
        Self {
            source,
            text: String::new(),
            offsets: vec![0],
            spans: Vec::new(),
            task: None,
            wiki_links: Vec::new(),
        }
    }

    fn synthetic(&mut self, text: &str, source_start: usize, source_end: usize, style: Style) {
        self.append(text, source_start, source_end, style, false);
    }

    fn original(&mut self, range: Range<usize>, style: Style) {
        let text = self.source[range.clone()].to_owned();
        self.append(&text, range.start, range.end, style, true);
    }

    fn inline(&mut self, range: Range<usize>, base_style: Style) {
        let mut cursor = range.start;
        while cursor < range.end {
            let rest = &self.source[cursor..range.end];
            if let Some(close) = rest.strip_prefix("![[").and_then(|s| s.find("]]")) {
                let inner_start = cursor + 3;
                let inner_end = inner_start + close;
                let inner = &self.source[inner_start..inner_end];
                let target = inner.split(['|', '#']).next().unwrap_or(inner).trim();
                let label = target
                    .rsplit('/')
                    .next()
                    .unwrap_or(target)
                    .rsplit_once('.')
                    .map(|(name, _)| name)
                    .unwrap_or(target);
                self.synthetic("▧ ", cursor, inner_start, Style::new(Role::Accent));
                self.synthetic(label, inner_start, inner_end, Style::new(Role::Muted));
                cursor = inner_end + 2;
                continue;
            }
            if let Some(label_close) = rest.strip_prefix("![").and_then(|s| s.find("]("))
                && let Some(target_close) = rest[label_close + 2..].find(')')
            {
                let alt_start = cursor + 2;
                let alt_end = alt_start + label_close;
                let end = cursor + label_close + 2 + target_close + 1;
                self.synthetic("▧ ", cursor, alt_start, Style::new(Role::Accent));
                self.original(alt_start..alt_end, Style::new(Role::Muted));
                cursor = end;
                continue;
            }
            if let Some(close) = rest.strip_prefix("[[").and_then(|s| s.find("]]")) {
                let inner_start = cursor + 2;
                let inner_end = inner_start + close;
                let inner = &self.source[inner_start..inner_end];
                let alias_start = inner.find('|').map(|at| at + 1);
                let visible_start = alias_start.map_or(inner_start, |at| inner_start + at);
                let target = inner
                    .split(['|', '#'])
                    .next()
                    .unwrap_or(inner)
                    .trim()
                    .to_owned();
                let before = self.text.len();
                self.original(
                    visible_start..inner_end,
                    Style::new(Role::WikiLink).underline(),
                );
                self.wiki_links.push(WikiLink {
                    display: before..self.text.len(),
                    target,
                });
                cursor = inner_end + 2;
                continue;
            }
            if let Some(label_close) = rest.strip_prefix('[').and_then(|s| s.find("]("))
                && let Some(target_close) = rest[label_close + 2..].find(')')
            {
                let label_start = cursor + 1;
                let label_end = label_start + label_close;
                let end = cursor + label_close + 2 + target_close + 1;
                self.original(label_start..label_end, Style::new(Role::Link).underline());
                cursor = end;
                continue;
            }

            let delimiter = ["**", "__", "~~", "`", "*", "_"]
                .into_iter()
                .find(|delimiter| rest.starts_with(delimiter));
            if let Some(delimiter) = delimiter
                && let Some(close) = rest[delimiter.len()..].find(delimiter)
                && close > 0
            {
                let inner_start = cursor + delimiter.len();
                let inner_end = inner_start + close;
                let mut style = base_style;
                match delimiter {
                    "**" | "__" => style.bold = true,
                    "~~" => style.strike = true,
                    "`" => {
                        style.role = Role::Code;
                        style.background = true;
                    }
                    _ => style.italic = true,
                }
                self.inline(inner_start..inner_end, style);
                cursor = inner_end + delimiter.len();
                continue;
            }

            let ch = rest.chars().next().expect("nonempty inline source");
            let end = cursor + ch.len_utf8();
            self.original(cursor..end, base_style);
            cursor = end;
        }
    }

    fn append(
        &mut self,
        text: &str,
        source_start: usize,
        source_end: usize,
        style: Style,
        exact: bool,
    ) {
        let display_start = self.text.len();
        if let Some(boundary) = self.offsets.last_mut() {
            *boundary = source_start;
        }
        for (byte, ch) in text.char_indices() {
            let source_at_char = if exact {
                source_start + byte
            } else {
                source_start
            };
            let bytes = ch.len_utf8();
            for _ in 0..bytes.saturating_sub(1) {
                self.offsets.push(source_at_char);
            }
            self.text.push(ch);
            let source_after_char = if exact {
                source_start + byte + bytes
            } else if byte + bytes == text.len() {
                source_end
            } else {
                source_start
            };
            self.offsets.push(source_after_char);
        }
        let display_end = self.text.len();
        if display_start < display_end {
            if let Some(last) = self.spans.last_mut()
                && last.range.end == display_start
                && last.style == style
            {
                last.range.end = display_end;
            } else {
                self.spans.push(Span {
                    range: display_start..display_end,
                    style,
                });
            }
        }
    }

    fn finish(self) -> PresentedLine {
        PresentedLine {
            text: self.text,
            source_offsets: self.offsets,
            highlighted: HighlightedLine {
                spans: self.spans,
                base: Style::new(Role::Text),
            },
            task: self.task,
            wiki_links: self.wiki_links,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markdown::highlight_line;

    #[test]
    fn hides_heading_list_and_inline_markers_without_losing_source_positions() {
        let source = "## A **bold** thought";
        let rendered = present_line(source, &highlight_line(source), true, false);
        assert_eq!(rendered.text, "A bold thought");
        assert_eq!(rendered.source_offset(2), 7);
    }

    #[test]
    fn maps_alias_wikilinks_and_task_checkboxes() {
        let source = "- [ ] Read [[A note|the note]]";
        let rendered = present_line(source, &highlight_line(source), true, false);
        assert_eq!(rendered.text, "• ☐ Read the note");
        assert_eq!(rendered.wiki_links[0].target, "A note");
        assert_eq!(
            &rendered.text[rendered.wiki_links[0].display.clone()],
            "the note"
        );
        let task = rendered.task.unwrap();
        assert!(!task.checked);
        assert_eq!(&source[task.source], "[ ]");
    }

    #[test]
    fn hides_markdown_link_and_image_targets_from_the_writing_view() {
        let source = "See [the guide](guide.md) and ![diagram](diagram.png)";
        let rendered = present_line(source, &highlight_line(source), true, false);
        assert_eq!(rendered.text, "See the guide and ▧ diagram");
        assert!(rendered.source_offset(rendered.text.len()) <= source.len());
    }
}
