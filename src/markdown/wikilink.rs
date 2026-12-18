//! WikiLink extraction.
//!
//! A Markdown parse excludes code and frontmatter before line-local link
//! candidates enter the index. A WikiLink never spans a line.

use std::ops::Range;

/// A `[[Target]]`, `[[Target|Label]]`, or `[[Target#Heading]]` reference.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WikiLink {
    /// The note name or relative path before any `#` or `|`.
    pub target: String,
    /// The optional heading after `#`.
    pub heading: Option<String>,
    /// The optional display text after `|`.
    pub label: Option<String>,
    /// Byte range in the source, including brackets and a leading `!` for embeds.
    pub range: Range<usize>,
    /// Zero-based source line.
    pub line: usize,
    /// Whether the link was written as an embed (`![[...]]`).
    pub embed: bool,
}

impl WikiLink {
    /// The text a reader should see.
    pub fn display(&self) -> &str {
        self.label.as_deref().unwrap_or(&self.target)
    }

    /// The target with a heading, if any, for display in link lists.
    pub fn full_target(&self) -> String {
        match &self.heading {
            Some(heading) => format!("{}#{heading}", self.target),
            None => self.target.clone(),
        }
    }
}

/// Extract every WikiLink in `text`, ignoring code spans, fenced code blocks,
/// and YAML frontmatter.
pub fn extract_wikilinks(text: &str) -> Vec<WikiLink> {
    let excluded = super::source::excluded_ranges(text);
    extract_wikilinks_excluding(text, &excluded)
}

pub(crate) fn extract_wikilinks_excluding(text: &str, excluded: &[Range<usize>]) -> Vec<WikiLink> {
    let mut links = Vec::new();
    let mut offset = 0;
    for (line_number, line) in text.split_inclusive('\n').enumerate() {
        let content = line.trim_end_matches(['\r', '\n']);
        // A WikiLink always contains `[[`, so lines without `[` cannot
        // contribute one. This keeps plain notes cheap to scan.
        if content.as_bytes().contains(&b'[') {
            scan_line(content, offset, line_number, &mut links);
        }
        offset += line.len();
    }
    if excluded.is_empty() || links.is_empty() {
        return links;
    }
    // Excluded ranges and links are both ordered by source position.
    let mut excluded_index = 0usize;
    links.retain(|link| {
        while excluded
            .get(excluded_index)
            .is_some_and(|range| range.end <= link.range.start)
        {
            excluded_index += 1;
        }
        excluded
            .get(excluded_index)
            .is_none_or(|range| range.start >= link.range.end)
    });
    links
}

fn scan_line(line: &str, line_start: usize, line_number: usize, links: &mut Vec<WikiLink>) {
    let bytes = line.as_bytes();
    let mut index = 0usize;
    while index < bytes.len() {
        let embed = bytes[index] == b'!' && bytes.get(index + 1) == Some(&b'[');
        let bracket_start = if embed { index + 1 } else { index };
        if bytes.get(bracket_start) == Some(&b'[')
            && bytes.get(bracket_start + 1) == Some(&b'[')
            && !is_escaped(line, bracket_start)
        {
            let content_start = bracket_start + 2;
            let Some(close) = find_close(line, content_start) else {
                index += 1;
                continue;
            };
            let inner = &line[content_start..close];
            if let Some((target, heading, label)) = parse_wikilink_inner(inner) {
                links.push(WikiLink {
                    target,
                    heading,
                    label,
                    range: (line_start + if embed { index } else { bracket_start })
                        ..(line_start + close + 2),
                    line: line_number,
                    embed,
                });
                index = close + 2;
            } else {
                index += 1;
            }
            continue;
        }

        index += 1;
    }
}

fn find_close(line: &str, from: usize) -> Option<usize> {
    let bytes = line.as_bytes();
    let mut index = from;
    while index + 1 < bytes.len() {
        if bytes[index] == b']' && bytes[index + 1] == b']' && !is_escaped(line, index) {
            return Some(index);
        }
        index += 1;
    }
    None
}

fn is_escaped(line: &str, index: usize) -> bool {
    if index == 0 {
        return false;
    }
    let mut backslashes = 0;
    let mut cursor = index;
    while cursor > 0 && line.as_bytes()[cursor - 1] == b'\\' {
        backslashes += 1;
        cursor -= 1;
    }
    backslashes % 2 == 1
}

/// Parse the inside of `[[...]]`.
pub fn parse_wikilink_inner(inner: &str) -> Option<(String, Option<String>, Option<String>)> {
    if inner.is_empty() || inner.len() > 512 || inner.contains(['\n', '\r', '[']) {
        return None;
    }
    let (target_part, label) = match inner.split_once('|') {
        Some((target, label)) => {
            let label = label.trim();
            (target, (!label.is_empty()).then(|| label.to_string()))
        }
        None => (inner, None),
    };
    let (target, heading) = match target_part.split_once('#') {
        Some((target, heading)) => {
            let heading = heading.trim();
            (target, (!heading.is_empty()).then(|| heading.to_string()))
        }
        None => (target_part, None),
    };
    let target = target.trim();
    if target.is_empty() {
        return None;
    }
    if target.starts_with('/') || target.starts_with('\\') {
        return None;
    }
    if target
        .split(['/', '\\'])
        .any(|component| component == ".." || component.is_empty())
    {
        return None;
    }
    Some((target.to_string(), heading, label))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_regions_do_not_contribute_links_but_offsets_are_preserved() {
        let text = "\u{feff}---\nvalue: [[Metadata]]\n...\n\n    [[Indented]]\n\n> ```\n> [[Quoted]]\n> ```\n\n`multi\n[[Inline]]\nline`\n\n[[Visible]]";
        let links = extract_wikilinks(text);
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].target, "Visible");
        assert_eq!(&text[links[0].range.clone()], "[[Visible]]");
        assert_eq!(
            links[0].line,
            text[..links[0].range.start].matches('\n').count()
        );
    }

    #[test]
    fn extracts_plain_and_aliased_links() {
        let links = extract_wikilinks("See [[Nodus]] and [[Other|Alias]].");
        assert_eq!(links.len(), 2);
        assert_eq!(links[0].target, "Nodus");
        assert_eq!(links[0].label, None);
        assert_eq!(links[1].target, "Other");
        assert_eq!(links[1].label.as_deref(), Some("Alias"));
        assert_eq!(links[1].display(), "Alias");
    }

    #[test]
    fn extracts_heading_links() {
        let links = extract_wikilinks("[[Notes/Design#Spacing]]");
        assert_eq!(links[0].target, "Notes/Design");
        assert_eq!(links[0].heading.as_deref(), Some("Spacing"));
        assert_eq!(links[0].full_target(), "Notes/Design#Spacing");
    }

    #[test]
    fn ignores_inline_code() {
        let links = extract_wikilinks("`[[Not a link]]` but [[Yes]]");
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].target, "Yes");
    }

    #[test]
    fn unmatched_opener_in_inline_code_does_not_hide_the_next_link() {
        let text = "before `[[dangling` [[Real]]";
        let links = extract_wikilinks(text);
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].target, "Real");
        assert_eq!(&text[links[0].range.clone()], "[[Real]]");
    }

    #[test]
    fn multiple_code_spans_do_not_hide_later_links() {
        let text = "`[[one` [[First]] `[[two` [[Second|Label]] `[[three` end";
        let links = extract_wikilinks(text);
        assert_eq!(
            links
                .iter()
                .map(|link| link.target.as_str())
                .collect::<Vec<_>>(),
            vec!["First", "Second"]
        );
        assert_eq!(&text[links[0].range.clone()], "[[First]]");
        assert_eq!(&text[links[1].range.clone()], "[[Second|Label]]");
    }

    #[test]
    fn ignores_fenced_code() {
        let text = "before [[One]]\n```rust\n[[Not]]\n```\nafter [[Two]]";
        let links = extract_wikilinks(text);
        assert_eq!(
            links
                .iter()
                .map(|link| link.target.as_str())
                .collect::<Vec<_>>(),
            vec!["One", "Two"]
        );
    }

    #[test]
    fn ignores_frontmatter() {
        let text = "---\nlink: \"[[Not]]\"\n---\n[[Yes]]";
        let links = extract_wikilinks(text);
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].target, "Yes");
    }

    #[test]
    fn unclosed_frontmatter_opener_is_a_horizontal_rule() {
        let links = extract_wikilinks("---\n[[Note]] #idea");
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].target, "Note");
        let links = extract_wikilinks("---\n[[Not]]\n---\n[[Yes]]");
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].target, "Yes");
    }

    #[test]
    fn marks_embeds() {
        let links = extract_wikilinks("![[Image]]");
        assert_eq!(links.len(), 1);
        assert!(links[0].embed);
        assert_eq!(links[0].range.start, 0);
        assert_eq!(links[0].range.end, 10);
    }

    #[test]
    fn skips_escaped_links() {
        let links = extract_wikilinks(r"\[[Not]] and [[Yes]]");
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].target, "Yes");
    }

    #[test]
    fn rejects_unsafe_targets() {
        assert!(parse_wikilink_inner("../secret").is_none());
        assert!(parse_wikilink_inner("/etc/passwd").is_none());
        assert!(parse_wikilink_inner("a//b").is_none());
        assert!(parse_wikilink_inner("").is_none());
        assert!(parse_wikilink_inner("a[b").is_none());
        assert!(parse_wikilink_inner("a\nb").is_none());
    }

    #[test]
    fn tracks_line_numbers() {
        let links = extract_wikilinks("one\ntwo [[Here]]\nthree");
        assert_eq!(links[0].line, 1);
    }
}
