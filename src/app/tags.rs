//! Tag extraction and grouping for the sidebar Tags view.
//!
//! Scans all workspace notes for `#tag` patterns and groups notes by tag.

use std::collections::BTreeMap;

use crate::notes::NoteId;

/// Extract tags from markdown text.
///
/// A tag is a `#` followed by one or more word characters (letters, digits,
/// underscore, hyphen). Trailing punctuation is stripped.
pub fn extract_tags(text: &str) -> Vec<String> {
    let mut tags = Vec::new();
    for word in text.split_whitespace() {
        let Some(rest) = word.strip_prefix('#') else {
            continue;
        };
        if rest.is_empty() {
            continue;
        }
        let tag: String = rest
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '-')
            .collect();
        if !tag.is_empty() && !tags.contains(&tag) {
            tags.push(tag);
        }
    }
    tags
}

/// Group notes by tag. Returns a map from tag name to the note IDs that
/// contain it, sorted by tag name.
pub fn group_notes_by_tag(notes: &[(NoteId, String)]) -> BTreeMap<String, Vec<NoteId>> {
    let mut map: BTreeMap<String, Vec<NoteId>> = BTreeMap::new();
    for (note, text) in notes {
        for tag in extract_tags(text) {
            map.entry(tag).or_default().push(note.clone());
        }
    }
    map
}
