//! Small, source-preserving edits used by writing commands.
use std::ops::Range;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trigger {
    WikiLink,
    Slash,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub trigger: Trigger,
    pub range: Range<usize>,
    pub query: String,
    pub alias: String,
}

#[derive(Clone, Debug)]
pub struct Suggestion {
    pub label: String,
    pub detail: String,
    pub replacement: String,
    pub action: SuggestionAction,
    pub cursor: Option<usize>,
}

#[derive(Clone, Debug)]
pub enum SuggestionAction {
    Insert,
    CreateNote(String),
    Template,
}

pub fn slash_suggestions(query: &str, indent: &str, newline: &str) -> Vec<Suggestion> {
    [
        ("Heading 1", "# Heading"),
        ("Heading 2", "## Heading"),
        ("Heading 3", "### Heading"),
        ("Checklist", "- [ ] Task\n- [ ] "),
        ("Bullet list", "- Item\n- "),
        ("Numbered list", "1. Item\n2. "),
        (
            "Table",
            "| Column | Column |\n| --- | --- |\n| Text | Text |",
        ),
        ("Callout", "> [!note] Note\n> "),
        ("Quote", "> Quote"),
        ("Code block", "```\n\n```"),
        ("Divider", "---\n"),
        ("Template", ""),
    ]
    .into_iter()
    .filter(|(label, _)| label.to_lowercase().contains(&query.to_lowercase()))
    .map(|(label, snippet)| Suggestion {
        label: label.into(),
        detail: if label == "Template" {
            "Insert a local Markdown template"
        } else {
            "Insert Markdown"
        }
        .into(),
        replacement: snippet.replace('\n', &format!("{newline}{indent}")),
        action: if label == "Template" {
            SuggestionAction::Template
        } else {
            SuggestionAction::Insert
        },
        cursor: (label == "Code block").then_some(3 + newline.len() + indent.len()),
    })
    .collect()
}

/// Escape the label and destination without changing the selected source text.
pub fn markdown_link(label: &str, destination: &str) -> Option<String> {
    let destination = destination.trim();
    if destination.is_empty() || destination.chars().any(char::is_control) {
        return None;
    }
    let label = if label.is_empty() { destination } else { label };
    let label = label
        .replace('\\', "\\\\")
        .replace('[', "\\[")
        .replace(']', "\\]");
    let destination: String = destination
        .bytes()
        .map(|byte| {
            if byte.is_ascii_whitespace()
                || matches!(byte, b'(' | b')' | b'<' | b'>' | b'\\')
                || !byte.is_ascii()
            {
                format!("%{byte:02X}")
            } else {
                (byte as char).to_string()
            }
        })
        .collect();
    Some(format!("[{label}]({destination})"))
}

/// Look only at the current source line. The editor separately excludes code
/// and frontmatter using its incremental syntax cache.
pub fn request(source: &str, cursor: usize) -> Option<Request> {
    let before = source.get(..cursor)?;
    let line_start = before.rfind('\n').map_or(0, |i| i + 1);
    let indentation: usize = before[line_start..]
        .chars()
        .take_while(|ch| matches!(ch, ' ' | '\t'))
        .take(4)
        .map(|ch| if ch == '\t' { 4 } else { 1 })
        .sum();
    if indentation >= 4 {
        return None;
    }
    // Search a bounded suffix without disabling completion in long paragraphs.
    let mut start = cursor.saturating_sub(1024).max(line_start);
    while !source.is_char_boundary(start) {
        start += 1;
    }
    let line = &before[start..];
    if let Some(open) = line.rfind("[[") {
        let prefix = &line[..open];
        let escaped = prefix.chars().rev().take_while(|ch| *ch == '\\').count() % 2 == 1;
        let query = &line[open + 2..];
        if escaped
            || query.contains([']', '|', '['])
            || (start == line_start && prefix.matches('`').count() % 2 == 1)
        {
            return None;
        }
        let tail = source[cursor..].split(['\r', '\n']).next()?;
        let close = tail.find("]]");
        let alias = close
            .and_then(|end| tail[..end].find('|').map(|i| tail[i..end].to_owned()))
            .unwrap_or_default();
        return Some(Request {
            trigger: Trigger::WikiLink,
            range: start + open..cursor + close.map_or(0, |end| end + 2),
            query: query.to_owned(),
            alias,
        });
    }
    if start != line_start {
        return None;
    }
    let trimmed = line.trim_start_matches([' ', '\t']);
    let query = trimmed.strip_prefix('/')?;
    if query.contains(['/', '[', ']']) {
        return None;
    }
    Some(Request {
        trigger: Trigger::Slash,
        range: cursor - trimmed.len()..cursor,
        query: query.to_owned(),
        alias: String::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn completes_the_whole_link_without_losing_an_alias_or_unicode() {
        let source = "文 [[Pro|My label]] after";
        let request = request(source, "文 [[Pro".len()).unwrap();
        assert_eq!(request.trigger, Trigger::WikiLink);
        assert_eq!(request.query, "Pro");
        assert_eq!(request.alias, "|My label");
        let mut edited = source.to_owned();
        edited.replace_range(request.range, "[[Projects/Progress|My label]]");
        assert_eq!(edited, "文 [[Projects/Progress|My label]] after");
    }

    #[test]
    fn slash_inserts_a_checklist_with_the_existing_indentation_and_line_endings() {
        let source = "intro\r\n  /check";
        let request = request(source, source.len()).unwrap();
        let suggestions = slash_suggestions(&request.query, "  ", "\r\n");
        let item = suggestions.first().unwrap();
        let mut edited = source.to_owned();
        edited.replace_range(request.range, &item.replacement);
        assert_eq!(edited, "intro\r\n  - [ ] Task\r\n  - [ ] ");
    }

    #[test]
    fn prose_paths_escaped_links_and_alias_editing_do_not_trigger_commands() {
        for source in [
            "plain /table",
            "/usr/bin",
            r"\[[escaped",
            "[[Done]]",
            "[[Note|label",
            "`[[code",
            "[[outer [[nested]",
            "    [[code",
            "\t[[code",
            "    /code",
        ] {
            assert!(request(source, source.len()).is_none(), "{source}");
        }
        assert!(request("🙂", 1).is_none());
        let request = request("before [[Part", "before [[Part".len()).unwrap();
        assert_eq!(request.range, 7..13);
    }

    #[test]
    fn markdown_links_escape_labels_and_destinations_without_breaking_unicode() {
        assert_eq!(
            markdown_link("A [label]", "Notes/café (draft).md#next").unwrap(),
            "[A \\[label\\]](Notes/caf%C3%A9%20%28draft%29.md#next)"
        );
        assert!(markdown_link("label", "\n").is_none());
        assert!(markdown_link("label", "https://example.com/a\nb").is_none());
    }

    #[test]
    fn completion_keeps_working_at_the_end_of_a_long_unicode_paragraph() {
        let source = format!("{} [[Plan", "A café 🙂. ".repeat(500));
        let request = request(&source, source.len()).unwrap();
        assert_eq!(request.query, "Plan");
        assert_eq!(&source[request.range], "[[Plan");
    }
}
