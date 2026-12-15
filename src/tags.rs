//! Tag extraction and vault-wide tag counts.

use std::collections::BTreeMap;

use crate::notes::NoteId;

/// Find inline Markdown tags such as `#ideas` and `#projects/active`.
/// Heading markers, code spans, and URL fragments are ignored.
pub fn extract_tags(markdown: &str) -> Vec<String> {
    let mut tags = Vec::new();
    let excluded = crate::markdown::source::excluded_ranges(markdown);
    let mut frontmatter = false;
    let mut tag_list = false;
    let mut offset = 0;
    let closed_frontmatter = has_closed_frontmatter(markdown);
    for (line_index, line) in markdown.split_inclusive('\n').enumerate() {
        let line_start = offset;
        offset += line.len();
        let trimmed = line.trim();
        if line_index == 0 && closed_frontmatter && trimmed.trim_start_matches('\u{feff}') == "---"
        {
            frontmatter = true;
            continue;
        }
        if frontmatter {
            if matches!(trimmed, "---" | "...") {
                frontmatter = false;
                tag_list = false;
                continue;
            }
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            if !line.starts_with([' ', '\t']) {
                tag_list = false;
                if let Some((key, value)) = trimmed.split_once(':') {
                    if key.eq_ignore_ascii_case("tags") {
                        let cleaned = strip_yaml_comment(value).trim();
                        tag_list = cleaned.is_empty();
                        let inner = cleaned
                            .strip_prefix('[')
                            .and_then(|rest| rest.strip_suffix(']'))
                            .unwrap_or(cleaned);
                        for part in inner.split([',', ' ', '\t']) {
                            push_tag(&mut tags, part);
                        }
                    }
                }
            } else if tag_list {
                if let Some(value) = trimmed.strip_prefix("- ") {
                    push_tag(&mut tags, value);
                } else {
                    tag_list = false;
                }
            }
            continue;
        }
        let bytes = line.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            let absolute = line_start + i;
            if let Some(range) = excluded.iter().find(|range| range.contains(&absolute)) {
                i = (range.end - line_start).min(bytes.len());
                continue;
            }
            if bytes[i] != b'#' {
                i += 1;
                continue;
            }
            let slashes = bytes[..i]
                .iter()
                .rev()
                .take_while(|byte| **byte == b'\\')
                .count();
            let boundary = i == 0
                || !(bytes[i - 1].is_ascii_alphanumeric() || matches!(bytes[i - 1], b'_' | b'/'));
            if slashes % 2 == 1
                || !boundary
                || bytes
                    .get(i + 1)
                    .is_none_or(|b| !b.is_ascii_alphanumeric() && *b != b'_')
            {
                i += 1;
                continue;
            }
            let start = i + 1;
            let mut end = start;
            while end < bytes.len()
                && (bytes[end].is_ascii_alphanumeric() || matches!(bytes[end], b'_' | b'-' | b'/'))
            {
                end += 1;
            }
            if let Some(tag) = line.get(start..end) {
                tags.push(tag.to_lowercase());
            }
            i = end.max(i + 1);
        }
    }
    tags.sort();
    tags.dedup();
    tags
}

fn has_closed_frontmatter(markdown: &str) -> bool {
    let mut lines = markdown.split_inclusive('\n');
    let Some(first) = lines.next() else {
        return false;
    };
    if first.trim_start_matches('\u{feff}').trim() != "---" {
        return false;
    }
    lines.any(|line| matches!(line.trim(), "---" | "..."))
}

/// Remove a trailing YAML comment (` # ...`) that sits outside quotes, so
/// comment words never become tags and a quoted '#tag' stays intact (#26).
fn strip_yaml_comment(value: &str) -> &str {
    let mut quote: Option<char> = None;
    let mut previous: Option<char> = None;
    for (index, ch) in value.char_indices() {
        match quote {
            Some(opening) => {
                if ch == opening {
                    quote = None;
                }
            }
            None => {
                if matches!(ch, '\'' | '"') {
                    quote = Some(ch);
                } else if ch == '#'
                    && previous.is_none_or(|previous| {
                        previous.is_whitespace() || matches!(previous, '[' | ',')
                    })
                {
                    return &value[..index];
                }
            }
        }
        previous = Some(ch);
    }
    value
}

fn push_tag(tags: &mut Vec<String>, value: &str) {
    let tag = strip_yaml_comment(value)
        .trim()
        .trim_matches(['\'', '"', ',', ']'])
        .trim_start_matches('#');
    if !tag.is_empty() {
        tags.push(tag.to_lowercase());
    }
}

/// Group note IDs by tag, with each note counted once per tag.
pub fn tag_map(notes: &[(NoteId, String)]) -> BTreeMap<String, Vec<NoteId>> {
    let mut result: BTreeMap<String, Vec<NoteId>> = BTreeMap::new();
    for (note, body) in notes {
        for tag in extract_tags(body) {
            result.entry(tag).or_default().push(note.clone());
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn yaml_lists_only_contribute_when_they_belong_to_tags() {
        assert_eq!(
            extract_tags(
                "\u{feff}---\nauthors:\n  - Alice\ntags:\n  - Work\nrelated:\n  - Project\n...\n#visible"
            ),
            vec!["visible", "work"]
        );
    }

    #[test]
    fn code_regions_and_escaped_hashes_do_not_create_tags() {
        let text = "````\n```\n#hidden\n````\n\n> ~~~\n> #quoted\n> ~~~\n\n    #indented\n\n`multi\n#inline\nline`\n\n\\#escaped #visible";
        assert_eq!(extract_tags(text), vec!["visible"]);
    }
    #[test]
    fn extracts_tags_and_skips_code_headings_urls() {
        assert_eq!(
            extract_tags(
                "# Heading\nIdeas #Research #projects/active `#nope` https://x/#fragment\n```\n#hidden\n```"
            ),
            vec!["projects/active", "research"]
        );
    }

    #[test]
    fn unclosed_frontmatter_opener_keeps_inline_tags() {
        assert_eq!(extract_tags("---\n[[Note]] #idea"), vec!["idea"]);
    }

    #[test]
    fn frontmatter_tag_comments_do_not_create_phantom_tags() {
        assert_eq!(
            extract_tags("---\ntags: [red, blue] # comment\n---\n"),
            vec!["blue", "red"]
        );
        assert_eq!(
            extract_tags("---\ntags:\n  - red # comment\n  - blue\n---\n"),
            vec!["blue", "red"]
        );
        assert_eq!(
            extract_tags("---\ntags: ['#Work'] # comment\n---\n"),
            vec!["work"]
        );
        assert_eq!(
            extract_tags("---\ntags:\n  - '#Work' # comment\n---\n"),
            vec!["work"]
        );
    }

    #[test]
    fn reads_inline_and_list_yaml_tags() {
        assert_eq!(
            extract_tags("---\ntags: [Research, '#Work']\n---\ntext"),
            vec!["research", "work"]
        );
        assert_eq!(
            extract_tags("---\ntags:\n  - one\n  - two\n---"),
            vec!["one", "two"]
        );
    }
}
