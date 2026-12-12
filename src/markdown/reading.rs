//! Parsed, framework-independent reading view. HTML remains literal text.

use std::ops::Range;

use pulldown_cmark::{CodeBlockKind, Event, LinkType, Options, Parser, Tag};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadingDocument {
    pub blocks: Vec<Block>,
    pub truncated: bool,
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
}

pub fn parse(markdown: &str) -> ReadingDocument {
    let cutoff = markdown
        .match_indices('\n')
        .nth(499)
        .map(|(byte, _)| byte + 1);
    let truncated = cutoff.is_some_and(|byte| byte < markdown.len());
    let limited = &markdown[..cutoff.unwrap_or(markdown.len())];
    let source = without_frontmatter(limited.strip_prefix('\u{feff}').unwrap_or(limited));
    let source_offset = limited.len() - source.len();
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_WIKILINKS
        | Options::ENABLE_MATH;
    let nodes = collect_nodes(
        &mut Parser::new_ext(source, options).into_offset_iter(),
        source,
        source_offset,
        0,
    );
    ReadingDocument {
        blocks: blocks(&nodes),
        truncated,
    }
}

fn without_frontmatter(source: &str) -> &str {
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
        path: String,
        caption: String,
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
    source_offset: usize,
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
                    if let Some((path, caption)) = obsidian_embed(&source[range]) {
                        nodes.push(Node::Embed {
                            path: path.into(),
                            caption: caption.into(),
                        });
                        continue;
                    }
                }
                nodes.push(Node::Container(tag, children));
            }
            Event::End(_) => break,
            Event::TaskListMarker(checked) => {
                let marker = &source[range.clone()];
                let leading = marker.len() - marker.trim_start_matches([' ', '\t']).len();
                let start = range.start + leading + source_offset;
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
            Node::Container(Tag::Table(_), children) => {
                let mut head = Vec::new();
                let mut rows = Vec::new();
                for child in children {
                    match child {
                        Node::Container(Tag::TableHead, cells) => head = table_cells(cells),
                        Node::Container(Tag::TableRow, cells) => rows.push(table_cells(cells)),
                        _ => {}
                    }
                }
                Some(Block::Table { head, rows })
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

fn obsidian_embed(source: &str) -> Option<(&str, &str)> {
    let inner = source.trim().strip_prefix("![[")?.strip_suffix("]]")?;
    let (path, caption) = inner.split_once('|').unwrap_or((inner, inner));
    (!path.is_empty() && !inner.contains("]]") && !inner.contains('\n')).then_some((path, caption))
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
        Node::Embed { path, caption } => {
            style.image = Some(path.clone());
            out.push(Inline {
                text: caption.clone(),
                style,
            });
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
        let Block::Table { head, rows } = &doc.blocks[0] else {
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
}
