//! Source-preserving updates to local Markdown destinations during a note move.

use crate::notes::NoteId;
use pulldown_cmark::{Event, LinkType, Parser, Tag};
use std::{
    ops::Range,
    path::{Component, Path, PathBuf},
};

pub(crate) fn moved_note_links(
    source: &str,
    note: &NoteId,
    old: &NoteId,
    new: &NoteId,
) -> Vec<(Range<usize>, String)> {
    let parser = Parser::new(source);
    let excluded = super::source::excluded_ranges(source);
    let mut destinations = Vec::new();
    for (_, definition) in parser.reference_definitions().iter() {
        let raw = &source[definition.span.clone()];
        if let Some(colon) = label_end(raw).filter(|end| raw.as_bytes().get(end + 1) == Some(&b':'))
        {
            if let Some(range) = destination_range(raw, colon + 2) {
                destinations.push((
                    range.start + definition.span.start..range.end + definition.span.start,
                    definition.dest.to_string(),
                ));
            }
        }
    }
    for (event, range) in parser.into_offset_iter() {
        if let Event::Start(
            Tag::Link {
                link_type: LinkType::Inline,
                dest_url,
                ..
            }
            | Tag::Image {
                link_type: LinkType::Inline,
                dest_url,
                ..
            },
        ) = event
        {
            let raw = &source[range.clone()];
            if let Some(open) =
                label_end(raw).filter(|end| raw.as_bytes().get(end + 1) == Some(&b'('))
            {
                if let Some(destination) = destination_range(raw, open + 2) {
                    destinations.push((
                        destination.start + range.start..destination.end + range.start,
                        dest_url.to_string(),
                    ));
                }
            }
        }
    }
    let parent = note.as_path().parent().unwrap_or(Path::new(""));
    let new_parent = if note == old {
        new.as_path().parent().unwrap_or(Path::new(""))
    } else {
        parent
    };
    let mut edits = Vec::new();
    for (range, destination) in destinations {
        if excluded
            .iter()
            .any(|r| r.start < range.end && range.start < r.end)
        {
            continue;
        }
        let (path, fragment) = destination
            .split_once('#')
            .map_or((destination.as_str(), ""), |(path, _)| {
                (path, &destination[path.len()..])
            });
        if path.is_empty() {
            continue;
        }
        let Some(target) = resolve(parent, path) else {
            continue;
        };
        let mapped = if target == old.as_path() {
            new.as_path()
        } else {
            target.as_path()
        };
        if target != old.as_path() && parent == new_parent {
            continue;
        }
        let relative = relative_path(new_parent, mapped);
        edits.push((range, format!("{}{fragment}", encode(&relative))));
    }
    edits.sort_by_key(|(range, _)| range.start);
    edits.dedup_by(|a, b| a.0 == b.0);
    edits
}

fn label_end(raw: &str) -> Option<usize> {
    let mut depth = 0;
    let mut i = raw.find('[')?;
    while let Some(&byte) = raw.as_bytes().get(i) {
        match byte {
            b'\\' => {
                i += 2;
                continue;
            }
            b'[' => depth += 1,
            b']' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// Folder/attachment operations have no multi-note rewrite transaction yet.
/// Refuse an operation that would silently invalidate existing destinations.
pub(crate) fn relocation_affects_links(source: &str, note: &NoteId, entry: &Path) -> bool {
    let excluded = super::source::excluded_ranges(source);
    Parser::new(source)
        .into_offset_iter()
        .any(|(event, range)| {
            if excluded
                .iter()
                .any(|r| r.start < range.end && range.start < r.end)
            {
                return false;
            }
            let Event::Start(Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. }) = event
            else {
                return false;
            };
            let path = dest_url.split('#').next().unwrap_or_default();
            if path.is_empty() {
                return false;
            }
            resolve(note.as_path().parent().unwrap_or(Path::new("")), path).is_some_and(|target| {
                target.starts_with(entry) || note.as_path().starts_with(entry)
            })
        })
}

fn destination_range(raw: &str, start: usize) -> Option<Range<usize>> {
    let start = start + raw.get(start..)?.len() - raw.get(start..)?.trim_start().len();
    let bytes = raw.as_bytes();
    if bytes.get(start) == Some(&b'<') {
        let end = raw[start + 1..].find('>')? + start + 1;
        return Some(start + 1..end);
    }
    let mut end = start;
    let mut depth = 0;
    while let Some(&byte) = bytes.get(end) {
        match byte {
            b'\\' => {
                end += 2;
                continue;
            }
            b'(' => depth += 1,
            b')' if depth == 0 => break,
            b')' => depth -= 1,
            byte if byte.is_ascii_whitespace() => break,
            _ => {}
        }
        end += 1;
    }
    (end > start && end <= raw.len()).then_some(start..end)
}

fn resolve(parent: &Path, path: &str) -> Option<PathBuf> {
    let mut decoded = Vec::new();
    let bytes = path.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            decoded.push(
                u8::from_str_radix(std::str::from_utf8(bytes.get(i + 1..i + 3)?).ok()?, 16).ok()?,
            );
            i += 3;
        } else {
            decoded.push(bytes[i]);
            i += 1;
        }
    }
    let decoded = String::from_utf8(decoded).ok()?.replace('\\', "/");
    if decoded.starts_with('/') || decoded.contains([':', '\0']) {
        return None;
    }
    let mut result = parent.to_path_buf();
    for component in Path::new(&decoded).components() {
        match component {
            Component::Normal(part) => result.push(part),
            Component::CurDir => {}
            Component::ParentDir => {
                if !result.pop() {
                    return None;
                }
            }
            _ => return None,
        }
    }
    Some(result)
}

fn relative_path(parent: &Path, target: &Path) -> String {
    let from: Vec<_> = parent.components().collect();
    let to: Vec<_> = target.components().collect();
    let common = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    let mut parts = vec!["..".to_owned(); from.len() - common];
    parts.extend(
        to[common..]
            .iter()
            .map(|part| part.as_os_str().to_string_lossy().into_owned()),
    );
    parts.join("/")
}

fn encode(path: &str) -> String {
    let mut encoded = String::new();
    for ch in path.chars() {
        if ch.is_ascii()
            && (ch.is_ascii_whitespace()
                || matches!(
                    ch,
                    '%' | '&' | '#' | '(' | ')' | '<' | '>' | '[' | ']' | '"' | '\''
                ))
        {
            encoded.push_str(&format!("%{:02X}", ch as u8));
        } else {
            encoded.push(ch);
        }
    }
    encoded
}

pub(crate) fn decode_destination(target: &str) -> Option<String> {
    let mut bytes = Vec::new();
    let raw = target.as_bytes();
    let mut index = 0;
    while index < raw.len() {
        if raw[index] == b'%' {
            let hex = std::str::from_utf8(raw.get(index + 1..index + 3)?).ok()?;
            bytes.push(u8::from_str_radix(hex, 16).ok()?);
            index += 3;
        } else {
            bytes.push(raw[index]);
            index += 1;
        }
    }
    String::from_utf8(bytes).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rewrite(source: &str, note: &str) -> String {
        let mut text = source.to_owned();
        for (range, replacement) in moved_note_links(
            source,
            &NoteId::parse(note).unwrap(),
            &NoteId::parse("A/Old.md").unwrap(),
            &NoteId::parse("B/New.md").unwrap(),
        )
        .into_iter()
        .rev()
        {
            text.replace_range(range, &replacement);
        }
        text
    }
    #[test]
    fn incoming_links_and_reference_definitions_keep_labels_titles_and_fragments() {
        assert_eq!(
            rewrite(
                "[old](A/Old.md#Heading \"title\")\n\n[ref]: <A/Old.md> 'title'\n[read][ref]",
                "Source.md"
            ),
            "[old](B/New.md#Heading \"title\")\n\n[ref]: <B/New.md> 'title'\n[read][ref]"
        );
    }
    #[test]
    fn moving_rebases_images_and_links_without_rewriting_code_or_remote_links() {
        let source = "![image](pic%20one.png) [self](Old.md#h) [web](https://example.test)\n\n`[old](Old.md)`\n\n    [code](Old.md)";
        assert_eq!(
            rewrite(source, "A/Old.md"),
            "![image](../A/pic%20one.png) [self](New.md#h) [web](https://example.test)\n\n`[old](Old.md)`\n\n    [code](Old.md)"
        );
    }

    #[test]
    fn title_text_cannot_be_mistaken_for_the_destination() {
        assert_eq!(
            rewrite("[old](A/Old.md \"title ](unchanged\")", "Source.md"),
            "[old](B/New.md \"title ](unchanged\")"
        );
    }
}
