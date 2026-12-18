//! Pure parsing and projection helpers for Markdown project views.
//!
//! Frontmatter support is intentionally a small YAML-like subset, not a full
//! YAML parser. Only top-level `key: value` pairs, inline scalar lists, and
//! indented `- item` lists are recognized. Nested mappings, quoted YAML escape
//! processing, YAML anchor/alias references, block scalars, and malformed lines
//! are ignored. The projection leaves source untouched. The conservative
//! property editor changes only supported targeted entries and preserves
//! unrelated source bytes.

use crate::notes::NoteId;
use std::cmp::Ordering;
use std::collections::BTreeMap;

/// A supported frontmatter property value.
#[derive(Clone, Debug, PartialEq)]
pub enum PropertyValue {
    Text(String),
    Number(f64),
    Bool(bool),
    List(Vec<PropertyValue>),
}

/// A note and its parsed properties, suitable for a project view row.
#[derive(Clone, Debug, PartialEq)]
pub struct ProjectRow {
    pub note: NoteId,
    pub properties: BTreeMap<String, PropertyValue>,
}

/// A saved or transient project view definition.
#[derive(Clone, Debug, PartialEq)]
pub struct ProjectView {
    pub group_by: String,
    pub filter: Option<(String, PropertyValue)>,
    pub sort_by: Option<String>,
}

/// Rows grouped under the display value of the selected property.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProjectBoard {
    pub columns: BTreeMap<String, Vec<ProjectRow>>,
}

/// Parse the supported top-level property subset from a frontmatter block.
///
/// The opening `---` must be the first line (a UTF-8 BOM is tolerated), and a
/// later line containing only `---` closes the block. If either delimiter is
/// absent, no properties are returned. Duplicate keys use the last valid
/// value. Unsupported or malformed entries are skipped without affecting the
/// original text.
pub fn parse_properties(markdown: &str) -> BTreeMap<String, PropertyValue> {
    let mut lines = markdown.lines();
    let Some(first) = lines.next() else {
        return BTreeMap::new();
    };
    if first.trim_start_matches('\u{feff}').trim() != "---" {
        return BTreeMap::new();
    }

    let mut body = Vec::new();
    let mut closed = false;
    for line in lines {
        if line.trim_end() == "---" {
            closed = true;
            break;
        }
        body.push(line);
    }
    if !closed {
        return BTreeMap::new();
    }

    let mut properties = BTreeMap::new();
    let mut active_list: Option<String> = None;
    for line in body {
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }

        let indent = line.len() - line.trim_start_matches([' ', '\t']).len();
        let trimmed = line.trim();
        if indent > 0 {
            if let Some(key) = active_list.as_ref() {
                if let Some(item) = trimmed.strip_prefix("-") {
                    let item = item.trim_start();
                    if let Some(value) = parse_scalar(item) {
                        if let Some(PropertyValue::List(values)) = properties.get_mut(key) {
                            values.push(value);
                        }
                        continue;
                    }
                }
            }
            // An indented non-list line terminates the current list. It is
            // treated as unsupported nested YAML and skipped.
            active_list = None;
            continue;
        }

        active_list = None;
        let Some((raw_key, raw_value)) = line.split_once(':') else {
            continue;
        };
        let key = raw_key.trim();
        if !valid_key(key) {
            continue;
        }
        let value = raw_value.trim();
        if value.is_empty() {
            properties.insert(key.to_owned(), PropertyValue::List(Vec::new()));
            active_list = Some(key.to_owned());
        } else if let Some(items) = parse_inline_list(value) {
            properties.insert(key.to_owned(), PropertyValue::List(items));
        } else if let Some(value) = parse_scalar(value) {
            properties.insert(key.to_owned(), value);
        }
    }
    properties
}

/// Build a grouped board, filtering by exact property value and sorting each
/// column by title or by a selected property.
pub fn build_board(notes: &[(NoteId, String)], view: &ProjectView) -> ProjectBoard {
    let mut columns: BTreeMap<String, Vec<ProjectRow>> = BTreeMap::new();

    for (note, markdown) in notes {
        let properties = parse_properties(markdown);
        if let Some((filter_key, filter_value)) = &view.filter {
            if properties.get(filter_key) != Some(filter_value) {
                continue;
            }
        }

        let group = properties
            .get(&view.group_by)
            .map(display_value)
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| "No status".to_owned());
        columns.entry(group).or_default().push(ProjectRow {
            note: note.clone(),
            properties,
        });
    }

    if let Some(sort_by) = view.sort_by.as_deref() {
        for rows in columns.values_mut() {
            rows.sort_by(|left, right| {
                let title_order = || {
                    left.note
                        .title()
                        .to_lowercase()
                        .cmp(&right.note.title().to_lowercase())
                };
                if sort_by == "title" {
                    title_order()
                } else {
                    match (left.properties.get(sort_by), right.properties.get(sort_by)) {
                        (Some(left), Some(right)) => {
                            compare_values(left, right).then_with(title_order)
                        }
                        (Some(_), None) => Ordering::Less,
                        (None, Some(_)) => Ordering::Greater,
                        (None, None) => title_order(),
                    }
                }
            });
        }
    }

    ProjectBoard { columns }
}

fn valid_key(key: &str) -> bool {
    !key.is_empty()
        && key
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
}

fn parse_inline_list(value: &str) -> Option<Vec<PropertyValue>> {
    if !value.starts_with('[') || !value.ends_with(']') {
        return None;
    }
    let inner = &value[1..value.len() - 1];
    if inner.trim().is_empty() {
        return Some(Vec::new());
    }
    let items = split_list_items(inner)?;
    items.into_iter().map(parse_scalar).collect()
}

fn split_list_items(input: &str) -> Option<Vec<&str>> {
    let mut items = Vec::new();
    let mut start = 0;
    let mut quote = None;
    let mut escaped = false;
    for (index, ch) in input.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match (quote, ch) {
            (Some('\"'), '\\') => escaped = true,
            (Some(q), c) if c == q => quote = None,
            (None, '\"' | '\'') => quote = Some(ch),
            (None, ',') => {
                let item = input[start..index].trim();
                if item.is_empty() {
                    return None;
                }
                items.push(item);
                start = index + ch.len_utf8();
            }
            _ => {}
        }
    }
    if quote.is_some() || escaped {
        return None;
    }
    let last = input[start..].trim();
    if last.is_empty() {
        return None;
    }
    items.push(last);
    Some(items)
}

fn parse_scalar(raw: &str) -> Option<PropertyValue> {
    let raw = raw.trim();
    if raw.is_empty() || raw.starts_with(['&', '*', '!', '|', '>']) {
        return None;
    }
    if raw.starts_with('[') || raw.ends_with(']') || raw.starts_with('{') || raw.ends_with('}') {
        return None;
    }

    if raw.starts_with('\"') || raw.starts_with('\'') {
        let quote = raw.chars().next()?;
        if raw.chars().last()? != quote || raw.len() < 2 {
            return None;
        }
        let content = &raw[quote.len_utf8()..raw.len() - quote.len_utf8()];
        // Do not claim to implement YAML escapes. Accept quoted values only
        // when the same quote does not occur inside the contents.
        if content.contains(quote) {
            return None;
        }
        return Some(PropertyValue::Text(content.to_owned()));
    }

    match raw {
        "true" | "True" | "TRUE" => return Some(PropertyValue::Bool(true)),
        "false" | "False" | "FALSE" => return Some(PropertyValue::Bool(false)),
        "null" | "Null" | "NULL" | "~" => return None,
        _ => {}
    }
    if let Ok(number) = raw.parse::<f64>() {
        if number.is_finite() {
            return Some(PropertyValue::Number(number));
        }
        return None;
    }
    if raw.contains(':') && !raw.contains(' ') {
        // Timestamp-like and mapping-like plain scalars are intentionally
        // excluded from this subset.
        return None;
    }
    Some(PropertyValue::Text(raw.to_owned()))
}

fn display_value(value: &PropertyValue) -> String {
    match value {
        PropertyValue::Text(text) => text.clone(),
        PropertyValue::Number(number) => number.to_string(),
        PropertyValue::Bool(value) => value.to_string(),
        PropertyValue::List(values) => values
            .iter()
            .map(display_value)
            .collect::<Vec<_>>()
            .join(", "),
    }
}

fn compare_values(left: &PropertyValue, right: &PropertyValue) -> Ordering {
    match (left, right) {
        (PropertyValue::Number(left), PropertyValue::Number(right)) => left.total_cmp(right),
        (PropertyValue::Bool(left), PropertyValue::Bool(right)) => left.cmp(right),
        _ => display_value(left)
            .to_lowercase()
            .cmp(&display_value(right).to_lowercase()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(path: &str) -> NoteId {
        NoteId::parse(path).unwrap()
    }

    #[test]
    fn parses_frontmatter_scalars_and_lists_without_touching_markdown() {
        let source =
            "---\nstatus: active\npriority: 2\nready: true\ntags: [rust, notes]\n---\n# Body\n";
        let properties = parse_properties(source);
        assert_eq!(properties["status"], PropertyValue::Text("active".into()));
        assert_eq!(properties["priority"], PropertyValue::Number(2.0));
        assert_eq!(properties["ready"], PropertyValue::Bool(true));
        assert_eq!(
            properties["tags"],
            PropertyValue::List(vec![
                PropertyValue::Text("rust".into()),
                PropertyValue::Text("notes".into())
            ])
        );
        assert!(parse_properties("# no frontmatter").is_empty());
    }

    #[test]
    fn groups_filters_and_sorts_by_property() {
        let notes = vec![
            (
                note("Zeta.md"),
                "---\nstatus: active\npriority: 3\n---\n".into(),
            ),
            (
                note("Alpha.md"),
                "---\nstatus: active\npriority: 1\n---\n".into(),
            ),
            (
                note("Later.md"),
                "---\nstatus: done\npriority: 2\n---\n".into(),
            ),
        ];
        let board = build_board(
            &notes,
            &ProjectView {
                group_by: "status".into(),
                filter: Some(("status".into(), PropertyValue::Text("active".into()))),
                sort_by: Some("priority".into()),
            },
        );
        let active = &board.columns["active"];
        assert_eq!(
            active
                .iter()
                .map(|row| row.note.title())
                .collect::<Vec<_>>(),
            vec!["Alpha", "Zeta"]
        );
        assert!(!board.columns.contains_key("done"));
    }
}

/// A conservative source edit for one top-level property. Unrelated YAML and
/// Markdown remain byte-for-byte unchanged; unsupported target values are refused.
pub fn edit_property(
    markdown: &str,
    expected_revision: &[u8; 32],
    key: &str,
    value: Option<&str>,
) -> anyhow::Result<String> {
    use anyhow::{bail, ensure};
    use sha2::{Digest, Sha256};
    ensure!(
        <[u8; 32]>::from(Sha256::digest(markdown.as_bytes())) == *expected_revision,
        "This note changed. Reload properties before editing"
    );
    ensure!(
        valid_key(key) && !key.contains(['\r', '\n']),
        "Use a simple property name"
    );
    if let Some(value) = value {
        ensure!(
            !value.contains(['\r', '\n']) && valid_edit_value(value),
            "Use text, a number, true/false, or a simple [list]"
        );
    }
    let bom = if markdown.starts_with('\u{feff}') {
        3
    } else {
        0
    };
    let source = &markdown[bom..];
    let newline = if source.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let lines: Vec<_> = source.split_inclusive('\n').collect();
    if lines.first().is_none_or(|line| line.trim() != "---") {
        let Some(value) = value else {
            return Ok(markdown.into());
        };
        return Ok(format!(
            "{}---{newline}{key}: {value}{newline}---{newline}{source}",
            &markdown[..bom]
        ));
    }
    let close = lines
        .iter()
        .skip(1)
        .position(|line| line.trim_end() == "---")
        .map(|i| i + 1)
        .ok_or_else(|| anyhow::anyhow!("Frontmatter is not closed; fix it in Source mode"))?;
    let mut offset = lines[0].len() + bom;
    let mut target = None;
    for index in 1..close {
        let line = lines[index];
        let raw = line.trim_end_matches(['\r', '\n']);
        if !raw.starts_with([' ', '\t'])
            && raw
                .split_once(':')
                .is_some_and(|(found, _)| found.trim() == key)
        {
            ensure!(
                target.is_none(),
                "Duplicate property names must be resolved in Source mode"
            );
            let raw_value = raw.split_once(':').unwrap().1.trim();
            let mut end = offset + line.len();
            let mut combined = String::from(line);
            for next in lines.iter().take(close).skip(index + 1) {
                if next.starts_with([' ', '\t']) || next.starts_with("- ") {
                    combined.push_str(next);
                    end += next.len();
                } else {
                    break;
                }
            }
            ensure!(
                raw_value.is_empty() || valid_edit_value(raw_value),
                "This property's YAML syntax is not supported; edit it in Source mode"
            );
            if raw_value.is_empty() {
                for nested in combined.lines().skip(1) {
                    ensure!(
                        nested.trim().starts_with("- ")
                            && valid_edit_value(nested.trim().trim_start_matches('-').trim()),
                        "Nested or complex properties must be edited in Source mode"
                    );
                }
            } else {
                ensure!(
                    combined.lines().count() == 1,
                    "Complex property values must be edited in Source mode"
                );
            }
            let mut peek = index + 1;
            while peek < close
                && (lines[peek].starts_with([' ', '\t']) || lines[peek].starts_with("- "))
            {
                peek += 1;
            }
            while peek < close
                && (lines[peek].trim().is_empty() || lines[peek].trim_start().starts_with('#'))
            {
                peek += 1;
            }
            ensure!(
                peek >= close
                    || (!lines[peek].starts_with([' ', '\t']) && !lines[peek].starts_with("- ")),
                "This property's list continues after a blank line or comment; edit it in Source mode"
            );
            target = Some(offset..end);
        }
        offset += line.len();
    }
    let mut updated = markdown.to_owned();
    if let Some(range) = target {
        let replacement = value
            .map(|value| format!("{key}: {value}{newline}"))
            .unwrap_or_default();
        updated.replace_range(range, &replacement);
    } else if let Some(value) = value {
        updated.insert_str(offset, &format!("{key}: {value}{newline}"));
    } else {
        bail!("This property does not exist");
    }
    Ok(updated)
}
fn valid_edit_value(value: &str) -> bool {
    let value = value.trim();
    if value.is_empty()
        || value.contains('#')
        || value.contains(['&', '*', '!', '|', '>', '{', '}'])
    {
        return false;
    }
    if let Some(values) = parse_inline_list(value) {
        return values.iter().all(|v| !matches!(v, PropertyValue::List(_)));
    }
    if value.contains(':') || value.contains("\\") {
        return false;
    }
    parse_scalar(value).is_some()
}

#[cfg(test)]
mod edit_tests {
    use super::*;
    use sha2::{Digest, Sha256};
    fn revision(source: &str) -> [u8; 32] {
        Sha256::digest(source.as_bytes()).into()
    }
    #[test]
    fn preserves_unrelated_yaml_comments_and_markdown() {
        let source = "\u{feff}---\r\n# comment\r\nstatus: todo\r\ncomplex:\r\n  nested: keep\r\n---\r\n# Body\r\n";
        let edited = edit_property(source, &revision(source), "status", Some("done")).unwrap();
        assert_eq!(edited, source.replace("status: todo", "status: done"));
        assert!(edit_property(source, &revision(source), "complex", Some("value")).is_err());
        assert!(edit_property(&edited, &revision(source), "status", Some("later")).is_err());
        let duplicate = "---\nstatus: one\nstatus: two\n---\nBody";
        assert!(edit_property(duplicate, &revision(duplicate), "status", Some("three")).is_err());
    }
    #[test]
    fn adds_updates_and_removes_supported_lists() {
        let source = "# Text\n";
        let added =
            edit_property(source, &revision(source), "tags", Some("[work, personal]")).unwrap();
        assert_eq!(
            parse_properties(&added)["tags"],
            PropertyValue::List(vec![
                PropertyValue::Text("work".into()),
                PropertyValue::Text("personal".into())
            ])
        );
        let removed = edit_property(&added, &revision(&added), "tags", None).unwrap();
        assert!(removed.ends_with(source));
        assert!(!removed.contains("tags:"));
        assert!(edit_property(source, &revision(source), "bad\nkey", Some("x")).is_err());
    }
    #[test]
    fn refuses_lists_continuing_after_blank_or_comment_lines() {
        let fixtures = [
            "---\nstatus:\n  - one\n\n  - two\n---\nBody",
            "---\nstatus:\n  - one\n# comment\n  - two\n---\nBody",
            "---\r\nstatus:\r\n  - one\r\n\r\n  - two\r\n---\r\nBody",
        ];
        for fixture in fixtures {
            assert_eq!(
                parse_properties(fixture)["status"],
                PropertyValue::List(vec![
                    PropertyValue::Text("one".into()),
                    PropertyValue::Text("two".into())
                ])
            );
            assert!(edit_property(fixture, &revision(fixture), "status", Some("done")).is_err());
            assert!(edit_property(fixture, &revision(fixture), "status", None).is_err());
        }

        let source = "---\nstatus:\n  - one\n\nother: keep\n---\nBody\n";
        let edited = edit_property(source, &revision(source), "status", Some("done")).unwrap();
        assert_eq!(edited, "---\nstatus: done\n\nother: keep\n---\nBody\n");
    }

    #[test]
    fn trailing_whitespace_delimiters_edit_the_existing_block() {
        let source = "---  \nstatus: open\n---\nBody";
        let edited = edit_property(source, &revision(source), "status", Some("done")).unwrap();
        assert_eq!(edited, "---  \nstatus: done\n---\nBody");

        let source = "---\nstatus: open\n---  \nBody";
        let edited = edit_property(source, &revision(source), "status", Some("done")).unwrap();
        assert_eq!(edited, "---\nstatus: done\n---  \nBody");

        let source = "\u{feff}---\t\r\nstatus: open\r\n--- \r\nBody";
        let edited = edit_property(source, &revision(source), "status", Some("done")).unwrap();
        assert_eq!(edited, "\u{feff}---\t\r\nstatus: done\r\n--- \r\nBody");
        assert_eq!(
            parse_properties(&edited)["status"],
            PropertyValue::Text("done".into())
        );
        assert_eq!(edited.matches("status:").count(), 1);
    }

    #[test]
    fn unrelated_property_edits_preserve_alias_text_verbatim() {
        let source = "\u{feff}---\r\n# Keep alias quoting and comments\r\ntitle: 🦀\r\nstatus: draft\r\naliases:\r\n  - \"Café\"\r\n  - Legacy Name\r\ncomplex:\r\n  nested: keep\r\n---\r\nBody [[Legacy Name]]\r\n";
        let edited = edit_property(source, &revision(source), "status", Some("done")).unwrap();
        assert_eq!(edited, source.replace("status: draft", "status: done"));
        let properties = parse_properties(&edited);
        assert_eq!(
            properties["aliases"],
            PropertyValue::List(vec![
                PropertyValue::Text("Café".into()),
                PropertyValue::Text("Legacy Name".into()),
            ])
        );
        assert_eq!(properties["status"], PropertyValue::Text("done".into()));
        assert_eq!(properties["complex"], PropertyValue::List(Vec::new()));
        assert!(edited.contains("aliases:\r\n  - \"Café\"\r\n  - Legacy Name\r\n"));
    }
}
