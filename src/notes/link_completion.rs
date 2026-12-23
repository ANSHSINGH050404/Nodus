//! Workspace-aware WikiLink suggestions, prepared without UI dependencies.
use super::writing::{Request, Suggestion, SuggestionAction};
use crate::{backlinks::LinkResolution, index::NoteIndex, notes::NoteId};

pub fn target(note: &NoteId) -> String {
    let path = note.to_string();
    path.strip_suffix(".md")
        .or_else(|| path.strip_suffix(".markdown"))
        .unwrap_or(&path)
        .to_owned()
}

/// Keep the extension when two notes in the same folder share a stem.
pub fn resolved_target(index: &NoteIndex, note: &NoteId) -> String {
    let short = target(note);
    if matches!(index.resolve(&short),LinkResolution::Note(found) if found == *note) {
        short
    } else {
        note.to_string()
    }
}

pub fn suggestions(
    index: &NoteIndex,
    current: &NoteId,
    request: &Request,
    live_heading_source: Option<&str>,
) -> Vec<Suggestion> {
    if let Some((name, query)) = request.query.split_once('#') {
        let note = if name.is_empty() {
            current.clone()
        } else {
            match index.resolve(name) {
                LinkResolution::Note(note) => note,
                _ => return Vec::new(),
            }
        };
        let Some(source) = live_heading_source.or_else(|| index.links().source(&note)) else {
            return Vec::new();
        };
        return crate::markdown::outline::headings(source)
            .into_iter()
            .filter(|heading| heading.matches(query))
            .take(20)
            .map(|heading| Suggestion {
                label: heading.title,
                detail: format!("{note} · #{}", heading.anchor),
                replacement: format!(
                    "[[{}#{}{}]]",
                    resolved_target(index, &note),
                    heading.anchor,
                    request.alias
                ),
                action: SuggestionAction::Insert,
                cursor: None,
            })
            .collect();
    }
    let query = request.query.to_lowercase();
    let resolved = index.resolve(&request.query);
    let mut matches: Vec<_> = index
        .note_texts()
        .iter()
        .filter_map(|(note, _)| {
            let path = target(note);
            if path.contains(['#', '|', '[', ']']) {
                return None;
            }
            let title = note.title().to_lowercase();
            let score = if title == query {
                0
            } else if title.starts_with(&query) {
                1
            } else if title.contains(&query) {
                2
            } else if path.to_lowercase().contains(&query) {
                3
            } else if matches!(&resolved, LinkResolution::Note(found) if found == note)
                || matches!(&resolved, LinkResolution::Ambiguous(found) if found.contains(note))
            {
                2
            } else {
                return None;
            };
            Some((score, path, note))
        })
        .collect();
    matches.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    let mut result: Vec<_> = matches
        .into_iter()
        .take(20)
        .map(|(_, _, note)| Suggestion {
            label: note.title(),
            detail: note.to_string(),
            replacement: format!("[[{}{}]]", resolved_target(index, note), request.alias),
            action: SuggestionAction::Insert,
            cursor: None,
        })
        .collect();
    if matches!(resolved, LinkResolution::Missing) && new_destination(&request.query).is_some() {
        result.push(Suggestion {
            label: format!("Create note “{}”", request.query.trim()),
            detail: "Create a Markdown note and insert its link".into(),
            replacement: String::new(),
            action: SuggestionAction::CreateNote(request.query.trim().into()),
            cursor: None,
        });
    }
    result
}

pub fn valid_new_title(title: &str) -> bool {
    let title = title.trim();
    !title.is_empty()
        && !title.starts_with('.')
        && !title.contains(['#', '[', ']', '|'])
        && super::note_file_name(title).is_some()
}

/// Creation may name an existing workspace folder, while rejecting hidden or
/// excluded destinations and every path that could escape the workspace.
pub fn new_destination(target: &str) -> Option<(std::path::PathBuf, String)> {
    if target.contains(['#', '[', ']', '|']) {
        return None;
    }
    let note = NoteId::parse(target.trim())?;
    let name = note.file_name();
    let lower = name.to_ascii_lowercase();
    let title = if lower.ends_with(".markdown") {
        &name[..name.len() - 9]
    } else if lower.ends_with(".md") {
        &name[..name.len() - 3]
    } else {
        &name
    };
    if !valid_new_title(title) {
        return None;
    }
    let parent = note.parent().unwrap_or_default();
    if parent.components().any(|part| {
        !part
            .as_os_str()
            .to_str()
            .is_some_and(super::is_safe_file_name)
    }) {
        return None;
    }
    let path = parent.join(super::note_file_name(title)?);
    crate::workspace::ensure_visible_destination(&path).ok()?;
    (parent.components().count() <= 64).then(|| (parent, title.into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_with_different_markdown_extensions_in_the_same_folder_remain_distinct() {
        let a = NoteId::parse("Projects/Plan.md").unwrap();
        let b = NoteId::parse("Projects/Plan.markdown").unwrap();
        let index = NoteIndex::build([(a.clone(), String::new()), (b.clone(), String::new())]);
        assert_eq!(resolved_target(&index, &a), "Projects/Plan.md");
        assert_eq!(resolved_target(&index, &b), "Projects/Plan.markdown");
        assert_eq!(
            index.resolve(&resolved_target(&index, &a)),
            LinkResolution::Note(a)
        );
        assert_eq!(
            index.resolve(&resolved_target(&index, &b)),
            LinkResolution::Note(b)
        );
    }

    #[test]
    fn duplicate_titles_insert_unambiguous_paths_and_aliases_resolve() {
        let current = NoteId::parse("Start.md").unwrap();
        let index = NoteIndex::build([
            (
                NoteId::parse("Projects/Plan.md").unwrap(),
                "---\naliases: [Roadmap]\n---\n# Summary\n".into(),
            ),
            (
                NoteId::parse("Archive/Plan.md").unwrap(),
                "# Older\n".into(),
            ),
        ]);
        let request = super::super::writing::request("[[Plan", 6).unwrap();
        let found = suggestions(&index, &current, &request, None);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].replacement, "[[Archive/Plan]]");
        assert_eq!(found[1].replacement, "[[Projects/Plan]]");
        let request = super::super::writing::request("[[Roadmap", 9).unwrap();
        assert_eq!(
            suggestions(&index, &current, &request, None)[0].replacement,
            "[[Projects/Plan]]"
        );
    }

    #[test]
    fn headings_use_current_editor_text_and_stable_fragments() {
        let note = NoteId::parse("Projects/Plan.md").unwrap();
        let index = NoteIndex::build([(note.clone(), "# Saved\n".into())]);
        let request = super::super::writing::request("[[Projects/Plan#sum", 18).unwrap();
        let found = suggestions(&index, &note, &request, Some("# Summary\n\n# Summary\n"));
        assert_eq!(
            found
                .iter()
                .map(|s| s.replacement.as_str())
                .collect::<Vec<_>>(),
            vec!["[[Projects/Plan#summary]]", "[[Projects/Plan#summary-1]]"]
        );
        assert!(!valid_new_title("../outside"));
        assert!(!valid_new_title(".hidden"));
        assert!(!valid_new_title("Note#Heading"));
        assert!(!valid_new_title("CON"));
        assert_eq!(
            new_destination("Projects/New.md"),
            Some((std::path::PathBuf::from("Projects"), "New".into()))
        );
        assert!(new_destination("../outside").is_none());
        assert!(new_destination("node_modules/New").is_none());
        assert!(new_destination("folder/C:bad/New").is_none());
        assert!(new_destination("folder#bad/New").is_none());
    }
}
