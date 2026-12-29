//! Parsed, framework-independent reading view. HTML remains literal text.

use std::{
    cell::{Cell, RefCell},
    ops::Range,
    rc::Rc,
};

use pulldown_cmark::{CodeBlockKind, Event, LinkType, Options, Parser, Tag};

use crate::backlinks::LinkResolution;
use crate::notes::NoteId;

#[path = "reading/find_cache.rs"]
mod find_cache;
#[path = "reading/layout.rs"]
mod layout;
pub(crate) use layout::math_prefixes;

/// Maximum number of nested note embeds rendered below the host note.
pub const MAX_EMBED_DEPTH: usize = 8;

/// Source lines parsed into one rendered chunk. The first chunk keeps initial
/// reading-mode rendering bounded; later chunks continue from `next_line`.
pub const PREVIEW_LINE_LIMIT: usize = 500;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadingDocument {
    pub blocks: Vec<Block>,
    /// Source byte offset for each top-level block.
    pub source_offsets: Vec<usize>,
    pub truncated: bool,
    /// Zero-based source line where the next chunk starts when truncated, or
    /// the total line count when the document is complete.
    pub next_line: usize,
}

/// A note's parsed reading content and the source extent the reader loaded.
/// Revisions invalidate parsed blocks while retaining the loaded extent.
#[derive(Debug, Default)]
pub struct ReadingCache {
    cached: RefCell<Option<(u64, Rc<ReadingDocument>)>>,
    loaded_lines: Cell<usize>,
    context: RefCell<Option<(u64, Rc<ReferenceContext>)>>,
    find: find_cache::ReadingFindCache,
}

impl ReadingCache {
    fn with_cache<T>(
        &self,
        source: &str,
        revision: u64,
        operation: impl FnOnce(&mut Rc<ReadingDocument>, &ReferenceContext) -> T,
    ) -> T {
        let mut context = self.context.borrow_mut();
        if context
            .as_ref()
            .is_none_or(|(current, _)| *current != revision)
        {
            *context = Some((revision, Rc::new(ReferenceContext::new(source))));
        }
        let context = &context.as_ref().expect("initialized reference context").1;
        let mut cached = self.cached.borrow_mut();
        if cached
            .as_ref()
            .is_none_or(|(current, _)| *current != revision)
        {
            let mut document = parse_from_context(source, 0, context);
            while document.truncated && document.next_line < self.loaded_lines.get() {
                document.append_from_context(source, context);
            }
            *cached = Some((revision, Rc::new(document)));
        }
        let document = &mut cached.as_mut().expect("initialized reading cache").1;
        let result = operation(document, context);
        self.loaded_lines.set(document.next_line);
        result
    }

    pub fn block_for_offset(&self, source: &str, revision: u64, offset: usize) -> usize {
        self.with_cache(source, revision, |document, context| {
            while document.truncated && byte_offset_for_line(source, document.next_line) <= offset {
                if !Rc::make_mut(document).append_from_context(source, context) {
                    break;
                }
            }
            document
                .source_offsets
                .partition_point(|start| *start <= offset)
                .saturating_sub(1)
        })
    }

    pub fn document(&self, source: &str, revision: u64) -> Rc<ReadingDocument> {
        self.with_cache(source, revision, |document, _| document.clone())
    }

    pub fn matches(&self, source: &str, revision: u64, query: &str) -> Rc<Vec<ReadingMatch>> {
        self.find.matches(&self.document(source, revision), query)
    }

    pub fn load_more(&self, source: &str, revision: u64) -> bool {
        self.with_cache(source, revision, |document, context| {
            Rc::make_mut(document).append_from_context(source, context)
        })
    }

    pub fn heading(&self, source: &str, revision: u64, heading: &str) -> Option<usize> {
        self.with_cache(source, revision, |document, context| {
            loop {
                if let Some(index) = heading_index(document, heading) {
                    break Some(index);
                }
                if !Rc::make_mut(document).append_from_context(source, context) {
                    break None;
                }
            }
        })
    }

    pub fn loaded_lines(&self) -> usize {
        self.loaded_lines.get()
    }

    pub fn restore_loaded_lines(&self, lines: usize) {
        self.loaded_lines.set(lines);
        self.cached.borrow_mut().take();
    }
}

impl ReadingDocument {
    /// Append a bounded source chunk, retaining table rows across boundaries.
    pub fn append_from(&mut self, markdown: &str) -> bool {
        if !self.truncated {
            return false;
        }
        self.append_from_context(markdown, &ReferenceContext::new(markdown))
    }

    fn append_from_context(&mut self, markdown: &str, context: &ReferenceContext) -> bool {
        if !self.truncated {
            return false;
        }
        let start = byte_offset_for_line(markdown, self.next_line);
        let continuing_table = open_fence_before(markdown, start).is_none()
            && open_table_before(markdown, start).is_some();
        let mut next = parse_from_context(markdown, self.next_line, context);
        let merge = continuing_table
            && matches!((self.blocks.last(), next.blocks.first()),
            (Some(Block::Table { alignments: a, head: h, .. }), Some(Block::Table { alignments: b, head: k, .. })) if a == b && h == k);
        if merge {
            next.source_offsets.remove(0);
            let Block::Table { rows, .. } = next.blocks.remove(0) else {
                unreachable!()
            };
            if let Some(Block::Table { rows: existing, .. }) = self.blocks.last_mut() {
                existing.extend(rows);
            }
        }
        self.blocks.extend(next.blocks);
        self.source_offsets.extend(next.source_offsets);
        self.truncated = next.truncated;
        self.next_line = next.next_line;
        true
    }

    pub fn load_through_heading(&mut self, markdown: &str, heading: &str) -> Option<usize> {
        let context = ReferenceContext::new(markdown);
        loop {
            if let Some(index) = heading_index(self, heading) {
                return Some(index);
            }
            if !self.append_from_context(markdown, &context) {
                return None;
            }
        }
    }
}

/// Per-column alignment carried from the Markdown table delimiter row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableAlignment {
    None,
    Left,
    Center,
    Right,
}

/// One case-insensitive match in a top-level block's visible text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadingMatch {
    pub block: usize,
    /// Byte range within the block's flattened visible text.
    pub range: Range<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    Paragraph(Vec<Inline>),
    Heading {
        level: u8,
        content: Vec<Inline>,
    },
    Code {
        language: String,
        text: String,
    },
    Quote(Vec<Block>),
    Callout {
        kind: String,
        title: Vec<Inline>,
        collapsed: Option<bool>,
        blocks: Vec<Block>,
    },
    Math(String),
    List {
        start: Option<u64>,
        items: Vec<ListItem>,
    },
    Rule,
    Table {
        alignments: Vec<TableAlignment>,
        head: Vec<Vec<Inline>>,
        rows: Vec<Vec<Vec<Inline>>>,
    },
    Html(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListItem {
    pub task: Option<TaskMarker>,
    pub blocks: Vec<Block>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskMarker {
    pub range: Range<usize>,
    pub checked: bool,
}

/// Return a one-character edit only when the source still has the expected task.
pub fn task_toggle_edit(source: &str, marker: &TaskMarker) -> Option<(Range<usize>, &'static str)> {
    let text = source.get(marker.range.clone())?;
    let checked = match text {
        "[ ]" => false,
        "[x]" | "[X]" => true,
        _ => return None,
    };
    (checked == marker.checked).then(|| {
        (
            marker.range.start + 1..marker.range.start + 2,
            if checked { " " } else { "x" },
        )
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Inline {
    pub text: String,
    pub style: InlineStyle,
}

/// A note embed parsed from `![[Target#Heading|Label]]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WikiEmbed {
    pub target: String,
    pub heading: Option<String>,
    pub label: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InlineStyle {
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    pub strike: bool,
    pub link: Option<String>,
    pub wiki_link: Option<String>,
    pub image: Option<String>,
    pub math: Option<String>,
    pub note_embed: Option<WikiEmbed>,
}

pub fn parse(markdown: &str) -> ReadingDocument {
    parse_from(markdown, 0)
}

/// Parse the chunk starting at zero-based source line `first_line`.
///
/// Byte offsets stay absolute in `markdown`, so task markers and inline links
/// in later chunks still point at the original source. When a chunk starts
/// inside a fenced code block, the opener is prepended for parsing and its
/// length is subtracted from the offset so positions remain aligned.
pub fn parse_from(markdown: &str, first_line: usize) -> ReadingDocument {
    parse_from_context(markdown, first_line, &ReferenceContext::new(markdown))
}

#[derive(Debug, Default)]
struct ReferenceContext {
    definitions: String,
}

impl ReferenceContext {
    fn new(markdown: &str) -> Self {
        let body = without_frontmatter(markdown.strip_prefix('\u{feff}').unwrap_or(markdown));
        let mut definitions = String::new();
        // Avoid a document-wide parser prepass for the common reference-free
        // case. Reference-bearing documents need the block parser's authoritative
        // definitions (excluding code/HTML). ReadingCache does this once per
        // revision, retains only definitions, and drops the temporary block tree.
        if body.contains("]:") {
            let parser = Parser::new_ext(body, reading_options());
            for (_, definition) in parser.reference_definitions().iter() {
                definitions.push_str(&body[definition.span.clone()]);
                definitions.push_str("\n\n");
            }
        }
        Self { definitions }
    }
}

fn reading_options() -> Options {
    Options::ENABLE_TABLES
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_WIKILINKS
        | Options::ENABLE_MATH
}

fn parse_from_context(
    markdown: &str,
    first_line: usize,
    context: &ReferenceContext,
) -> ReadingDocument {
    let requested_start = byte_offset_for_line(markdown, first_line);
    let without_bom = markdown.strip_prefix('\u{feff}').unwrap_or(markdown);
    let body = without_frontmatter(without_bom);
    let body_start = markdown.len() - body.len();
    let start = requested_start.max(body_start);
    let tail = &markdown[start..];
    let cutoff = tail
        .match_indices('\n')
        .nth(PREVIEW_LINE_LIMIT - 1)
        .map(|(byte, _)| start + byte + 1);
    let mut end = cutoff.unwrap_or(markdown.len());
    // Keep a table's header and delimiter together. Body rows continue with a
    // synthetic header when they span a later boundary.
    if end < markdown.len() && open_fence_before(markdown, end).is_none() {
        let header_start = markdown[start..end]
            .trim_end_matches('\n')
            .rfind('\n')
            .map_or(start, |byte| start + byte + 1);
        let delimiter = markdown[end..]
            .split_inclusive('\n')
            .next()
            .unwrap_or_default();
        if header_start > start && table_header(&markdown[header_start..end], delimiter).is_some() {
            end = header_start;
        }
    }
    let truncated = end < markdown.len();
    let source = &markdown[start..end];
    let mut source_offset = start as isize;
    let fence = if start > body_start {
        open_fence_before(markdown, start).or_else(|| open_table_before(markdown, start))
    } else {
        None
    };
    let mut prefix = context.definitions.clone();
    if let Some(fence) = fence {
        prefix.push_str(&fence);
    }
    source_offset -= prefix.len() as isize;
    let prefixed = format!("{prefix}{source}");
    let source = prefixed.as_str();
    let options = reading_options();
    let mut starts = Vec::new();
    let mut event_depth = 0usize;
    let mut events =
        Parser::new_ext(source, options)
            .into_offset_iter()
            .inspect(|(event, range)| {
                if event_depth == 0 && !matches!(event, Event::End(_)) {
                    starts
                        .push((range.start as isize + source_offset).max(start as isize) as usize);
                }
                match event {
                    Event::Start(_) => event_depth += 1,
                    Event::End(_) => event_depth = event_depth.saturating_sub(1),
                    _ => {}
                }
            });
    let nodes = collect_nodes(&mut events, source, source_offset, 0);
    let next_line = if truncated {
        first_line
            + markdown[requested_start..end]
                .bytes()
                .filter(|byte| *byte == b'\n')
                .count()
    } else {
        line_count(markdown)
    };
    let mut parsed_blocks = Vec::new();
    let mut source_offsets = Vec::new();
    for (node, start) in nodes.iter().zip(starts) {
        let mut parsed = blocks(std::slice::from_ref(node));
        source_offsets.extend(std::iter::repeat_n(start, parsed.len()));
        parsed_blocks.append(&mut parsed);
    }
    ReadingDocument {
        blocks: parsed_blocks,
        source_offsets,
        truncated,
        next_line,
    }
}

fn table_header(header: &str, delimiter: &str) -> Option<String> {
    let candidate = format!(
        "{}\n{}\n",
        header.trim_end_matches(['\r', '\n']),
        delimiter.trim_end_matches(['\r', '\n'])
    );
    matches!(
        Parser::new_ext(&candidate, Options::ENABLE_TABLES).next(),
        Some(Event::Start(Tag::Table(_)))
    )
    .then_some(candidate)
}

fn open_table_before(markdown: &str, offset: usize) -> Option<String> {
    let lines: Vec<_> = markdown[..offset]
        .split_inclusive('\n')
        .rev()
        .take_while(|line| !line.trim().is_empty())
        .collect();
    for (index, pair) in lines.windows(2).enumerate().rev() {
        if pair[0].contains('-')
            && pair[0]
                .chars()
                .all(|ch| ch.is_whitespace() || matches!(ch, '|' | ':' | '-'))
            && let Some(header) = table_header(pair[1], pair[0])
        {
            let start = offset
                - lines[..index + 2]
                    .iter()
                    .map(|line| line.len())
                    .sum::<usize>();
            let candidate = &markdown[start..offset];
            if matches!(Parser::new_ext(candidate, Options::ENABLE_TABLES).into_offset_iter().next(),
                Some((Event::Start(Tag::Table(_)), range)) if range.end == candidate.len())
            {
                return Some(header);
            }
        }
    }
    None
}

fn byte_offset_for_line(text: &str, line: usize) -> usize {
    if line == 0 {
        return 0;
    }
    match text.match_indices('\n').nth(line - 1) {
        Some((byte, _)) => byte + 1,
        None => text.len(),
    }
}

fn line_count(text: &str) -> usize {
    if text.is_empty() {
        0
    } else {
        text.bytes().filter(|byte| *byte == b'\n').count() + usize::from(!text.ends_with('\n'))
    }
}

/// Return a synthetic opener when `offset` falls inside a fenced code block.
fn open_fence_before(markdown: &str, offset: usize) -> Option<String> {
    let mut open: Option<(char, usize, String)> = None;
    let mut cursor = 0;
    for line in markdown.split_inclusive('\n') {
        if cursor >= offset {
            break;
        }
        cursor += line.len();
        let bare = line.trim_end_matches(['\r', '\n']);
        let trimmed = bare.trim_start_matches(' ');
        if bare.len() - trimmed.len() > 3 {
            continue;
        }
        if let Some((ch, len, _)) = &open {
            let fence = trimmed.chars().take_while(|c| c == ch).count();
            let rest = trimmed.get(fence..).unwrap_or_default().trim();
            if fence >= *len && rest.is_empty() {
                open = None;
            }
        } else if let Some(first) = trimmed.chars().next()
            && matches!(first, '`' | '~')
        {
            let len = trimmed.chars().take_while(|c| *c == first).count();
            if len >= 3 {
                open = Some((first, len, line.to_string()));
            }
        }
    }
    open.map(|(_, _, line)| {
        if line.ends_with('\n') {
            line
        } else {
            format!("{line}\n")
        }
    })
}

/// Visible text of one top-level block, in the same order the reading
/// renderer emits inline text. Images, embeds, formulas, and rules are omitted
/// because they render as non-text elements; raw HTML blocks are shown as
/// literal text and included.
pub fn block_text(block: &Block) -> String {
    let mut text = String::new();
    append_block_text(block, &mut text);
    text
}

fn append_inline_spans(spans: &[Inline], out: &mut String) {
    for span in spans {
        if span.style.math.is_none()
            && span.style.image.is_none()
            && span.style.note_embed.is_none()
        {
            out.push_str(&span.text);
        }
    }
}

fn append_block_text(block: &Block, out: &mut String) {
    match block {
        Block::Paragraph(spans) => append_inline_spans(spans, out),
        Block::Heading { content, .. } => append_inline_spans(content, out),
        Block::Code { text, .. } => out.push_str(text),
        Block::Quote(blocks) => {
            for block in blocks {
                append_block_text(block, out);
                out.push('\n');
            }
        }
        Block::Callout { title, blocks, .. } => {
            append_inline_spans(title, out);
            out.push('\n');
            for block in blocks {
                append_block_text(block, out);
                out.push('\n');
            }
        }
        Block::List { items, .. } => {
            for item in items {
                for block in &item.blocks {
                    append_block_text(block, out);
                    out.push('\n');
                }
            }
        }
        Block::Table { head, rows, .. } => {
            for cell in head {
                append_inline_spans(cell, out);
                out.push('\n');
            }
            for row in rows {
                for cell in row {
                    append_inline_spans(cell, out);
                    out.push('\n');
                }
            }
        }
        Block::Html(text) => out.push_str(text),
        Block::Math(_) | Block::Rule => {}
    }
}

/// Find case-insensitive, non-overlapping literal matches in loaded blocks.
pub fn find_matches(document: &ReadingDocument, query: &str) -> Vec<ReadingMatch> {
    if query.is_empty() {
        return Vec::new();
    }
    let mut matches = Vec::new();
    for (block_index, block) in document.blocks.iter().enumerate() {
        let text = block_text(block);
        for range in crate::search::find::find_all(&text, query) {
            matches.push(ReadingMatch {
                block: block_index,
                range,
            });
        }
    }
    matches
}

pub(super) fn without_frontmatter(source: &str) -> &str {
    let mut lines = source.split_inclusive('\n');
    if lines.next().map(str::trim_end) != Some("---") {
        return source;
    }
    let mut offset = source.find('\n').map_or(source.len(), |byte| byte + 1);
    for line in lines {
        offset += line.len();
        if matches!(line.trim_end(), "---" | "...") {
            return &source[offset..];
        }
    }
    source
}

enum Node<'a> {
    Container(Tag<'a>, Vec<Node<'a>>),
    Leaf(Event<'a>),
    Embed {
        embed: WikiEmbed,
    },
    Task(TaskMarker),
    Callout {
        kind: String,
        title: Vec<Inline>,
        collapsed: Option<bool>,
        children: Vec<Node<'a>>,
    },
}

// Lists require item nodes and tables require row and cell nodes. If a
// required child would be flattened, preserve the entire structure literally.
fn exceeds_depth(tag: &Tag<'_>, depth: usize) -> bool {
    const MAX_DEPTH: usize = 32;
    let required_children = match tag {
        Tag::List(_) => 1,
        Tag::Table(_) => 2,
        _ => 0,
    };
    depth + required_children >= MAX_DEPTH
}

fn collect_nodes<'a>(
    events: &mut impl Iterator<Item = (Event<'a>, std::ops::Range<usize>)>,
    source: &'a str,
    source_offset: isize,
    depth: usize,
) -> Vec<Node<'a>> {
    let mut nodes = Vec::new();
    while let Some((event, range)) = events.next() {
        match event {
            // The line limit does not bound nesting within one line. Keep
            // deeply nested markup literal, including during rendering/drop.
            Event::Start(tag) if exceeds_depth(&tag, depth) => {
                let mut open = 1usize;
                for (inner, _) in events.by_ref() {
                    match inner {
                        Event::Start(_) => open += 1,
                        Event::End(_) => open -= 1,
                        _ => {}
                    }
                    if open == 0 {
                        break;
                    }
                }
                nodes.push(Node::Leaf(Event::Text(source[range].into())));
            }
            Event::Start(tag) => {
                let mut children = collect_nodes(events, source, source_offset, depth + 1);
                if matches!(tag, Tag::BlockQuote(_)) {
                    if let Some((kind, collapsed, title)) =
                        callout_header(&source[range.clone()], depth + 1)
                    {
                        remove_callout_header(&mut children);
                        nodes.push(Node::Callout {
                            kind,
                            title,
                            collapsed,
                            children,
                        });
                        continue;
                    }
                }
                // Escaping the bang makes an Obsidian embed wholly literal;
                // CommonMark otherwise parses its remaining brackets as a link.
                if matches!(
                    &tag,
                    Tag::Link {
                        link_type: LinkType::WikiLink { .. },
                        ..
                    }
                ) && source[..range.start]
                    .strip_suffix('!')
                    .is_some_and(|prefix| {
                        prefix.chars().rev().take_while(|ch| *ch == '\\').count() % 2 == 1
                    })
                {
                    nodes.push(Node::Leaf(Event::Text(source[range].into())));
                    continue;
                }
                if tag == Tag::Paragraph {
                    if let Some(embed) = obsidian_embed(&source[range.clone()]) {
                        nodes.push(Node::Embed { embed });
                        continue;
                    }
                }
                // pulldown-cmark emits `![[...]]` as a WikiLink image; route
                // it through the embed parser wherever it appears inline.
                if matches!(
                    &tag,
                    Tag::Image {
                        link_type: LinkType::WikiLink { .. },
                        ..
                    }
                ) {
                    if let Some(embed) = obsidian_embed(&source[range.clone()]) {
                        nodes.push(Node::Embed { embed });
                        continue;
                    }
                }
                nodes.push(Node::Container(tag, children));
            }
            Event::End(_) => break,
            Event::TaskListMarker(checked) => {
                let marker = &source[range.clone()];
                let leading = marker.len() - marker.trim_start_matches([' ', '\t']).len();
                let start =
                    (range.start as isize + leading as isize + source_offset).max(0) as usize;
                nodes.push(Node::Task(TaskMarker {
                    range: start..start + 3,
                    checked,
                }));
            }
            event => nodes.push(Node::Leaf(event)),
        }
    }
    nodes
}

/// Navigation resolves nested headings and explicit paragraph IDs in reading
/// order. The returned index identifies the containing virtualized top-level row.
#[derive(Clone, Copy)]
struct Destination<'a> {
    top: usize,
    siblings: &'a [Block],
    index: usize,
}

fn destinations<'a>(blocks: &'a [Block], top: Option<usize>, out: &mut Vec<Destination<'a>>) {
    for (index, block) in blocks.iter().enumerate() {
        let top = top.unwrap_or(index);
        if matches!(block, Block::Heading { .. } | Block::Paragraph(_)) {
            out.push(Destination {
                top,
                siblings: blocks,
                index,
            });
        }
        match block {
            Block::Quote(children)
            | Block::Callout {
                blocks: children, ..
            } => destinations(children, Some(top), out),
            Block::List { items, .. } => {
                for item in items {
                    destinations(&item.blocks, Some(top), out);
                }
            }
            _ => {}
        }
    }
}

fn destination<'a>(document: &'a ReadingDocument, fragment: &str) -> Option<Destination<'a>> {
    let fragment = decode_fragment(fragment)?;
    let mut entries = Vec::new();
    destinations(&document.blocks, None, &mut entries);
    if let Some(id) = fragment.strip_prefix('^') {
        if id.is_empty()
            || !id
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
        {
            return None;
        }
        return entries.into_iter().find(|entry| {
            let Block::Paragraph(spans) = &entry.siblings[entry.index] else {
                return false;
            };
            let Some(last) = spans.last().filter(|span| {
                !span.style.code && span.style.link.is_none() && span.style.wiki_link.is_none()
            }) else {
                return false;
            };
            let marker = format!("^{id}");
            let text = last.text.trim_end();
            text.strip_suffix(&marker).is_some_and(|prefix| {
                prefix.is_empty() || prefix.chars().last().is_some_and(char::is_whitespace)
            })
        });
    }
    let normalized = |value: &str| {
        value
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase()
    };
    let heading = normalized(&fragment);
    if heading.is_empty() {
        return None;
    }
    let mut anchors = super::outline::AnchorNames::default();
    for entry in &entries {
        if let Block::Heading { content, .. } = &entry.siblings[entry.index] {
            let title = content
                .iter()
                .map(|span| span.text.as_str())
                .collect::<String>();
            if anchors.next(&title) == heading {
                return Some(*entry);
            }
        }
    }
    entries.into_iter().find(|entry| {
        let Block::Heading { content, .. } = &entry.siblings[entry.index] else {
            return false;
        };
        let title = normalized(
            &content
                .iter()
                .map(|span| span.text.as_str())
                .collect::<String>(),
        );
        title == heading || title.replace(' ', "-") == heading
    })
}

/// Find a heading or explicit block reference, including nested containers.
pub fn heading_index(document: &ReadingDocument, heading: &str) -> Option<usize> {
    destination(document, heading).map(|entry| entry.top)
}

/// Return a heading's sibling section, or the paragraph identified by a block ID.
pub fn heading_section(document: &ReadingDocument, heading: &str) -> Option<ReadingDocument> {
    let entry = destination(document, heading)?;
    let start = entry.index;
    let end = if let Block::Heading { level, .. } = &entry.siblings[start] {
        entry.siblings[start + 1..]
            .iter()
            .position(|block| matches!(block, Block::Heading { level: next, .. } if next <= level))
            .map_or(entry.siblings.len(), |offset| start + 1 + offset)
    } else {
        start + 1
    };
    Some(ReadingDocument {
        blocks: entry.siblings[start..end].to_vec(),
        source_offsets: vec![document.source_offsets[entry.top]; end - start],
        truncated: document.truncated,
        next_line: document.next_line,
    })
}

fn decode_fragment(target: &str) -> Option<String> {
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

/// A note embed resolved to its readable document section.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedNoteEmbed {
    pub note: NoteId,
    pub heading: Option<String>,
    pub document: ReadingDocument,
}

/// Why a note embed could not be shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NoteEmbedError {
    Missing {
        target: String,
    },
    Ambiguous {
        target: String,
        candidates: Vec<NoteId>,
    },
    Cycle {
        note: NoteId,
        chain: Vec<NoteId>,
    },
    DepthExceeded {
        note: NoteId,
        limit: usize,
    },
    SourceUnavailable {
        note: NoteId,
    },
    HeadingMissing {
        note: NoteId,
        heading: String,
    },
}

impl NoteEmbedError {
    /// Human-readable fallback text for the embedded note placeholder.
    pub fn message(&self) -> String {
        match self {
            Self::Missing { target } => format!("Note not found: {target}"),
            Self::Ambiguous { target, candidates } => format!(
                "Embed target is ambiguous: {target} matches {}. Use a workspace-relative path or unique title.",
                candidates
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Self::Cycle { note, chain } => format!(
                "Embed cycle stopped at {note}: {}",
                chain
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(" -> ")
            ),
            Self::DepthExceeded { note, limit } => format!(
                "Embed depth limit reached ({limit}) before {note}. Open the note to read the rest."
            ),
            Self::SourceUnavailable { note } => format!("Embedded note is unavailable: {note}"),
            Self::HeadingMissing { note, heading } => {
                format!("Heading not found in {note}: {heading}")
            }
        }
    }
}

/// Resolve one note embed against a workspace link index and note source.
///
/// `stack` is the host note followed by its ancestor embeds. Cycles, depth,
/// missing targets, duplicate titles, and missing headings return readable
/// fallback errors instead of recursing.
pub fn resolve_note_embed(
    embed: &WikiEmbed,
    stack: &[NoteId],
    resolve: impl FnOnce(&str) -> LinkResolution,
    source: impl FnOnce(&NoteId) -> Option<String>,
) -> Result<ResolvedNoteEmbed, NoteEmbedError> {
    let note = match resolve(&embed.target) {
        LinkResolution::Note(note) => note,
        LinkResolution::Ambiguous(candidates) => {
            return Err(NoteEmbedError::Ambiguous {
                target: embed.target.clone(),
                candidates,
            });
        }
        LinkResolution::Missing => {
            return Err(NoteEmbedError::Missing {
                target: embed.target.clone(),
            });
        }
    };
    if let Some(position) = stack.iter().position(|current| current == &note) {
        let mut chain = stack[position..].to_vec();
        chain.push(note.clone());
        return Err(NoteEmbedError::Cycle { note, chain });
    }
    if stack.len() > MAX_EMBED_DEPTH {
        return Err(NoteEmbedError::DepthExceeded {
            note,
            limit: MAX_EMBED_DEPTH,
        });
    }
    let Some(source) = source(&note) else {
        return Err(NoteEmbedError::SourceUnavailable { note });
    };
    let mut document = parse(&source);
    let document = if let Some(heading) = embed.heading.as_deref() {
        document.load_through_heading(&source, heading);
        heading_section(&document, heading).ok_or_else(|| NoteEmbedError::HeadingMissing {
            note: note.clone(),
            heading: heading.to_string(),
        })?
    } else {
        document
    };
    Ok(ResolvedNoteEmbed {
        note,
        heading: embed.heading.clone(),
        document,
    })
}

fn blocks(nodes: &[Node<'_>]) -> Vec<Block> {
    let mut out = Vec::new();
    let mut pending = Vec::new();
    for node in nodes {
        if let Node::Container(Tag::Paragraph, children) = node {
            if !pending.is_empty() {
                out.push(Block::Paragraph(std::mem::take(&mut pending)));
            }
            append_paragraph_blocks(children, &mut out);
            continue;
        }
        if matches!(node, Node::Embed { .. }) {
            if !pending.is_empty() {
                out.push(Block::Paragraph(std::mem::take(&mut pending)));
            }
            let mut spans = Vec::new();
            append_inline(node, &InlineStyle::default(), &mut spans);
            out.push(Block::Paragraph(spans));
            continue;
        }
        let block = match node {
            Node::Callout {
                kind,
                title,
                collapsed,
                children,
            } => Some(Block::Callout {
                kind: kind.clone(),
                title: title.clone(),
                collapsed: *collapsed,
                blocks: blocks(children),
            }),
            Node::Container(Tag::Heading { level, .. }, children) => Some(Block::Heading {
                level: *level as u8,
                content: inlines(children),
            }),
            Node::Container(Tag::CodeBlock(kind), children) => Some(Block::Code {
                language: match kind {
                    CodeBlockKind::Fenced(info) => info
                        .split_whitespace()
                        .next()
                        .unwrap_or_default()
                        .to_string(),
                    CodeBlockKind::Indented => String::new(),
                },
                text: plain_text(children),
            }),
            Node::Container(Tag::BlockQuote(_), children) => Some(Block::Quote(blocks(children))),
            Node::Container(Tag::List(start), children) => Some(Block::List {
                start: *start,
                items: children
                    .iter()
                    .filter_map(|node| match node {
                        Node::Container(Tag::Item, children) => Some(ListItem {
                            task: task_marker(children),
                            blocks: blocks(children),
                        }),
                        _ => None,
                    })
                    .collect(),
            }),
            Node::Container(Tag::Table(alignments), children) => {
                let alignments = alignments
                    .iter()
                    .map(|alignment| match alignment {
                        pulldown_cmark::Alignment::Left => TableAlignment::Left,
                        pulldown_cmark::Alignment::Center => TableAlignment::Center,
                        pulldown_cmark::Alignment::Right => TableAlignment::Right,
                        pulldown_cmark::Alignment::None => TableAlignment::None,
                    })
                    .collect();
                let mut head = Vec::new();
                let mut rows = Vec::new();
                for child in children {
                    match child {
                        Node::Container(Tag::TableHead, cells) => head = table_cells(cells),
                        Node::Container(Tag::TableRow, cells) => rows.push(table_cells(cells)),
                        _ => {}
                    }
                }
                Some(Block::Table {
                    alignments,
                    head,
                    rows,
                })
            }
            Node::Container(Tag::HtmlBlock, children) => Some(Block::Html(plain_text(children))),
            Node::Leaf(Event::Rule) => Some(Block::Rule),
            Node::Leaf(Event::DisplayMath(text)) => Some(Block::Math(text.to_string())),
            _ => None,
        };
        if let Some(block) = block {
            if !pending.is_empty() {
                out.push(Block::Paragraph(std::mem::take(&mut pending)));
            }
            out.push(block);
        } else {
            append_inline(node, &InlineStyle::default(), &mut pending);
        }
    }
    if !pending.is_empty() {
        out.push(Block::Paragraph(pending));
    }
    out
}

fn append_paragraph_blocks(nodes: &[Node<'_>], out: &mut Vec<Block>) {
    let mut spans = Vec::new();
    for node in nodes {
        if let Node::Leaf(Event::DisplayMath(text)) = node {
            if !spans.is_empty() {
                out.push(Block::Paragraph(std::mem::take(&mut spans)));
            }
            out.push(Block::Math(text.to_string()));
        } else {
            append_inline(node, &InlineStyle::default(), &mut spans);
        }
    }
    if !spans.is_empty() {
        out.push(Block::Paragraph(spans));
    }
}

fn callout_header(source: &str, depth: usize) -> Option<(String, Option<bool>, Vec<Inline>)> {
    let line = source
        .lines()
        .next()?
        .trim_start()
        .strip_prefix('>')?
        .trim_start();
    let rest = line.strip_prefix("[!")?;
    let (kind, rest) = rest.split_once(']')?;
    if kind.is_empty()
        || !kind
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_'))
    {
        return None;
    }
    let (collapsed, title) = if let Some(title) = rest.strip_prefix('-') {
        (Some(true), title)
    } else if let Some(title) = rest.strip_prefix('+') {
        (Some(false), title)
    } else {
        (None, rest)
    };
    let kind = kind.to_ascii_lowercase();
    let title = title.trim();
    let title = if title.is_empty() {
        let mut title = kind.replace(['-', '_'], " ");
        if let Some(first) = title.get_mut(..1) {
            first.make_ascii_uppercase();
        }
        vec![Inline {
            text: title,
            style: InlineStyle::default(),
        }]
    } else {
        inlines(&collect_nodes(
            &mut Parser::new_ext(
                title,
                Options::ENABLE_STRIKETHROUGH | Options::ENABLE_WIKILINKS | Options::ENABLE_MATH,
            )
            .into_offset_iter(),
            title,
            0,
            depth,
        ))
    };
    Some((kind, collapsed, title))
}

fn remove_callout_header(children: &mut Vec<Node<'_>>) {
    if let Some(Node::Container(Tag::Paragraph, content)) = children.first_mut() {
        if let Some(end) = content
            .iter()
            .position(|node| matches!(node, Node::Leaf(Event::SoftBreak | Event::HardBreak)))
        {
            content.drain(..=end);
        } else {
            content.clear();
        }
        if content.is_empty() {
            children.remove(0);
        }
    }
}

fn task_marker(nodes: &[Node<'_>]) -> Option<TaskMarker> {
    nodes.iter().find_map(|node| match node {
        Node::Task(marker) => Some(marker.clone()),
        Node::Container(Tag::Paragraph, children) => task_marker(children),
        _ => None,
    })
}

fn table_cells(nodes: &[Node<'_>]) -> Vec<Vec<Inline>> {
    nodes
        .iter()
        .filter_map(|node| match node {
            Node::Container(Tag::TableCell, children) => Some(inlines(children)),
            _ => None,
        })
        .collect()
}

fn obsidian_embed(source: &str) -> Option<WikiEmbed> {
    let inner = source.trim().strip_prefix("![[")?.strip_suffix("]]")?;
    if inner.contains("]]") || inner.contains('\n') {
        return None;
    }
    let (target, heading, label) = crate::markdown::wikilink::parse_wikilink_inner(inner)?;
    Some(WikiEmbed {
        target,
        heading,
        label,
    })
}

fn is_image_embed_target(target: &str) -> bool {
    let path = target.split('#').next().unwrap_or(target);
    crate::workspace::is_image_path(std::path::Path::new(path))
}

fn inlines(nodes: &[Node<'_>]) -> Vec<Inline> {
    let mut out = Vec::new();
    for node in nodes {
        append_inline(node, &InlineStyle::default(), &mut out);
    }
    out
}

fn plain_text(nodes: &[Node<'_>]) -> String {
    inlines(nodes).into_iter().map(|span| span.text).collect()
}

fn append_inline(node: &Node<'_>, style: &InlineStyle, out: &mut Vec<Inline>) {
    let mut style = style.clone();
    let text = match node {
        Node::Embed { embed } => {
            if is_image_embed_target(&embed.target) {
                style.image = Some(embed.target.clone());
                out.push(Inline {
                    text: embed.label.clone().unwrap_or_else(|| embed.target.clone()),
                    style,
                });
            } else {
                style.note_embed = Some(embed.clone());
                out.push(Inline {
                    text: String::new(),
                    style,
                });
            }
            return;
        }
        Node::Container(tag, children) => {
            match tag {
                Tag::Strong => style.bold = true,
                Tag::Emphasis => style.italic = true,
                Tag::Strikethrough => style.strike = true,
                Tag::Link {
                    dest_url,
                    link_type: LinkType::WikiLink { .. },
                    ..
                } => {
                    style.wiki_link = Some(dest_url.to_string());
                }
                Tag::Link { dest_url, .. } => style.link = Some(dest_url.to_string()),
                Tag::Image { dest_url, .. } => {
                    style.image = Some(dest_url.to_string());
                    out.push(Inline {
                        text: plain_text(children),
                        style,
                    });
                    return;
                }
                _ => {}
            }
            for child in children {
                append_inline(child, &style, out);
            }
            return;
        }
        Node::Leaf(Event::Text(text) | Event::Html(text) | Event::InlineHtml(text)) => {
            text.to_string()
        }
        Node::Leaf(Event::Code(text)) => {
            style.code = true;
            text.to_string()
        }
        Node::Leaf(Event::InlineMath(text)) => {
            style.math = Some(text.to_string());
            out.push(Inline {
                text: text.to_string(),
                style,
            });
            return;
        }
        Node::Leaf(Event::SoftBreak) => " ".to_string(),
        Node::Leaf(Event::HardBreak) => "\n".to_string(),
        _ => return,
    };
    if let Some(last) = out.last_mut().filter(|last| last.style == style) {
        last.text.push_str(&text);
    } else {
        out.push(Inline { text, style });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_single_column_rows_continue_without_absorbing_following_blocks() {
        let source =
            "| Header |\n| --- |\n".to_owned() + &"row\n".repeat(1100) + "# End\nparagraph\n";
        let mut document = parse(&source);
        while document.append_from(&source) {}
        let rows: usize = document
            .blocks
            .iter()
            .map(|block| match block {
                Block::Table { rows, .. } => rows.len(),
                _ => 0,
            })
            .sum();
        assert_eq!(rows, 1100);
        assert!(
            document
                .blocks
                .iter()
                .any(|block| matches!(block, Block::Heading { .. }))
        );
        let interrupted = "| Header |\n| --- |\nrow\n# End\nparagraph\n";
        assert!(open_table_before(interrupted, interrupted.len()).is_none());
    }

    #[test]
    fn long_frontmatter_is_skipped_with_absolute_offsets_and_task_positions() {
        for newline in ["\n", "\r\n"] {
            let source = format!(
                "\u{feff}---{newline}{}{newline}---{newline}# Body{newline}{newline}- [ ] task{newline}",
                format!("private: metadata{newline}").repeat(550)
            );
            let mut document = parse(&source);
            while document.append_from(&source) {}
            assert!(
                !document
                    .blocks
                    .iter()
                    .any(|block| block_text(block).contains("private: metadata"))
            );
            assert_eq!(document.source_offsets[0], source.find("# Body").unwrap());
            let Block::List { items, .. } = document.blocks.last().unwrap() else {
                panic!("task list");
            };
            assert_eq!(
                &source[items[0].task.as_ref().unwrap().range.clone()],
                "[ ]"
            );
            let later = parse_from(&source, 500);
            assert_eq!(later.blocks, document.blocks);
        }
    }

    #[test]
    fn reference_links_resolve_across_chunks_without_inventing_definitions() {
        let source = "---\nmetadata: '[hidden]: https://hidden.test'\n---\n[before]: https://before.test \"Title\"\n\n[First][after]\n\n".to_owned()
            + &"\n".repeat(600)
            + "[Second][before]\n\n[after]: https://after.test\n\n```\n[code]: https://code.test\n```\n\n[No][code] [No][hidden]\n";
        let cache = ReadingCache::default();
        let initial = cache.document(&source, 1);
        assert!(initial.blocks.iter().any(|block| matches!(block, Block::Paragraph(spans) if spans.iter().any(|span| span.style.link.as_deref() == Some("https://after.test")))));
        let context = cache.context.borrow().as_ref().unwrap().1.clone();
        while cache.load_more(&source, 1) {}
        assert!(Rc::ptr_eq(
            &context,
            &cache.context.borrow().as_ref().unwrap().1
        ));
        let document = cache.document(&source, 1);
        let links: Vec<_> = document
            .blocks
            .iter()
            .filter_map(|block| match block {
                Block::Paragraph(spans) => Some(
                    spans
                        .iter()
                        .filter_map(|span| span.style.link.as_deref())
                        .collect::<Vec<_>>(),
                ),
                _ => None,
            })
            .flatten()
            .collect();
        assert_eq!(links, vec!["https://after.test", "https://before.test"]);
        assert_eq!(document.source_offsets[0], source.find("[First]").unwrap());
    }

    #[test]
    fn reference_free_context_does_not_keep_document_blocks() {
        let source = "paragraph\n\n".repeat(20_000);
        assert!(ReferenceContext::new(&source).definitions.is_empty());
        assert!(parse(&source).truncated);
    }

    #[test]
    fn destinations_walk_nested_headings_and_explicit_ids_in_reading_order() {
        let source = "# Same\n\n> [!NOTE]- Folded\n> ## Same\n>\n> Text ^decision\n\n- ### List heading\n\n```md\n# Fake\ntext ^fake\n```\n\n`^inline`\n\nOther ^decision\n";
        let document = parse(source);
        assert_eq!(heading_index(&document, "same-1"), Some(1));
        assert_eq!(heading_index(&document, "List%20heading"), Some(2));
        assert_eq!(heading_index(&document, "^decision"), Some(1));
        assert_eq!(heading_index(&document, "^fake"), None);
        assert_eq!(heading_index(&document, "^inline"), None);
        assert_eq!(heading_index(&document, "missing"), None);
        let section = heading_section(&document, "same-1").unwrap();
        assert!(matches!(section.blocks[0], Block::Heading { level: 2, .. }));
        let section = heading_section(&document, "^decision").unwrap();
        assert_eq!(section.blocks.len(), 1);
        let later = format!("{}Paragraph ^later\n", "\n".repeat(501));
        let cache = ReadingCache::default();
        assert_eq!(cache.heading(&later, 1, "^later"), Some(0));
    }

    fn text(spans: &[Inline]) -> String {
        spans.iter().map(|span| span.text.as_str()).collect()
    }

    #[test]
    fn review_preserves_nested_list_and_table_contents_at_the_depth_limit() {
        for (depth, source, expected) in [
            (31, "- HELLO", "- HELLO"),
            (30, "| Head |\n| --- |\n| Value |", "Value"),
            (31, "| Head |\n| --- |\n| Value |", "Value"),
        ] {
            let prefix = "> ".repeat(depth);
            let quoted = source
                .lines()
                .map(|line| format!("{prefix}{line}"))
                .collect::<Vec<_>>()
                .join("\n");
            let document = parse(&format!("{quoted}\n\nnext"));
            let mut block = &document.blocks[0];
            for _ in 0..depth {
                let Block::Quote(children) = block else {
                    panic!("expected quote")
                };
                block = &children[0];
            }
            let Block::Paragraph(spans) = block else {
                panic!("lost structure at depth {depth}: {block:?}")
            };
            let literal = text(spans);
            assert!(literal.contains(expected), "{literal}");
            if source.contains("Head") {
                assert!(literal.contains("Head"));
            }
            assert!(
                matches!(&document.blocks[1], Block::Paragraph(spans) if text(spans) == "next")
            );
        }
    }

    #[test]
    fn deep_quotes_fall_back_to_literal_text_and_resume_at_the_next_block() {
        let markdown = format!("{}end\n\nnext", "> ".repeat(10_000));
        let document = parse(&markdown);
        let mut block = &document.blocks[0];
        for _ in 0..32 {
            let Block::Quote(children) = block else {
                panic!("expected quote")
            };
            block = &children[0];
        }
        let Block::Paragraph(spans) = block else {
            panic!("expected literal remainder")
        };
        assert!(text(spans).trim_end().ends_with("end"));
        let Block::Paragraph(next) = &document.blocks[1] else {
            panic!("expected next block")
        };
        assert_eq!(text(next), "next");
    }

    #[test]
    fn headings_nested_styles_links_and_literal_escaping() {
        let doc = parse(
            "## Hello **bold *and italic***\n\n[**Read**](https://example.test) ~~old~~ `a < b` \\*literal\\* &amp;",
        );
        let Block::Heading { level, content } = &doc.blocks[0] else {
            panic!("heading")
        };
        assert_eq!(*level, 2);
        assert_eq!(text(content), "Hello bold and italic");
        assert!(
            content
                .iter()
                .any(|span| span.text == "and italic" && span.style.bold && span.style.italic)
        );
        let Block::Paragraph(spans) = &doc.blocks[1] else {
            panic!("paragraph")
        };
        assert_eq!(text(spans), "Read old a < b *literal* &");
        assert_eq!(spans[0].style.link.as_deref(), Some("https://example.test"));
        assert!(spans[0].style.bold);
        assert!(
            spans
                .iter()
                .any(|span| span.text == "old" && span.style.strike)
        );
        assert!(
            spans
                .iter()
                .any(|span| span.text == "a < b" && span.style.code)
        );
    }

    #[test]
    fn ordered_and_task_lists_keep_nested_blocks_and_quotes() {
        let doc = parse(
            "3. First\n4. Second\n\n- [x] Done\n  - Child\n- [ ] Todo\n\n> Quoted\n>\n> Another\n\n---",
        );
        let Block::List { start, items } = &doc.blocks[0] else {
            panic!("ordered list")
        };
        assert_eq!(*start, Some(3));
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].task, None);
        assert_eq!(
            items[0].blocks,
            vec![Block::Paragraph(vec![Inline {
                text: "First".into(),
                style: InlineStyle::default()
            }])]
        );
        let Block::List { start, items } = &doc.blocks[1] else {
            panic!("task list")
        };
        assert_eq!(*start, None);
        assert_eq!(items[0].task.as_ref().map(|task| task.checked), Some(true));
        assert_eq!(items[1].task.as_ref().map(|task| task.checked), Some(false));
        assert!(matches!(&items[0].blocks[1], Block::List { items, .. } if items.len() == 1));
        assert!(matches!(&doc.blocks[2], Block::Quote(blocks) if blocks.len() == 2));
        assert_eq!(doc.blocks[3], Block::Rule);
    }

    #[test]
    fn code_fences_indented_code_and_line_breaks() {
        let doc =
            parse("~~~rust ignore\nlet x = \"<html>\";\n~~~\n\n    indented\n\nsoft\nline  \nhard");
        assert_eq!(
            doc.blocks[0],
            Block::Code {
                language: "rust".into(),
                text: "let x = \"<html>\";\n".into()
            }
        );
        assert_eq!(
            doc.blocks[1],
            Block::Code {
                language: String::new(),
                text: "indented\n".into()
            }
        );
        let Block::Paragraph(spans) = &doc.blocks[2] else {
            panic!("paragraph")
        };
        assert_eq!(text(spans), "soft line\nhard");
    }

    #[test]
    fn tables_preserve_cells_and_inline_styles() {
        let doc = parse("| Name | Value |\n| --- | --- |\n| **bold** | `code` |\n| plain | last |");
        let Block::Table { head, rows, .. } = &doc.blocks[0] else {
            panic!("table")
        };
        assert_eq!(
            head.iter().map(|cell| text(cell)).collect::<Vec<_>>(),
            vec!["Name", "Value"]
        );
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0][0][0].text, "bold");
        assert!(rows[0][0][0].style.bold);
        assert!(rows[0][1][0].style.code);
        assert_eq!(text(&rows[1][1]), "last");
    }

    #[test]
    fn images_keep_alt_text_and_destinations_separate_from_wikilinks() {
        let doc = parse(
            "![A **cat**](images/cat.png)\n\n![[images/dog.png|Good dog]]\n\n[[Ordinary Note]]",
        );
        let Block::Paragraph(spans) = &doc.blocks[0] else {
            panic!("image")
        };
        assert_eq!(spans[0].text, "A cat");
        assert_eq!(spans[0].style.image.as_deref(), Some("images/cat.png"));
        let Block::Paragraph(spans) = &doc.blocks[1] else {
            panic!("embed")
        };
        assert_eq!(spans[0].text, "Good dog");
        assert_eq!(spans[0].style.image.as_deref(), Some("images/dog.png"));
        let Block::Paragraph(spans) = &doc.blocks[2] else {
            panic!("wikilink")
        };
        assert_eq!(text(spans), "Ordinary Note");
        assert_eq!(spans[0].style.wiki_link.as_deref(), Some("Ordinary Note"));
        let escaped = parse("\\![[images/cat.png]]");
        let Block::Paragraph(spans) = &escaped.blocks[0] else {
            panic!("escaped embed")
        };
        assert_eq!(text(spans), "![[images/cat.png]]");
        assert_eq!(spans[0].style.image, None);
    }

    #[test]
    fn raw_html_is_literal_and_unicode_is_preserved() {
        let doc = parse("<script>alert('x')</script>\n\n日本語 🦀 <span>été</span>");
        assert_eq!(
            doc.blocks[0],
            Block::Html("<script>alert('x')</script>\n".into())
        );
        let Block::Paragraph(spans) = &doc.blocks[1] else {
            panic!("paragraph")
        };
        assert_eq!(text(spans), "日本語 🦀 <span>été</span>");
    }

    #[test]
    fn only_complete_initial_frontmatter_is_hidden() {
        let complete = parse("---\r\ntitle: Private\r\n---\r\n# Visible");
        assert!(
            matches!(&complete.blocks[..], [Block::Heading { content, .. }] if text(content) == "Visible")
        );
        let incomplete = parse("---\ntitle: Visible");
        assert_eq!(incomplete.blocks[0], Block::Rule);
        let Block::Paragraph(spans) = &incomplete.blocks[1] else {
            panic!("incomplete metadata remains")
        };
        assert_eq!(text(spans), "title: Visible");
        assert_eq!(parse("---\nx: y\n...\nText").blocks.len(), 1);
    }

    #[test]
    fn source_limit_keeps_unfinished_fence_text_on_unicode_boundaries() {
        let source = format!("```rust\n{}outside", "🦀\n".repeat(500));
        let doc = parse(&source);
        assert!(doc.truncated);
        assert_eq!(
            doc.blocks,
            vec![Block::Code {
                language: "rust".into(),
                text: "🦀\n".repeat(499)
            }]
        );
        assert!(!parse(&"line\n".repeat(500)).truncated);
        assert!(!parse("").truncated);
    }

    #[test]
    fn parsed_chunks_continue_past_the_limit_and_keep_absolute_task_offsets() {
        let mut source = String::new();
        for index in 0..510 {
            source.push_str(&format!("line {index}\n"));
        }
        source.push_str("\n# After\n\n- [ ] later task\n");
        let first = parse(&source);
        assert!(first.truncated);
        assert_eq!(first.next_line, PREVIEW_LINE_LIMIT);
        assert!(matches!(&first.blocks[0], Block::Paragraph(_)));

        let second = parse_from(&source, first.next_line);
        assert!(!second.truncated);
        assert!(matches!(
            second.blocks.iter().find(|block| matches!(block, Block::Heading { .. })),
            Some(Block::Heading { level: 1, content }) if text(content) == "After"
        ));
        let marker = tasks(&second.blocks)
            .into_iter()
            .next()
            .expect("task after the cutoff");
        assert_eq!(&source[marker.range.clone()], "[ ]");
    }

    #[test]
    fn chunk_boundaries_keep_a_fence_spanning_the_cutoff_as_code() {
        let mut body = String::new();
        for index in 0..600 {
            body.push_str(&format!("value {index}\n"));
        }
        let source = format!("Before\n\n```rust\n{body}```\n\nAfter chunk\n");
        let first = parse(&source);
        assert!(first.truncated);
        let mut code = String::new();
        for block in &first.blocks {
            if let Block::Code { text, .. } = block {
                code.push_str(text);
            }
        }
        let mut line = first.next_line;
        let tail_blocks;
        loop {
            let chunk = parse_from(&source, line);
            assert!(
                !chunk
                    .blocks
                    .iter()
                    .any(|block| matches!(block, Block::Paragraph(spans) if text(spans).starts_with("value"))),
                "code continuation was parsed as prose"
            );
            for block in &chunk.blocks {
                if let Block::Code { text, .. } = block {
                    code.push_str(text);
                }
            }
            if !chunk.truncated {
                tail_blocks = chunk.blocks;
                break;
            }
            line = chunk.next_line;
        }
        assert!(code.starts_with("value 0\n"));
        assert!(code.contains("value 599\n"));
        assert!(!code.contains("After chunk"));
        assert!(matches!(
            tail_blocks.last(),
            Some(Block::Paragraph(spans)) if text(spans) == "After chunk"
        ));
    }

    #[test]
    fn unicode_lines_end_exactly_at_the_limit_without_truncation() {
        let lines = format!("{}\n", "日本語 🦀".repeat(50));
        let source = lines.repeat(500);
        let document = parse(&source);
        assert!(!document.truncated);
        assert!(!parse_from(&source, document.next_line).truncated);
        assert_eq!(parse_from(&source, document.next_line).blocks, Vec::new());
    }

    #[test]
    fn table_alignment_survives_the_document_model() {
        let document = parse(
            "| Plain | Left | Center | Right |\n| --- | :--- | :---: | ---: |\n| a | b | c | d |",
        );
        let Block::Table {
            alignments,
            head,
            rows,
        } = &document.blocks[0]
        else {
            panic!("table")
        };
        assert_eq!(
            alignments,
            &vec![
                TableAlignment::None,
                TableAlignment::Left,
                TableAlignment::Center,
                TableAlignment::Right,
            ]
        );
        assert_eq!(head.len(), 4);
        assert_eq!(rows.len(), 1);
    }

    #[test]
    fn reading_find_includes_literal_html_blocks() {
        let document = parse("<div>café</div>\n\nPlain\n");
        let matches = find_matches(&document, "CAFÉ");
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].block, 0);
        let text = block_text(&document.blocks[0]);
        assert_eq!(text[matches[0].range.clone()].to_lowercase(), "café");
    }

    #[test]
    fn reading_find_covers_headings_styled_text_code_and_unicode() {
        let document = parse(
            "# Café **notes**\n\nPlain `café` text and [café](https://example.test).\n\n```text\ncafé in code\n```\n",
        );
        let matches = find_matches(&document, "CAFÉ");
        assert_eq!(
            matches.iter().map(|hit| hit.block).collect::<Vec<_>>(),
            vec![0, 1, 1, 2]
        );
        for hit in &matches {
            let text = block_text(&document.blocks[hit.block]);
            assert!(text.get(hit.range.clone()).is_some());
            assert_eq!(text[hit.range.clone()].to_lowercase(), "café");
        }
        assert!(find_matches(&document, "").is_empty());
    }

    fn tasks(blocks: &[Block]) -> Vec<TaskMarker> {
        let mut found = Vec::new();
        for block in blocks {
            match block {
                Block::List { items, .. } => {
                    for item in items {
                        found.extend(item.task.clone());
                        found.extend(tasks(&item.blocks));
                    }
                }
                Block::Quote(children) => found.extend(tasks(children)),
                _ => {}
            }
        }
        found
    }

    #[test]
    fn wikilinks_keep_alias_heading_and_surrounding_styles() {
        let doc =
            parse("**[[Target#Heading|Alias]]** and *[[Second]]* [Web](https://example.test)");
        let Block::Paragraph(spans) = &doc.blocks[0] else {
            panic!("paragraph")
        };
        assert_eq!(text(spans), "Alias and Second Web");
        assert_eq!(spans[0].style.wiki_link.as_deref(), Some("Target#Heading"));
        assert!(spans[0].style.bold);
        assert_eq!(spans[0].style.link, None);
        let second = spans.iter().find(|span| span.text == "Second").unwrap();
        assert!(second.style.italic);
        assert_eq!(second.style.wiki_link.as_deref(), Some("Second"));
        let web = spans.iter().find(|span| span.text == "Web").unwrap();
        assert_eq!(web.style.wiki_link, None);
        assert_eq!(web.style.link.as_deref(), Some("https://example.test"));
        let heading = parse("[[#Heading]] [[Note#Heading|Label]]");
        let Block::Paragraph(spans) = &heading.blocks[0] else {
            panic!("heading links")
        };
        assert_eq!(spans[0].style.wiki_link.as_deref(), Some("#Heading"));
        assert_eq!(
            spans.last().unwrap().style.wiki_link.as_deref(),
            Some("Note#Heading")
        );
        assert_eq!(spans.last().unwrap().text, "Label");
    }

    #[test]
    fn code_escaped_wikilinks_and_html_are_not_actionable() {
        let doc = parse(
            "`[[Code]]` \\[[Escaped]]\n\n```\n[[Fence]]\n```\n\n<div>\n[[Html]]\n</div>\n\n![[image.png]]",
        );
        let Block::Paragraph(spans) = &doc.blocks[0] else {
            panic!("paragraph")
        };
        assert_eq!(text(spans), "[[Code]] [[Escaped]]");
        assert!(spans.iter().all(|span| span.style.wiki_link.is_none()));
        assert!(matches!(&doc.blocks[1], Block::Code { text, .. } if text == "[[Fence]]\n"));
        assert!(matches!(&doc.blocks[2], Block::Html(text) if text.contains("[[Html]]")));
        let Block::Paragraph(spans) = &doc.blocks[3] else {
            panic!("image")
        };
        assert_eq!(spans[0].style.image.as_deref(), Some("image.png"));
        assert_eq!(spans[0].style.wiki_link, None);
    }

    #[test]
    fn task_ranges_preserve_bom_frontmatter_unicode_crlf_and_identical_nested_tasks() {
        let source =
            "\u{feff}---\r\ntitle: 🦀\r\n---\r\n- [ ] 同じ\r\n  - [X] 同じ\r\n- [x] 同じ\r\n";
        let markers = tasks(&parse(source).blocks);
        assert_eq!(markers.len(), 3);
        assert_eq!(
            markers
                .iter()
                .map(|marker| &source[marker.range.clone()])
                .collect::<Vec<_>>(),
            vec!["[ ]", "[X]", "[x]"]
        );
        let expected: Vec<_> = source
            .match_indices('[')
            .map(|(byte, _)| byte..byte + 3)
            .collect();
        assert_eq!(
            markers
                .iter()
                .map(|marker| marker.range.clone())
                .collect::<Vec<_>>(),
            expected
        );
        for marker in markers {
            let (range, replacement) = task_toggle_edit(source, &marker).unwrap();
            assert_eq!(range, marker.range.start + 1..marker.range.start + 2);
            assert_eq!(replacement, if marker.checked { " " } else { "x" });
        }
    }

    #[test]
    fn tasks_ignore_false_positives_and_reject_stale_or_invalid_markers() {
        let source =
            "[ ] plain\n\n- \\[ ] escaped\n- `[ ]` code\n- [ ] real\n\n```\n- [ ] fenced\n```";
        let markers = tasks(&parse(source).blocks);
        assert_eq!(markers.len(), 1);
        assert_eq!(&source[markers[0].range.clone()], "[ ]");
        let mut changed = source.to_string();
        changed.replace_range(markers[0].range.clone(), "[x]");
        assert_eq!(task_toggle_edit(&changed, &markers[0]), None);
        assert_eq!(
            task_toggle_edit(
                source,
                &TaskMarker {
                    range: usize::MAX..usize::MAX,
                    checked: false
                }
            ),
            None
        );
        assert_eq!(
            task_toggle_edit(
                "🦀",
                &TaskMarker {
                    range: 1..3,
                    checked: false
                }
            ),
            None
        );
        assert_eq!(
            task_toggle_edit(
                "[a]",
                &TaskMarker {
                    range: 0..3,
                    checked: false
                }
            ),
            None
        );
        let spaced = "-   [ ] extra spaces\n";
        let marker = tasks(&parse(spaced).blocks).remove(0);
        assert_eq!(&spaced[marker.range.clone()], "[ ]");
        assert_eq!(task_toggle_edit(spaced, &marker), Some((5..6, "x")));
    }

    #[test]
    fn task_edit_uses_source_buffer_undo_and_redo_without_changing_other_content() {
        use crate::notes::{EditKind, NoteBuffer};
        let source = "---\r\ntitle: 🦀\r\n---\r\n- [ ] Same\r\n  - [ ] Same\r\n";
        let marker = tasks(&parse(source).blocks)[1].clone();
        let (range, replacement) = task_toggle_edit(source, &marker).unwrap();
        let mut buffer = NoteBuffer::new(source);
        buffer.replace_range(range, replacement, EditKind::Replace);
        let expected = "---\r\ntitle: 🦀\r\n---\r\n- [ ] Same\r\n  - [x] Same\r\n";
        assert_eq!(buffer.text(), expected);
        assert!(buffer.undo());
        assert_eq!(buffer.text(), source);
        assert!(buffer.redo());
        assert_eq!(buffer.text(), expected);
    }

    #[test]
    fn callouts_keep_custom_types_titles_folds_and_body() {
        let doc = parse(
            "> [!CUSTOM-TYPE]- **A title**\n> First line\n> Second line\n\n> [!tip]+\n> Expanded\n\n> [!note]\n> Plain",
        );
        let Block::Callout {
            kind,
            title,
            collapsed,
            blocks,
        } = &doc.blocks[0]
        else {
            panic!("callout")
        };
        assert_eq!(kind, "custom-type");
        assert_eq!(*collapsed, Some(true));
        assert_eq!(text(title), "A title");
        assert!(title[0].style.bold);
        let Block::Paragraph(spans) = &blocks[0] else {
            panic!("body")
        };
        assert_eq!(text(spans), "First line Second line");
        let Block::Callout {
            title, collapsed, ..
        } = &doc.blocks[1]
        else {
            panic!("tip")
        };
        assert_eq!(text(title), "Tip");
        assert_eq!(*collapsed, Some(false));
        let Block::Callout { collapsed, .. } = &doc.blocks[2] else {
            panic!("note")
        };
        assert_eq!(*collapsed, None);
    }

    #[test]
    fn nested_callouts_preserve_task_source_ranges() {
        let source = "\u{feff}---\r\ntitle: 🦀\r\n---\r\n> [!note] Parent\r\n>\r\n> > [!warning]- Child\r\n> >\r\n> > - [ ] Task\r\n";
        let doc = parse(source);
        let Block::Callout { blocks, .. } = &doc.blocks[0] else {
            panic!("parent")
        };
        let Block::Callout {
            kind,
            collapsed,
            blocks,
            ..
        } = &blocks[0]
        else {
            panic!("nested")
        };
        assert_eq!(kind, "warning");
        assert_eq!(*collapsed, Some(true));
        let marker = tasks(blocks).remove(0);
        assert_eq!(marker.range.start, source.find("[ ]").unwrap());
        assert_eq!(
            task_toggle_edit(source, &marker),
            Some((marker.range.start + 1..marker.range.start + 2, "x"))
        );
    }

    #[test]
    fn ordinary_quotes_escaped_markers_and_code_remain_literal() {
        let doc = parse(
            "> Ordinary quote\n\n> \\[!note] Escaped\n\n> `[!note]` Code\n\n```\n> [!warning] fence\n```\n\n> [!bad type] Invalid",
        );
        for index in [0, 1, 2, 4] {
            assert!(matches!(&doc.blocks[index], Block::Quote(_)));
        }
        assert!(matches!(&doc.blocks[3], Block::Code { text, .. } if text.contains("[!warning]")));
    }

    #[test]
    fn math_events_keep_tex_separate_from_escaped_dollars_and_code() {
        let doc = parse(
            "Inline $x^2 + \\alpha$ and \\$literal\\$ and `$code$`.\n\n$$\n\\frac{a}{b}\n$$\n\n```\n$code$\n```",
        );
        let Block::Paragraph(spans) = &doc.blocks[0] else {
            panic!("inline")
        };
        let math: Vec<_> = spans
            .iter()
            .filter_map(|span| span.style.math.as_deref())
            .collect();
        assert_eq!(math, vec!["x^2 + \\alpha"]);
        assert_eq!(
            text(spans),
            "Inline x^2 + \\alpha and $literal$ and $code$."
        );
        assert!(matches!(&doc.blocks[1], Block::Math(tex) if tex.trim() == "\\frac{a}{b}"));
        assert!(matches!(&doc.blocks[2], Block::Code { text, .. } if text == "$code$\n"));
    }

    fn note(path: &str) -> NoteId {
        NoteId::parse(path).unwrap()
    }

    fn embed_index(notes: &[(&str, &str)]) -> crate::backlinks::LinkIndex {
        crate::backlinks::LinkIndex::build(
            notes
                .iter()
                .map(|(path, text)| (note(path), (*text).to_owned())),
        )
    }

    fn first_note_embed(document: &ReadingDocument) -> WikiEmbed {
        document
            .blocks
            .iter()
            .find_map(|block| match block {
                Block::Paragraph(spans) => {
                    spans.iter().find_map(|span| span.style.note_embed.clone())
                }
                _ => None,
            })
            .expect("note embed")
    }

    fn note_embed(markdown: &str) -> WikiEmbed {
        first_note_embed(&parse(markdown))
    }

    fn resolve_embed(
        embed: &WikiEmbed,
        stack: &[NoteId],
        index: &crate::backlinks::LinkIndex,
    ) -> Result<ResolvedNoteEmbed, NoteEmbedError> {
        resolve_note_embed(
            embed,
            stack,
            |target| index.resolve(target),
            |note| index.source(note).map(str::to_owned),
        )
    }

    fn block_summary(document: &ReadingDocument) -> Vec<String> {
        document
            .blocks
            .iter()
            .filter_map(|block| match block {
                Block::Heading { content, .. } => Some(format!("h:{}", text(content))),
                Block::Paragraph(spans) => Some(format!("p:{}", text(spans))),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn parses_note_embeds_headings_labels_and_preserves_images_and_escapes() {
        let document = parse(
            "![[Guide]]\n\n![[Folder/Guide#Café Notes|Section]]\n\n![[images/dog.png|Good dog]]\n\n\\![[Guide]]\n\n[[Guide]]",
        );
        let Block::Paragraph(spans) = &document.blocks[0] else {
            panic!("embed")
        };
        assert_eq!(spans.len(), 1);
        assert_eq!(
            spans[0].style.note_embed,
            Some(WikiEmbed {
                target: "Guide".into(),
                heading: None,
                label: None,
            })
        );
        assert_eq!(spans[0].style.image, None);
        let Block::Paragraph(spans) = &document.blocks[1] else {
            panic!("heading embed")
        };
        assert_eq!(
            spans[0].style.note_embed,
            Some(WikiEmbed {
                target: "Folder/Guide".into(),
                heading: Some("Café Notes".into()),
                label: Some("Section".into()),
            })
        );
        let Block::Paragraph(spans) = &document.blocks[2] else {
            panic!("image embed")
        };
        assert_eq!(spans[0].text, "Good dog");
        assert_eq!(spans[0].style.image.as_deref(), Some("images/dog.png"));
        assert_eq!(spans[0].style.note_embed, None);
        let Block::Paragraph(spans) = &document.blocks[3] else {
            panic!("escaped embed")
        };
        assert_eq!(text(spans), "![[Guide]]");
        assert!(spans.iter().all(|span| span.style.note_embed.is_none()));
        let Block::Paragraph(spans) = &document.blocks[4] else {
            panic!("wikilink")
        };
        assert_eq!(spans[0].style.wiki_link.as_deref(), Some("Guide"));
        assert_eq!(spans[0].style.note_embed, None);
    }

    #[test]
    fn inline_note_embeds_are_not_treated_as_images() {
        let document = parse("Before ![[Guide#Part|Label]] after\n\n- Item ![[Other]]");
        let Block::Paragraph(spans) = &document.blocks[0] else {
            panic!("paragraph")
        };
        assert_eq!(spans[0].text, "Before ");
        assert_eq!(spans[1].style.image, None);
        assert_eq!(
            spans[1].style.note_embed,
            Some(WikiEmbed {
                target: "Guide".into(),
                heading: Some("Part".into()),
                label: Some("Label".into()),
            })
        );
        assert_eq!(spans[2].text, " after");
        let Block::List { items, .. } = &document.blocks[1] else {
            panic!("list")
        };
        let embeds: Vec<_> = items[0]
            .blocks
            .iter()
            .filter_map(|block| match block {
                Block::Paragraph(spans) => {
                    spans.iter().find_map(|span| span.style.note_embed.clone())
                }
                _ => None,
            })
            .collect();
        assert_eq!(
            embeds,
            vec![WikiEmbed {
                target: "Other".into(),
                heading: None,
                label: None,
            }]
        );
    }

    #[test]
    fn resolves_alias_and_heading_embeds_with_section_boundaries() {
        let index = embed_index(&[
            ("Host.md", "![[Handbook]]"),
            (
                "Notes/Guide.md",
                "---\naliases: [Handbook]\n---\n# Intro\nintro\n## Café Notes\nkeep\n### Deep\ndeeper\n# Next\nstop",
            ),
        ]);
        let embed = WikiEmbed {
            target: "handbook".into(),
            heading: Some("CAFÉ%20NOTES".into()),
            label: Some("ignored".into()),
        };
        let resolved = resolve_embed(&embed, &[note("Host.md")], &index).unwrap();
        assert_eq!(resolved.note, note("Notes/Guide.md"));
        assert_eq!(resolved.heading.as_deref(), Some("CAFÉ%20NOTES"));
        assert_eq!(
            block_summary(&resolved.document),
            vec!["h:Café Notes", "p:keep", "h:Deep", "p:deeper"]
        );
        assert!(!resolved.document.truncated);
    }

    #[test]
    fn resolves_nested_embeds_from_each_note_and_stops_cycles() {
        let index = embed_index(&[
            ("Host.md", "![[Middle]]"),
            ("Middle.md", "Middle\n\n![[Leaf]]\n\n![[Host]]"),
            ("Leaf.md", "Leaf body"),
        ]);
        let host = note("Host.md");
        let host_source = index.source(&host).unwrap().to_owned();
        let middle_embed = note_embed(&host_source);
        let middle = resolve_embed(&middle_embed, std::slice::from_ref(&host), &index).unwrap();
        assert_eq!(middle.note, note("Middle.md"));
        let middle_text = block_summary(&middle.document);
        assert_eq!(middle_text[0], "p:Middle");

        let leaf_embed = first_note_embed(&middle.document);
        assert_eq!(leaf_embed.target, "Leaf");
        let leaf =
            resolve_embed(&leaf_embed, &[host.clone(), middle.note.clone()], &index).unwrap();
        assert_eq!(leaf.note, note("Leaf.md"));
        assert_eq!(block_summary(&leaf.document), vec!["p:Leaf body"]);

        let host_embed = middle
            .document
            .blocks
            .iter()
            .filter_map(|block| match block {
                Block::Paragraph(spans) => {
                    spans.iter().find_map(|span| span.style.note_embed.clone())
                }
                _ => None,
            })
            .find(|embed| embed.target == "Host")
            .unwrap();
        let error =
            resolve_embed(&host_embed, &[host.clone(), middle.note.clone()], &index).unwrap_err();
        assert_eq!(
            error,
            NoteEmbedError::Cycle {
                note: host.clone(),
                chain: vec![host.clone(), middle.note.clone(), host.clone()],
            }
        );
        assert!(
            error
                .message()
                .contains("Embed cycle stopped at Host.md: Host.md -> Middle.md -> Host.md")
        );
        assert_eq!(index.source(&host), Some(host_source.as_str()));
        assert_eq!(
            index.source(&note("Middle.md")),
            Some("Middle\n\n![[Leaf]]\n\n![[Host]]")
        );
        assert_eq!(index.source(&note("Leaf.md")), Some("Leaf body"));
    }

    #[test]
    fn reports_missing_ambiguous_heading_source_and_depth_errors() {
        let index = embed_index(&[
            ("Host.md", "host"),
            ("One/Plan.md", "one"),
            ("Two/Plan.md", "two"),
            ("Guide.md", "Guide body"),
        ]);
        let missing = resolve_embed(
            &WikiEmbed {
                target: "Nowhere".into(),
                heading: None,
                label: None,
            },
            &[note("Host.md")],
            &index,
        )
        .unwrap_err();
        assert_eq!(
            missing,
            NoteEmbedError::Missing {
                target: "Nowhere".into(),
            }
        );
        assert_eq!(missing.message(), "Note not found: Nowhere");

        let ambiguous = resolve_embed(
            &WikiEmbed {
                target: "Plan".into(),
                heading: None,
                label: None,
            },
            &[note("Host.md")],
            &index,
        )
        .unwrap_err();
        assert_eq!(
            ambiguous,
            NoteEmbedError::Ambiguous {
                target: "Plan".into(),
                candidates: vec![note("One/Plan.md"), note("Two/Plan.md")],
            }
        );
        assert_eq!(
            ambiguous.message(),
            "Embed target is ambiguous: Plan matches One/Plan.md, Two/Plan.md. Use a workspace-relative path or unique title."
        );

        let heading = resolve_embed(
            &WikiEmbed {
                target: "Guide".into(),
                heading: Some("Nope".into()),
                label: None,
            },
            &[note("Host.md")],
            &index,
        )
        .unwrap_err();
        assert_eq!(
            heading,
            NoteEmbedError::HeadingMissing {
                note: note("Guide.md"),
                heading: "Nope".into(),
            }
        );
        assert_eq!(heading.message(), "Heading not found in Guide.md: Nope");

        let unavailable = resolve_note_embed(
            &WikiEmbed {
                target: "Guide".into(),
                heading: None,
                label: None,
            },
            &[note("Host.md")],
            |_| LinkResolution::Note(note("Guide.md")),
            |_| None,
        )
        .unwrap_err();
        assert_eq!(
            unavailable,
            NoteEmbedError::SourceUnavailable {
                note: note("Guide.md"),
            }
        );
        assert_eq!(
            unavailable.message(),
            "Embedded note is unavailable: Guide.md"
        );

        let embed = WikiEmbed {
            target: "Guide".into(),
            heading: None,
            label: None,
        };
        let mut stack: Vec<NoteId> = (0..MAX_EMBED_DEPTH)
            .map(|index| note(&format!("Ancestor{index}.md")))
            .collect();
        assert!(resolve_embed(&embed, &stack, &index).is_ok());
        stack.push(note("Ancestor8.md"));
        let depth = resolve_embed(&embed, &stack, &index).unwrap_err();
        assert_eq!(
            depth,
            NoteEmbedError::DepthExceeded {
                note: note("Guide.md"),
                limit: MAX_EMBED_DEPTH,
            }
        );
        assert_eq!(
            depth.message(),
            "Embed depth limit reached (8) before Guide.md. Open the note to read the rest."
        );
    }
}
