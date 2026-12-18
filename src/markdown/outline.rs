//! A source-positioned outline and stable heading fragments, independent of UI.

use std::collections::HashSet;

use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heading {
    pub level: u8,
    pub title: String,
    /// Zero-based source line, including frontmatter and a possible BOM.
    pub line: usize,
    pub anchor: String,
}

impl Heading {
    /// A Markdown fragment link for use inside the same note.
    pub fn local_link(&self) -> String {
        let label = self
            .title
            .replace('\\', "\\\\")
            .replace('[', "\\[")
            .replace(']', "\\]");
        format!("[{label}](#{})", self.anchor)
    }

    pub fn matches(&self, query: &str) -> bool {
        let fold = |s: &str| s.to_lowercase().replace('ς', "σ");
        let title = fold(&self.title);
        query
            .split_whitespace()
            .all(|term| title.contains(&fold(term)))
    }
}

#[derive(Default)]
pub(crate) struct AnchorNames {
    used: HashSet<String>,
}

impl AnchorNames {
    pub(crate) fn next(&mut self, title: &str) -> String {
        let base: String = title
            .to_lowercase()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join("-")
            .chars()
            .filter(|ch| ch.is_alphanumeric() || matches!(ch, '-' | '_'))
            .collect();
        let base = if base.is_empty() { "section" } else { &base };
        let mut name = base.to_string();
        let mut suffix = 0;
        while !self.used.insert(name.clone()) {
            suffix += 1;
            name = format!("{base}-{suffix}");
        }
        name
    }
}

/// Extract top-level ATX and Setext headings. Fenced/indented code, initial
/// frontmatter and headings nested in lists or quotes are excluded, matching
/// Reading mode's navigable top-level blocks.
pub fn headings(source: &str) -> Vec<Heading> {
    let body =
        super::reading::without_frontmatter(source.strip_prefix('\u{feff}').unwrap_or(source));
    let base = source.len() - body.len();
    let lines: Vec<_> = std::iter::once(0)
        .chain(source.match_indices('\n').map(|(i, _)| i + 1))
        .collect();
    let options = Options::ENABLE_STRIKETHROUGH | Options::ENABLE_WIKILINKS | Options::ENABLE_MATH;
    let mut depth = 0usize;
    let mut current = None;
    let mut title = String::new();
    let mut names = AnchorNames::default();
    let mut result = Vec::new();
    for (event, range) in Parser::new_ext(body, options).into_offset_iter() {
        match event {
            Event::Start(tag) => {
                if let Tag::Heading { level, .. } = tag
                    && depth == 0
                {
                    current = Some((level as u8, range.start + base));
                    title.clear();
                }
                depth += 1;
            }
            Event::End(tag) => {
                depth = depth.saturating_sub(1);
                if matches!(tag, TagEnd::Heading(_))
                    && let Some((level, offset)) = current.take()
                {
                    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
                    let anchor = names.next(&title);
                    result.push(Heading {
                        level,
                        title,
                        line: lines
                            .partition_point(|line| *line <= offset)
                            .saturating_sub(1),
                        anchor,
                    });
                }
            }
            Event::Text(text)
            | Event::Code(text)
            | Event::InlineMath(text)
            | Event::Html(text)
            | Event::InlineHtml(text)
                if current.is_some() =>
            {
                title.push_str(&text)
            }
            Event::SoftBreak | Event::HardBreak if current.is_some() => title.push(' '),
            _ => {}
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outlines_visible_headings_with_original_source_lines() {
        let source = "\u{feff}---\r\ntitle: hidden\r\n---\r\n# A **bold** `heading`\r\n\r\nSetext\r\n------\r\n\r\n```md\r\n# fenced\r\n```\r\n\r\n    # indented\r\n\r\n> # quoted\r\n\r\n- # nested\r\n\r\n## Café notes\r\n";
        let outline = headings(source);
        assert_eq!(
            outline
                .iter()
                .map(|h| (h.level, h.title.as_str(), h.line))
                .collect::<Vec<_>>(),
            [
                (1, "A bold heading", 3),
                (2, "Setext", 5),
                (2, "Café notes", 18)
            ]
        );
        assert_eq!(outline[0].anchor, "a-bold-heading");
        assert!(outline[2].matches("CAFÉ notes"));
        assert!(!outline[2].matches("missing"));
    }

    #[test]
    fn duplicate_fragments_avoid_existing_suffixes_and_empty_titles() {
        let outline = headings("# Same\n\n# Same-1\n\n# Same\n\n# !!!\n\n# ???\n");
        assert_eq!(
            outline
                .iter()
                .map(|h| h.anchor.as_str())
                .collect::<Vec<_>>(),
            ["same", "same-1", "same-2", "section", "section-1"]
        );
        assert_eq!(
            headings("# A [link](https://example.test) and \\[brackets\\]")[0].local_link(),
            "[A link and \\[brackets\\]](#a-link-and-brackets)"
        );
    }

    #[test]
    fn outline_has_no_reading_chunk_limit_and_keeps_unicode_wikilink_labels() {
        let source = format!("{}\n# [[Target|ΟΣ notes]]", "body\n".repeat(1200));
        let outline = headings(&source);
        assert_eq!(outline.len(), 1);
        assert_eq!(outline[0].line, 1201);
        assert_eq!(outline[0].title, "ΟΣ notes");
        assert!(outline[0].matches("οσ"));
    }

    #[test]
    fn copied_duplicate_fragments_resolve_after_loading_later_chunks() {
        let source = format!(
            "# Same\n\n# Same-1\n\n{}# Same\n",
            "Paragraph.\n\n".repeat(600)
        );
        let outline = headings(&source);
        assert!(outline[2].line >= 1200);
        let mut document = super::super::reading::parse(&source);
        assert!(document.truncated);
        for heading in outline {
            let index = document
                .load_through_heading(&source, &heading.anchor)
                .unwrap();
            let super::super::reading::Block::Heading { content, .. } = &document.blocks[index]
            else {
                panic!("heading destination");
            };
            assert_eq!(
                content
                    .iter()
                    .map(|span| span.text.as_str())
                    .collect::<String>(),
                heading.title
            );
        }
    }
}
