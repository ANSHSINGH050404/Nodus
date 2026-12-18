//! Read-only analysis of note links and local file references in a vault.

use crate::backlinks::{LinkIndex, LinkResolution, UnresolvedLink};
use crate::markdown::extract_wikilinks;
use crate::notes::NoteId;
use pulldown_cmark::{Event, Parser, Tag};
use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};

#[derive(Clone, Debug, Default)]
pub struct VaultHealthReport {
    pub orphans: Vec<NoteId>,
    pub unresolved_links: Vec<UnresolvedLink>,
    pub missing_attachments: Vec<MissingAttachment>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissingAttachment {
    pub source: NoteId,
    pub target: String,
    /// Zero-based line number, matching the WikiLink index convention.
    pub line: usize,
}

/// Analyze note connectivity and missing local images/embedded non-note files.
///
/// Markdown image destinations and `![[...]]` embeds are checked. WikiLink
/// embeds ending in `.md` or `.markdown` are treated as notes and left to the
/// link index. External URLs, data URLs, and anchor-only destinations are
/// ignored. Paths are tried relative to the source note, then relative to root.
pub fn analyze_vault(
    root: &Path,
    notes: &[(NoteId, String)],
    links: &LinkIndex,
) -> VaultHealthReport {
    let mut report = VaultHealthReport::default();
    let known_notes: HashSet<&NoteId> = notes.iter().map(|(note, _)| note).collect();

    for note in known_notes.iter().copied() {
        if links
            .outgoing(note)
            .iter()
            .all(|link| !link.resolution.is_resolved())
            && links.backlinks(note).is_empty()
        {
            report.orphans.push(note.clone());
        }
    }
    report.orphans.sort();
    report.unresolved_links = links.unresolved().into_iter().cloned().collect();

    for (source, text) in notes {
        let parser = Parser::new(text).into_offset_iter();
        for (event, range) in parser {
            if let Event::Start(Tag::Image { dest_url, .. }) = event {
                if let Some(target) = dest_url.to_string().into_local_target() {
                    if !target_exists(root, source, &target) {
                        report.missing_attachments.push(MissingAttachment {
                            source: source.clone(),
                            target,
                            line: text[..range.start].bytes().filter(|b| *b == b'\n').count(),
                        });
                    }
                }
            }
        }

        for embed in extract_wikilinks(text)
            .into_iter()
            .filter(|link| link.embed)
        {
            // Markdown-target and NoteIndex-resolved embeds are note links,
            // not attachments. Extensionless note embeds are resolved by stem
            // or frontmatter alias, so check the link index as well.
            let path = embed.target.split('#').next().unwrap_or(&embed.target);
            let markdown_target = path.to_ascii_lowercase().ends_with(".md")
                || path.to_ascii_lowercase().ends_with(".markdown");
            let resolved_note = !crate::workspace::is_image_path(Path::new(path))
                && !matches!(links.resolve(&embed.target), LinkResolution::Missing);
            if markdown_target || resolved_note {
                continue;
            }
            if let Some(target) = path.to_string().into_local_target() {
                if !target_exists(root, source, &target) {
                    report.missing_attachments.push(MissingAttachment {
                        source: source.clone(),
                        target,
                        line: embed.line,
                    });
                }
            }
        }
    }

    report.missing_attachments.sort_by(|a, b| {
        a.source
            .cmp(&b.source)
            .then(a.line.cmp(&b.line))
            .then(a.target.cmp(&b.target))
    });
    report
}

trait LocalTarget {
    fn into_local_target(self) -> Option<String>;
}

impl LocalTarget for String {
    fn into_local_target(self) -> Option<String> {
        let value = self.trim();
        if value.is_empty()
            || value.starts_with('#')
            || value.starts_with('/')
            || value.starts_with('\\')
            || value.starts_with("//")
            || value.contains(':')
        {
            return None;
        }
        // Markdown destinations can include a fragment or query. Neither is
        // part of the filesystem path.
        let path = value.split(['#', '?']).next().unwrap_or("").trim();
        (!path.is_empty()).then(|| path.replace('\\', "/"))
    }
}

fn target_exists(root: &Path, source: &NoteId, target: &str) -> bool {
    let Some(decoded) = crate::markdown::paths::decode_destination(target) else {
        return false;
    };
    if decoded.contains([':', '\0']) || decoded.starts_with(['/', '\\']) {
        return false;
    }
    let decoded = decoded.replace('\\', "/");
    let target_path = Path::new(&decoded);
    if target_path.is_absolute() {
        return false;
    }
    let mut candidates = Vec::with_capacity(2);
    if let Some(parent) = source.as_path().parent() {
        candidates.push(parent.join(target_path));
    }
    candidates.push(PathBuf::from(target_path));

    for relative in candidates {
        let Some(relative) = normalize_inside(relative) else {
            continue;
        };
        let full = root.join(relative);
        if !full.is_file() {
            continue;
        }
        // If the path exists, canonicalization also prevents following a
        // symlink outside the vault.
        let Ok(root_real) = root.canonicalize() else {
            continue;
        };
        let Ok(file_real) = full.canonicalize() else {
            continue;
        };
        if file_real.starts_with(root_real) {
            return true;
        }
    }
    false
}

fn normalize_inside(path: PathBuf) -> Option<PathBuf> {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::Normal(part) => normalized.push(part),
            Component::ParentDir => {
                if !normalized.pop() {
                    return None;
                }
            }
            Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    (!normalized.as_os_str().is_empty()).then_some(normalized)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(path: &str) -> NoteId {
        NoteId::parse(path).unwrap()
    }

    #[test]
    fn reports_orphans_missing_local_attachments_and_unresolved_links() {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("Notes")).unwrap();
        std::fs::write(root.path().join("Notes/ok.png"), b"image").unwrap();
        let notes = vec![
            (note("Notes/A.md"), "See [[Missing]].\n![good](ok.png) ![bad](missing.png) https://example.com/image.png".to_owned()),
            (note("Unused.md"), "No links here.".to_owned()),
        ];
        let links = LinkIndex::build(notes.clone());
        let report = analyze_vault(root.path(), &notes, &links);

        assert_eq!(report.unresolved_links.len(), 1);
        assert!(report.orphans.contains(&note("Unused.md")));
        assert_eq!(report.missing_attachments.len(), 1);
        assert_eq!(report.missing_attachments[0].source, note("Notes/A.md"));
        assert_eq!(report.missing_attachments[0].target, "missing.png");
    }

    #[test]
    fn rejects_attachment_paths_that_escape_the_vault() {
        let root = tempfile::tempdir().unwrap();
        let outside = tempfile::NamedTempFile::new().unwrap();
        let target = format!(
            "../{}",
            outside.path().file_name().unwrap().to_string_lossy()
        );
        let source = format!("![escape]({target})");
        let notes = vec![(note("A.md"), source)];
        let links = LinkIndex::build(notes.clone());
        let report = analyze_vault(root.path(), &notes, &links);
        assert_eq!(report.missing_attachments.len(), 1);
    }

    #[test]
    fn note_embeds_are_resolved_by_index_not_reported_as_missing_attachments() {
        let root = tempfile::tempdir().unwrap();
        let notes = vec![
            (note("Guide.md"), "# Guide\nBody".to_owned()),
            (note("One/Plan.md"), "one".to_owned()),
            (note("Two/Plan.md"), "two".to_owned()),
            (
                note("Index.md"),
                "![[Guide]]\n![[Guide#Section]]\n![[Plan]]\n![[missing.png]]\n".to_owned(),
            ),
        ];
        let links = LinkIndex::build(notes.clone());
        let report = analyze_vault(root.path(), &notes, &links);

        assert_eq!(report.missing_attachments.len(), 1);
        assert_eq!(report.missing_attachments[0].source, note("Index.md"));
        assert_eq!(report.missing_attachments[0].target, "missing.png");
        assert_eq!(links.backlinks(&note("Guide.md")).len(), 2);
        assert!(report.unresolved_links.iter().any(|link| {
            link.source == note("Index.md") && link.target == "Plan" && link.ambiguous
        }));
    }
}
