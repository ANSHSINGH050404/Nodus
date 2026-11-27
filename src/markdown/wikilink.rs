//! WikiLink extraction.
//!
//! Links are scanned line by line so fenced code blocks, frontmatter, and
//! inline code can be skipped without a full Markdown parse. A WikiLink never
//! spans a line.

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
    let mut links = Vec::new();
    let mut in_frontmatter = false;
    let mut fence: Option<(char, usize)> = None;
    let mut offset = 0usize;
    let mut line_number = 0usize;

    for line in text.split_inclusive('\n') {
        let line_start = offset;
        offset += line.len();
        let without_newline = line.strip_suffix('\n').unwrap_or(line);
        let line_text = without_newline
            .strip_suffix('\r')
            .unwrap_or(without_newline);
        let trimmed = line_text.trim_start();

        if line_number == 0 && trimmed == "---" {
            in_frontmatter = true;
            line_number += 1;
            continue;
        }
        if in_frontmatter {
            if trimmed == "---" || trimmed == "..." {
                in_frontmatter = false;
            }
            line_number += 1;
            continue;
        }

        if let Some((fence_char, fence_len)) = fence {
            let run = trimmed.chars().take_while(|ch| *ch == fence_char).count();
            if run >= fence_len && trimmed[run..].trim().is_empty() {
                fence = None;
            }
            line_number += 1;
            continue;
        }
        if let Some((fence_char, fence_len)) = opening_fence(trimmed) {
            fence = Some((fence_char, fence_len));
            line_number += 1;
            continue;
        }

        scan_line(line_text, line_start, line_number, &mut links);
        line_number += 1;
    }

    links
}

fn opening_fence(trimmed: &str) -> Option<(char, usize)> {
    let mut chars = trimmed.chars();
    let first = chars.next()?;
    if first != '`' && first != '~' {
        return None;
    }
    let len = trimmed.chars().take_while(|ch| *ch == first).count();
    if len < 3 {
        return None;
    }
    // An info string is allowed after the fence.
    Some((first, len))
}

fn scan_line(line: &str, line_start: usize, line_number: usize, links: &mut Vec<WikiLink>) {
    let bytes = line.as_bytes();
    let mut index = 0usize;
    while index < bytes.len() {
        // Skip inline code spans. A run of N backticks is closed by N backticks.
        if bytes[index] == b'`' {
            let run = bytes[index..]
                .iter()
                .take_while(|byte| **byte == b'`')
                .count();
            let content_start = index + run;
            let mut search = content_start;
            let mut closed = None;
            while search < bytes.len() {
                if bytes[search] == b'`' {
                    let close_run = bytes[search..]
                        .iter()
                        .take_while(|byte| **byte == b'`')
                        .count();
                    if close_run == run {
                        closed = Some(search + close_run);
                        break;
                    }
                    search += close_run;
                } else {
                    search += 1;
                }
            }
            index = closed.unwrap_or(content_start);
            continue;
        }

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
            }
            index = close + 2;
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
