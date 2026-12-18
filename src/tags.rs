//! Tag extraction and vault-wide tag counts.

use std::collections::BTreeMap;
use std::ops::Range;

use crate::notes::NoteId;

/// Find inline Markdown tags such as `#ideas` and `#projects/active`.
/// Heading markers, code spans, and URL fragments are ignored.
pub fn extract_tags(markdown: &str) -> Vec<String> {
    let excluded = crate::markdown::source::excluded_ranges(markdown);
    extract_tags_excluding(markdown, &excluded)
}

pub(crate) fn extract_tags_excluding(markdown: &str, excluded: &[Range<usize>]) -> Vec<String> {
    let mut tags = Vec::new();
    let mut frontmatter = false;
    let mut tag_list = false;
    let mut offset = 0;
    let closed_frontmatter = has_closed_frontmatter(markdown);
    // `excluded` is sorted by start. Walk it forward instead of scanning the
    // whole list for every character; code-heavy notes can have thousands of
    // inline ranges and would otherwise cost quadratic time.
    let mut excluded_index = 0usize;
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
        if !line.as_bytes().contains(&b'#') {
            continue;
        }
        let chars: Vec<(usize, char)> = line.char_indices().collect();
        let mut i = 0;
        while i < chars.len() {
            let (byte_index, ch) = chars[i];
            let absolute = line_start + byte_index;
            while excluded
                .get(excluded_index)
                .is_some_and(|range| range.end <= absolute)
            {
                excluded_index += 1;
            }
            if let Some(range) = excluded.get(excluded_index)
                && range.start <= absolute
            {
                let jump_absolute = range.end;
                i += 1;
                while i < chars.len() && line_start + chars[i].0 < jump_absolute {
                    i += 1;
                }
                continue;
            }
            if ch != '#' {
                i += 1;
                continue;
            }
            let slashes = chars[..i]
                .iter()
                .rev()
                .take_while(|(_, c)| *c == '\\')
                .count();
            let boundary = i == 0
                || !(chars[i - 1].1.is_alphanumeric()
                    || is_combining_mark(chars[i - 1].1)
                    || matches!(chars[i - 1].1, '_' | '/'));
            if slashes % 2 == 1
                || !boundary
                || chars
                    .get(i + 1)
                    .is_none_or(|(_, c)| !c.is_alphanumeric() && *c != '_')
            {
                i += 1;
                continue;
            }
            let start = chars[i + 1].0;
            let mut end = i + 1;
            while chars.get(end).is_some_and(|(_, c)| {
                c.is_alphanumeric() || is_combining_mark(*c) || matches!(c, '_' | '-' | '/')
            }) {
                end += 1;
            }
            let end_byte = chars.get(end).map_or(line.len(), |(byte, _)| *byte);
            if let Some(tag) = line.get(start..end_byte) {
                tags.push(tag.to_lowercase());
            }
            i = end.max(i + 1);
        }
    }
    tags.sort();
    tags.dedup();
    tags
}

/// True when the file opens with `---` and a later `---`/`...` line
/// closes it. An unclosed opener is a horizontal rule, not frontmatter, so
/// the lines after it are body text (#24).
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

/// Combining diacritical marks (e.g. U+0301) are not alphanumeric, but
/// they extend the preceding letter, so a decomposed `e\u{301}` is one
/// letter for tag purposes.
fn is_combining_mark(c: char) -> bool {
    matches!(
        c,
        '\u{0300}'..='\u{036f}'
            | '\u{1ab0}'..='\u{1aff}'
            | '\u{1dc0}'..='\u{1dff}'
            | '\u{20d0}'..='\u{20ff}'
            | '\u{fe20}'..='\u{fe2f}'
    )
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
    fn inline_tags_keep_unicode_letters() {
        assert_eq!(extract_tags("#café #東京"), vec!["café", "東京"]);
        assert_eq!(extract_tags("#cafe\u{301}"), vec!["cafe\u{301}"]);
        assert_eq!(
            extract_tags("#naïve/東京 #проекты"),
            vec!["naïve/東京", "проекты"]
        );
        assert_eq!(
            extract_tags("# Café 東京\n`#hiddené` \\#escapedé https://example/#fragmenté #réel"),
            vec!["réel"]
        );
    }

    #[test]
    fn inline_tags_skip_adjacent_and_multiline_excluded_ranges() {
        let text = "`a`#one `b`#two `c`\n#three `#hidden` #four\n```\n#block\n```\n#five";
        assert_eq!(
            extract_tags(text),
            vec!["five", "four", "one", "three", "two"]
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
