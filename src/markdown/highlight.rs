//! A fast, line-oriented Markdown highlighter for the source editor.
//!
//! This is intentionally not a full Markdown parser. It recognizes the
//! constructs Nodus edits (headings, lists, tasks, quotes, fences, links,
//! WikiLinks, inline code, emphasis) and produces contiguous styled spans for
//! every line. Reading mode uses the separate document parser.

use super::code::{Code, Token};
use std::ops::Range;

#[path = "highlight/cache.rs"]
mod cache;
pub use cache::{HighlightCache, LineChange};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Role {
    #[default]
    Text,
    Muted,
    Heading,
    Accent,
    Link,
    WikiLink,
    Code,
    Fenced(Token),
    Quote,
    Success,
    Danger,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Style {
    pub role: Role,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub background: bool,
}

impl Style {
    pub const fn new(role: Role) -> Self {
        Self {
            role,
            bold: false,
            italic: false,
            underline: false,
            strike: false,
            background: false,
        }
    }

    pub const fn bold(mut self) -> Self {
        self.bold = true;
        self
    }

    pub const fn italic(mut self) -> Self {
        self.italic = true;
        self
    }

    pub const fn underline(mut self) -> Self {
        self.underline = true;
        self
    }

    pub const fn strike(mut self) -> Self {
        self.strike = true;
        self
    }

    pub const fn background(mut self) -> Self {
        self.background = true;
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub range: Range<usize>,
    pub style: Style,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HighlightedLine {
    pub spans: Vec<Span>,
    pub base: Style,
}

/// Highlight a whole document, tracking fenced code and frontmatter.
pub fn highlight_document(text: &str) -> Vec<HighlightedLine> {
    let mut state = State::default();
    text.split('\n')
        .enumerate()
        .map(|(index, line)| {
            let line = line.strip_suffix('\r').unwrap_or(line);
            state.line(line, index)
        })
        .collect()
}

/// Highlight a single line as a paragraph. Useful for tests and for text that
/// is not part of a document.
pub fn highlight_line(line: &str) -> HighlightedLine {
    State::default().line(line, 0)
}

#[derive(Clone, Default, PartialEq, Eq)]
struct State {
    in_frontmatter: bool,
    fence: Option<(char, usize, Code)>,
}

impl State {
    fn line(&mut self, line: &str, index: usize) -> HighlightedLine {
        let trimmed = line.trim();

        if index == 0 && trimmed == "---" {
            self.in_frontmatter = true;
            return plain(line, Style::new(Role::Muted));
        }
        if self.in_frontmatter {
            if trimmed == "---" || trimmed == "..." {
                self.in_frontmatter = false;
            }
            return plain(line, Style::new(Role::Muted));
        }

        if let Some((fence_char, fence_len, code)) = &mut self.fence {
            let run = trimmed.chars().take_while(|ch| *ch == *fence_char).count();
            let closing = run >= *fence_len && trimmed[run..].trim().is_empty();
            if closing {
                self.fence = None;
                return plain(line, Style::new(Role::Muted));
            }
            return HighlightedLine {
                base: Style::new(Role::Code).background(),
                spans: code
                    .line(line)
                    .map(|(range, token)| Span {
                        range,
                        style: Style::new(Role::Fenced(token)).background(),
                    })
                    .collect(),
            };
        }
        if let Some((fence_char, fence_len)) = opening_fence(trimmed) {
            self.fence = Some((fence_char, fence_len, Code::new(&trimmed[fence_len..])));
            return plain(line, Style::new(Role::Muted));
        }

        if line.is_empty() {
            return plain(line, Style::new(Role::Text));
        }

        if is_rule(line) {
            return plain(line, Style::new(Role::Muted));
        }

        let mut builder = Builder::new(line);

        if let Some((marker, content_start)) = heading(line) {
            builder.push(marker, Style::new(Role::Muted));
            let content_end = heading_content_end(line, content_start);
            if content_end < line.len() {
                builder.push(content_end..line.len(), Style::new(Role::Muted));
            }
            parse_inline(
                &mut builder,
                line,
                content_start..content_end,
                Style::new(Role::Heading).bold(),
            );
            return builder.finish(Style::new(Role::Heading).bold());
        }

        if let Some((prefixes, content_start)) = quote_prefix(line) {
            for prefix in prefixes {
                builder.push(prefix, Style::new(Role::Muted));
            }
            let base = Style::new(Role::Quote);
            if let Some((marker, after_marker)) = list_marker(line, content_start) {
                builder.push(marker, Style::new(Role::Muted));
                let after_checkbox = parse_checkbox(&mut builder, line, after_marker);
                parse_inline(&mut builder, line, after_checkbox..line.len(), base);
            } else {
                parse_inline(&mut builder, line, content_start..line.len(), base);
            }
            return builder.finish(base);
        }

        if let Some((marker, after_marker)) = list_marker(line, 0) {
            builder.push(marker, Style::new(Role::Muted));
            let after_checkbox = parse_checkbox(&mut builder, line, after_marker);
            parse_inline(
                &mut builder,
                line,
                after_checkbox..line.len(),
                Style::new(Role::Text),
            );
            return builder.finish(Style::new(Role::Text));
        }

        parse_inline(&mut builder, line, 0..line.len(), Style::new(Role::Text));
        builder.finish(Style::new(Role::Text))
    }
}

fn plain(line: &str, base: Style) -> HighlightedLine {
    HighlightedLine {
        spans: if line.is_empty() {
            Vec::new()
        } else {
            vec![Span {
                range: 0..line.len(),
                style: base,
            }]
        },
        base,
    }
}

fn opening_fence(trimmed: &str) -> Option<(char, usize)> {
    let first = trimmed.chars().next()?;
    if first != '`' && first != '~' {
        return None;
    }
    let len = trimmed.chars().take_while(|ch| *ch == first).count();
    (len >= 3).then_some((first, len))
}

fn is_rule(line: &str) -> bool {
    let trimmed = line.trim();
    if trimmed.len() < 3 {
        return false;
    }
    let mut marker = None;
    let mut count = 0;
    for ch in trimmed.chars() {
        if ch == ' ' || ch == '\t' {
            continue;
        }
        if !matches!(ch, '-' | '*' | '_') {
            return false;
        }
        match marker {
            Some(existing) if existing != ch => return false,
            None => marker = Some(ch),
            _ => {}
        }
        count += 1;
    }
    count >= 3
}

fn heading(line: &str) -> Option<(Range<usize>, usize)> {
    let indent = line.len() - line.trim_start_matches(' ').len();
    if indent > 3 {
        return None;
    }
    let rest = &line[indent..];
    let hashes = rest.chars().take_while(|ch| *ch == '#').count();
    if !(1..=6).contains(&hashes) {
        return None;
    }
    let after = &rest[hashes..];
    if !after.is_empty() && !after.starts_with(' ') {
        return None;
    }
    let content_start = indent + hashes + usize::from(after.starts_with(' '));
    Some((indent..indent + hashes, content_start))
}

fn heading_content_end(line: &str, content_start: usize) -> usize {
    let trimmed_end = line.trim_end_matches('#');
    if trimmed_end.len() < content_start {
        return line.len();
    }
    let hashes = line.len() - trimmed_end.len();
    if hashes == 0 {
        return line.len();
    }
    let before_hashes = trimmed_end.trim_end();
    if before_hashes.len() < content_start {
        return line.len();
    }
    if before_hashes.len() == trimmed_end.len() {
        // No whitespace before the trailing hashes: they are content.
        return line.len();
    }
    before_hashes.len()
}

fn quote_prefix(line: &str) -> Option<(Vec<Range<usize>>, usize)> {
    let mut index = line.len() - line.trim_start_matches(' ').len();
    if line.as_bytes().get(index) != Some(&b'>') {
        return None;
    }
    let mut prefixes = Vec::new();
    loop {
        if line.as_bytes().get(index) != Some(&b'>') {
            break;
        }
        let start = index;
        index += 1;
        if line.as_bytes().get(index) == Some(&b' ') {
            index += 1;
        }
        prefixes.push(start..index);
        while line.as_bytes().get(index) == Some(&b' ') {
            index += 1;
        }
    }
    Some((prefixes, index))
}

fn list_marker(line: &str, from: usize) -> Option<(Range<usize>, usize)> {
    let bytes = line.as_bytes();
    let mut index = from;
    while matches!(bytes.get(index), Some(b' ') | Some(b'\t')) {
        index += 1;
    }
    if index >= bytes.len() {
        return None;
    }
    if matches!(bytes[index], b'-' | b'*' | b'+') && bytes.get(index + 1) == Some(&b' ') {
        return Some((index..index + 2, index + 2));
    }
    let digits_start = index;
    while bytes.get(index).is_some_and(u8::is_ascii_digit) {
        index += 1;
    }
    if index > digits_start
        && matches!(bytes.get(index), Some(b'.') | Some(b')'))
        && bytes.get(index + 1) == Some(&b' ')
    {
        return Some((digits_start..index + 2, index + 2));
    }
    None
}

fn parse_checkbox(builder: &mut Builder<'_>, line: &str, from: usize) -> usize {
    let rest = &line[from..];
    if rest.len() >= 4
        && rest.starts_with('[')
        && rest.as_bytes()[2] == b']'
        && rest.as_bytes()[3] == b' '
    {
        let checked = matches!(rest.as_bytes()[1], b'x' | b'X');
        let style = if checked {
            Style::new(Role::Success)
        } else {
            Style::new(Role::Accent)
        };
        builder.push(from..from + 4, style);
        from + 4
    } else {
        from
    }
}

struct Builder<'a> {
    line: &'a str,
    spans: Vec<Span>,
}

impl<'a> Builder<'a> {
    fn new(line: &'a str) -> Self {
        Self {
            line,
            spans: Vec::new(),
        }
    }

    fn push(&mut self, range: Range<usize>, style: Style) {
        if range.start >= range.end || range.start >= self.line.len() {
            return;
        }
        let range = range.start..range.end.min(self.line.len());
        if let Some(last) = self.spans.last_mut()
            && last.style == style
            && last.range.end == range.start
        {
            last.range.end = range.end;
            return;
        }
        self.spans.push(Span { range, style });
    }

    fn finish(mut self, base: Style) -> HighlightedLine {
        self.spans.sort_by_key(|span| span.range.start);
        let mut spans = Vec::with_capacity(self.spans.len() + 1);
        let mut cursor = 0usize;
        for span in self.spans {
            let start = span.range.start.max(cursor);
            let end = span.range.end.max(start);
            if start > cursor {
                push_merged(&mut spans, cursor..start, base);
            }
            if end > start {
                push_merged(&mut spans, start..end, span.style);
            }
            cursor = end;
        }
        if cursor < self.line.len() {
            push_merged(&mut spans, cursor..self.line.len(), base);
        }
        HighlightedLine { spans, base }
    }
}

fn push_merged(spans: &mut Vec<Span>, range: Range<usize>, style: Style) {
    if range.start >= range.end {
        return;
    }
    if let Some(last) = spans.last_mut()
        && last.style == style
        && last.range.end == range.start
    {
        last.range.end = range.end;
        return;
    }
    spans.push(Span { range, style });
}

fn parse_inline(builder: &mut Builder<'_>, line: &str, range: Range<usize>, base: Style) {
    let mut cursor = range.start;
    let end = range.end;
    while cursor < end {
        let rest = &line[cursor..end];

        if rest.starts_with("[[")
            && let Some(close) = find_unescaped(line, "]]", cursor + 2)
            && close + 2 <= end
        {
            let inner = &line[cursor + 2..close];
            if let Some((target, heading, label)) = super::wikilink::parse_wikilink_inner(inner) {
                builder.push(cursor..cursor + 2, Style::new(Role::Muted));
                let target_start = cursor + 2;
                let target_end = target_start + target.len();
                builder.push(
                    target_start..target_end,
                    Style::new(Role::WikiLink).underline(),
                );
                let mut marker = target_end;
                if let Some(heading) = heading {
                    let heading_start = line[marker..close].find('#').map(|i| marker + i);
                    if let Some(heading_start) = heading_start {
                        builder.push(heading_start..heading_start + 1, Style::new(Role::Muted));
                        builder.push(
                            heading_start + 1..heading_start + 1 + heading.len(),
                            Style::new(Role::WikiLink).underline(),
                        );
                        marker = heading_start + 1 + heading.len();
                    }
                }
                if let Some(label) = label {
                    if let Some(pipe) = line[marker..close].find('|') {
                        builder.push(marker + pipe..marker + pipe + 1, Style::new(Role::Muted));
                        let label_start = marker + pipe + 1;
                        builder.push(
                            label_start..label_start + label.len(),
                            Style::new(Role::WikiLink).underline(),
                        );
                    }
                }
                builder.push(close..close + 2, Style::new(Role::Muted));
                cursor = close + 2;
                continue;
            }
        }

        if rest.starts_with("![")
            && let Some((label_end, url_end)) = link_parts(line, cursor + 2, end)
        {
            builder.push(cursor..cursor + 2, Style::new(Role::Muted));
            builder.push(cursor + 2..label_end, Style::new(Role::Link).underline());
            builder.push(label_end..label_end + 2, Style::new(Role::Muted));
            builder.push(label_end + 2..url_end, Style::new(Role::Muted));
            builder.push(url_end..url_end + 1, Style::new(Role::Muted));
            cursor = url_end + 1;
            continue;
        }

        if rest.starts_with('[')
            && let Some((label_end, url_end)) = link_parts(line, cursor + 1, end)
        {
            builder.push(cursor..cursor + 1, Style::new(Role::Muted));
            parse_inline(
                builder,
                line,
                cursor + 1..label_end,
                Style::new(Role::Link).underline(),
            );
            builder.push(label_end..label_end + 2, Style::new(Role::Muted));
            builder.push(label_end + 2..url_end, Style::new(Role::Muted));
            builder.push(url_end..url_end + 1, Style::new(Role::Muted));
            cursor = url_end + 1;
            continue;
        }

        if rest.starts_with('`') {
            let run = rest.bytes().take_while(|byte| *byte == b'`').count();
            let marker = "`".repeat(run);
            if let Some(close) = find_unescaped(line, &marker, cursor + run)
                && close + run <= end
            {
                builder.push(cursor..cursor + run, Style::new(Role::Muted));
                builder.push(cursor + run..close, Style::new(Role::Code).background());
                builder.push(close..close + run, Style::new(Role::Muted));
                cursor = close + run;
                continue;
            }
        }

        if rest.starts_with("**") || rest.starts_with("__") {
            let marker = &rest[..2];
            if let Some(close) = find_unescaped(line, marker, cursor + 2)
                && close > cursor + 2
                && close + 2 <= end
            {
                builder.push(cursor..cursor + 2, Style::new(Role::Muted));
                parse_inline(
                    builder,
                    line,
                    cursor + 2..close,
                    Style { bold: true, ..base },
                );
                builder.push(close..close + 2, Style::new(Role::Muted));
                cursor = close + 2;
                continue;
            }
        }

        if rest.starts_with("~~")
            && let Some(close) = find_unescaped(line, "~~", cursor + 2)
            && close > cursor + 2
            && close + 2 <= end
        {
            builder.push(cursor..cursor + 2, Style::new(Role::Muted));
            parse_inline(
                builder,
                line,
                cursor + 2..close,
                Style {
                    strike: true,
                    ..base
                },
            );
            builder.push(close..close + 2, Style::new(Role::Muted));
            cursor = close + 2;
            continue;
        }

        if (rest.starts_with('*') || rest.starts_with('_'))
            && !rest.starts_with("**")
            && !rest.starts_with("__")
        {
            let marker = &rest[..1];
            if let Some(close) = find_unescaped(line, marker, cursor + 1)
                && close > cursor + 1
                && close < end
            {
                builder.push(cursor..cursor + 1, Style::new(Role::Muted));
                parse_inline(
                    builder,
                    line,
                    cursor + 1..close,
                    Style {
                        italic: true,
                        ..base
                    },
                );
                builder.push(close..close + 1, Style::new(Role::Muted));
                cursor = close + 1;
                continue;
            }
        }

        if rest.starts_with('<')
            && let Some(close) = rest.find('>')
            && close > 1
        {
            let url = &rest[1..close];
            if url.starts_with("http://") || url.starts_with("https://") || url.contains('@') {
                builder.push(cursor..cursor + 1, Style::new(Role::Muted));
                builder.push(
                    cursor + 1..cursor + close,
                    Style::new(Role::Link).underline(),
                );
                builder.push(cursor + close..cursor + close + 1, Style::new(Role::Muted));
                cursor += close + 1;
                continue;
            }
        }

        let next = rest.chars().next().map(char::len_utf8).unwrap_or(1);
        builder.push(cursor..cursor + next, base);
        cursor += next;
    }
}

/// Given the start of link label text, return `(label_end, url_end)` where
/// `label_end` points at `](` and `url_end` points at the closing `)`.
fn link_parts(line: &str, label_start: usize, end: usize) -> Option<(usize, usize)> {
    let close_bracket = line[label_start..end].find("](")? + label_start;
    let close_paren = line[close_bracket + 2..end].find(')')? + close_bracket + 2;
    Some((close_bracket, close_paren))
}

fn find_unescaped(line: &str, needle: &str, from: usize) -> Option<usize> {
    let mut index = from;
    while index <= line.len() {
        let found = line[index..].find(needle)? + index;
        if !is_escaped(line, found) {
            return Some(found);
        }
        index = found + needle.len();
    }
    None
}

fn is_escaped(line: &str, index: usize) -> bool {
    let mut backslashes = 0;
    let mut cursor = index;
    while cursor > 0 && line.as_bytes()[cursor - 1] == b'\\' {
        backslashes += 1;
        cursor -= 1;
    }
    backslashes % 2 == 1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn span_with(line: &HighlightedLine, range: Range<usize>) -> Option<Style> {
        line.spans
            .iter()
            .find(|span| span.range == range)
            .map(|span| span.style)
    }

    fn assert_covers(line: &HighlightedLine, text: &str) {
        let mut cursor = 0;
        for span in &line.spans {
            assert_eq!(span.range.start, cursor, "gap before {span:?} in {text:?}");
            assert!(span.range.end > span.range.start);
            cursor = span.range.end;
        }
        assert_eq!(cursor, text.len(), "spans do not cover {text:?}");
    }

    #[test]
    fn heading_has_marker_and_bold_content() {
        let line = highlight_line("## Design");
        assert_covers(&line, "## Design");
        assert_eq!(line.spans[0].range, 0..2);
        assert_eq!(line.spans[0].style.role, Role::Muted);
        let style = span_with(&line, 2..9).expect("heading content span");
        assert_eq!(style.role, Role::Heading);
        assert!(style.bold);
    }

    #[test]
    fn bold_italic_code_and_link_are_styled() {
        let text = "A **bold** and *italic* `code` [link](https://nodus.app).";
        let line = highlight_line(text);
        assert_covers(&line, text);
        assert!(span_with(&line, 4..8).is_some_and(|style| style.bold));
        assert!(span_with(&line, 16..22).is_some_and(|style| style.italic));
        assert!(
            line.spans
                .iter()
                .any(|span| span.style.role == Role::Code && span.style.background)
        );
        assert!(
            line.spans
                .iter()
                .any(|span| span.style.role == Role::Link && span.style.underline)
        );
    }

    #[test]
    fn wikilinks_are_styled() {
        let text = "See [[Nodus|the app]].";
        let line = highlight_line(text);
        assert_covers(&line, text);
        assert!(span_with(&line, 6..11).is_some_and(|style| style.role == Role::WikiLink));
        assert!(span_with(&line, 12..19).is_some_and(|style| style.role == Role::WikiLink));
    }

    #[test]
    fn task_list_markers() {
        let done = highlight_line("- [x] shipped");
        assert_covers(&done, "- [x] shipped");
        assert!(
            done.spans
                .iter()
                .any(|span| span.style.role == Role::Success)
        );
        let open = highlight_line("- [ ] next");
        assert!(
            open.spans
                .iter()
                .any(|span| span.style.role == Role::Accent)
        );
    }

    #[test]
    fn quotes_use_quote_base() {
        let line = highlight_line("> a thought");
        assert_covers(&line, "> a thought");
        assert_eq!(line.base.role, Role::Quote);
    }

    #[test]
    fn fenced_code_tracks_state() {
        let lines = highlight_document("before\n```rust\nlet x = 1;\n```\nafter");
        assert_eq!(lines[0].base.role, Role::Text);
        assert_eq!(lines[1].base.role, Role::Muted);
        assert_eq!(lines[2].base.role, Role::Code);
        assert!(lines[2].base.background);
        assert_eq!(lines[3].base.role, Role::Muted);
        assert_eq!(lines[4].base.role, Role::Text);
    }

    #[test]
    fn frontmatter_is_dimmed() {
        let lines = highlight_document("---\ntitle: Nodus\n---\n# Hi");
        assert_eq!(lines[0].base.role, Role::Muted);
        assert_eq!(lines[1].base.role, Role::Muted);
        assert_eq!(lines[2].base.role, Role::Muted);
        assert_eq!(lines[3].base.role, Role::Heading);
    }

    #[test]
    fn empty_lines_have_base_style() {
        let lines = highlight_document("");
        assert_eq!(lines.len(), 1);
        assert!(lines[0].spans.is_empty());
        let lines = highlight_document("```\n\n```");
        assert_eq!(lines[1].base.role, Role::Code);
    }

    #[test]
    fn rule_is_dimmed() {
        let line = highlight_line("---");
        assert_eq!(line.base.role, Role::Muted);
    }
}
