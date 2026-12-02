//! Parsed, framework-independent reading view. HTML remains literal text.

use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag};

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
    pub checked: Option<bool>,
    pub blocks: Vec<Block>,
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
    pub image: Option<String>,
}

pub fn parse(markdown: &str) -> ReadingDocument {
    let cutoff = markdown
        .match_indices('\n')
        .nth(499)
        .map(|(byte, _)| byte + 1);
    let truncated = cutoff.is_some_and(|byte| byte < markdown.len());
    let source = &markdown[..cutoff.unwrap_or(markdown.len())];
    let source = without_frontmatter(source);
    let options =
        Options::ENABLE_TABLES | Options::ENABLE_TASKLISTS | Options::ENABLE_STRIKETHROUGH;
    let nodes = collect_nodes(
        &mut Parser::new_ext(source, options).into_offset_iter(),
        source,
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
    Embed { path: String, caption: String },
}

fn collect_nodes<'a>(
    events: &mut impl Iterator<Item = (Event<'a>, std::ops::Range<usize>)>,
    source: &str,
) -> Vec<Node<'a>> {
    let mut nodes = Vec::new();
    while let Some((event, range)) = events.next() {
        match event {
            Event::Start(tag) => {
                let children = collect_nodes(events, source);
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
            event => nodes.push(Node::Leaf(event)),
        }
    }
    nodes
}

fn blocks(nodes: &[Node<'_>]) -> Vec<Block> {
    let mut out = Vec::new();
    let mut pending = Vec::new();
    for node in nodes {
        let block = match node {
            Node::Container(Tag::Paragraph, children) => Some(Block::Paragraph(inlines(children))),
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
                            checked: task_marker(children),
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

fn task_marker(nodes: &[Node<'_>]) -> Option<bool> {
    nodes.iter().find_map(|node| match node {
        Node::Leaf(Event::TaskListMarker(checked)) => Some(*checked),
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
        assert_eq!(items[0].checked, None);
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
        assert_eq!(items[0].checked, Some(true));
        assert_eq!(items[1].checked, Some(false));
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
    fn images_keep_alt_text_and_destinations_while_wikilinks_stay_literal() {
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
        assert_eq!(text(spans), "[[Ordinary Note]]");
        assert_eq!(spans[0].style, InlineStyle::default());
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
}
