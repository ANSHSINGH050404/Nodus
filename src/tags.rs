//! Tag extraction and vault-wide tag counts.

use std::collections::BTreeMap;

use crate::notes::NoteId;

/// Find inline Markdown tags such as `#ideas` and `#projects/active`.
/// Heading markers, code spans, and URL fragments are ignored.
pub fn extract_tags(markdown: &str) -> Vec<String> {
    let mut tags = Vec::new();
    let mut frontmatter = false;
    let mut in_fence = false;
    for (line_index, line) in markdown.lines().enumerate() {
        let trimmed = line.trim_start();
        if line_index == 0 && trimmed.trim() == "---" {
            frontmatter = true;
            continue;
        } else if trimmed.trim() == "---" && frontmatter {
            frontmatter = false;
            continue;
        }
        if frontmatter {
            if let Some((key, value)) = line.trim().split_once(':') {
                if key.trim().eq_ignore_ascii_case("tags") {
                    let value = value.trim().trim_matches(['[', ']']);
                    for part in value.split([',', ' ', '\t']) {
                        let tag = part
                            .trim()
                            .trim_matches(['\'', '"', ','])
                            .trim_start_matches('#');
                        if !tag.is_empty() {
                            tags.push(tag.to_lowercase());
                        }
                    }
                    continue;
                }
            }
            if let Some(value) = line.trim().strip_prefix("-") {
                let tag = value
                    .trim()
                    .trim_matches(['\'', '"'])
                    .trim_start_matches('#');
                if !tag.is_empty() {
                    tags.push(tag.to_lowercase());
                }
            }
            continue;
        }
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        let bytes = line.as_bytes();
        let mut i = 0;
        let mut in_code = false;
        while i < bytes.len() {
            if bytes[i] == b'`' {
                in_code = !in_code;
                i += 1;
                continue;
            }
            if bytes[i] != b'#' || in_code {
                i += 1;
                continue;
            }
            let boundary = i == 0
                || !(bytes[i - 1].is_ascii_alphanumeric()
                    || bytes[i - 1] == b'_'
                    || bytes[i - 1] == b'/');
            if !boundary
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
    fn extracts_tags_and_skips_code_headings_urls() {
        assert_eq!(
            extract_tags(
                "# Heading\nIdeas #Research #projects/active `#nope` https://x/#fragment\n```\n#hidden\n```"
            ),
            vec!["projects/active", "research"]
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
