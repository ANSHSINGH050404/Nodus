//! Previewed note renaming with guarded WikiLink updates.

use anyhow::{Context, Result, bail, ensure};
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

use crate::{
    backlinks::{LinkIndex, LinkResolution},
    history::HistoryStore,
    markdown::extract_wikilinks,
    notes::{NoteId, note_file_name},
    workspace::{atomic_write_if_unchanged, content_revision, safe_join},
};

#[derive(Clone, Debug)]
pub struct RenameEdit {
    pub note: NoteId,
    pub original: String,
    pub updated: String,
    pub links: usize,
}

#[derive(Clone, Debug)]
pub struct RenamePlan {
    pub old: NoteId,
    pub new: NoteId,
    pub edits: Vec<RenameEdit>,
}

impl RenamePlan {
    pub fn link_count(&self) -> usize {
        self.edits.iter().map(|edit| edit.links).sum()
    }
}

/// Until folder and attachment moves have a rewrite preview, protect their links.
pub fn ensure_entry_relocation_safe(root: &Path, index: &LinkIndex, entry: &Path) -> Result<()> {
    for note in index.notes() {
        let text = fs::read_to_string(checked_path(root, note.as_path())?)?;
        let wiki_affected =
            extract_wikilinks(&text)
                .iter()
                .any(|link| match index.resolve(&link.target) {
                    LinkResolution::Note(target) => target.as_path().starts_with(entry),
                    LinkResolution::Ambiguous(targets) => targets
                        .iter()
                        .any(|target| target.as_path().starts_with(entry)),
                    LinkResolution::Missing => Path::new(&link.target).starts_with(entry),
                });
        ensure!(
            !wiki_affected && !crate::markdown::paths::relocation_affects_links(&text, note, entry),
            "This operation would break links in {note}. Move or rename Markdown notes individually to update their links; update attachment links before moving the attachment."
        );
    }
    Ok(())
}

pub fn build_plan(root: &Path, index: &LinkIndex, old: &NoteId, name: &str) -> Result<RenamePlan> {
    let file_name = note_file_name(name.trim()).context("Enter a valid note title")?;
    let new = NoteId::parse(old.parent().unwrap_or_default().join(file_name))
        .context("Invalid renamed note path")?;
    build_plan_to(root, index, old, &new)
}

pub fn build_plan_to(
    root: &Path,
    index: &LinkIndex,
    old: &NoteId,
    new: &NoteId,
) -> Result<RenamePlan> {
    crate::workspace::ensure_visible_destination(new.as_path())?;
    ensure!(
        !new.to_string().contains(['#', '[', ']', '|']),
        "The destination contains WikiLink delimiters; choose a different note name or folder"
    );
    ensure!(
        old.is_markdown() && new.is_markdown(),
        "Only Markdown notes support linked renaming and moving"
    );
    ensure!(
        index.contains(old),
        "The note is no longer indexed; refresh and try again"
    );
    ensure!(
        new.as_path().components().all(|component| match component {
            std::path::Component::Normal(name) =>
                name.to_str().is_some_and(crate::notes::is_safe_file_name),
            _ => false,
        }),
        "Choose a valid workspace-relative destination"
    );
    let parent = new.parent().unwrap_or_default();
    ensure!(
        checked_path(root, &parent)?.is_dir(),
        "Destination folder no longer exists"
    );
    ensure!(old != new, "Choose a different note title");
    ensure!(
        !checked_path(root, new.as_path())?.exists(),
        "A note already exists at the new path"
    );
    let mut documents = Vec::new();
    for note in index.notes() {
        let path = checked_path(root, note.as_path())?;
        ensure!(
            path.is_file(),
            "{} is no longer a note; refresh before renaming",
            note
        );
        documents.push((
            note.clone(),
            fs::read_to_string(path).with_context(|| format!("Could not read {note}"))?,
        ));
    }
    let fresh = LinkIndex::build(documents.clone());
    let proposed = LinkIndex::build(documents.iter().map(|(note, text)| {
        (
            if note == old {
                new.clone()
            } else {
                note.clone()
            },
            text.clone(),
        )
    }));
    let mut edits = Vec::new();
    for (note, original) in documents {
        let suppressed = code_ranges(&original);
        let mut updated = original.clone();
        let mut replacements = crate::markdown::paths::moved_note_links(&original, &note, old, new);
        for link in extract_wikilinks(&original) {
            let LinkResolution::Note(target) = fresh.resolve(&link.target) else {
                continue;
            };
            let destination_note = if target == *old {
                new.clone()
            } else {
                target.clone()
            };
            if (target != *old && proposed.resolve(&link.target) == LinkResolution::Note(target))
                || suppressed
                    .iter()
                    .any(|range| range.start < link.range.end && link.range.start < range.end)
            {
                continue;
            }
            let raw = &original[link.range.clone()];
            let inner_start = if link.embed { 3 } else { 2 };
            let inner_end = raw.len() - 2;
            let target_end = raw[inner_start..inner_end]
                .find(['#', '|'])
                .map_or(inner_end, |i| inner_start + i);
            let segment = &raw[inner_start..target_end];
            let leading = segment.len() - segment.trim_start().len();
            let trailing = segment.len() - segment.trim_end().len();
            let destination = if crate::notes::is_markdown_path(Path::new(&link.target)) {
                destination_note.to_string()
            } else {
                destination_note
                    .as_path()
                    .with_extension("")
                    .to_string_lossy()
                    .replace('\\', "/")
            };
            let replacement = format!(
                "{}{}{}{}{}",
                &raw[..inner_start],
                &segment[..leading],
                destination,
                &segment[segment.len() - trailing..],
                &raw[target_end..]
            );
            replacements.push((link.range, replacement));
        }
        let links = replacements.len();
        replacements.sort_by_key(|(range, _)| range.start);
        for (range, replacement) in replacements.into_iter().rev() {
            updated.replace_range(range, &replacement);
        }
        if note == *old || updated != original {
            edits.push(RenameEdit {
                note,
                original,
                updated,
                links,
            });
        }
    }
    Ok(RenamePlan {
        old: old.clone(),
        new: new.clone(),
        edits,
    })
}

/// Original note remains present until every incoming link update succeeds.
/// On failure, restore only files that still match this operation's own writes.
pub fn apply_plan(root: &Path, plan: &RenamePlan, history: &HistoryStore) -> Result<()> {
    apply_with_writer(root, plan, history, atomic_write_if_unchanged)
}

fn apply_with_writer(
    root: &Path,
    plan: &RenamePlan,
    history: &HistoryStore,
    mut write: impl FnMut(&Path, &str, [u8; 32]) -> Result<()>,
) -> Result<()> {
    let source = plan
        .edits
        .iter()
        .find(|edit| edit.note == plan.old)
        .context("Rename preview has no source note")?;
    let source_path = checked_path(root, plan.old.as_path())?;
    let destination = checked_path(root, plan.new.as_path())?;
    ensure!(
        !destination.exists(),
        "Destination appeared after preview; nothing was renamed"
    );
    for edit in &plan.edits {
        check_original(root, edit)?;
    }
    for edit in &plan.edits {
        history.capture_before_write(&edit.note, &edit.original)?;
    }
    for edit in &plan.edits {
        check_original(root, edit)?;
    }
    let mut staged =
        tempfile::NamedTempFile::new_in(destination.parent().context("New note has no parent")?)?;
    staged.write_all(source.updated.as_bytes())?;
    staged.as_file().sync_all()?;
    staged
        .persist_noclobber(&destination)
        .map_err(|error| error.error)
        .context("Could not reserve new note; original is preserved")?;
    let mut applied: Vec<&RenameEdit> = Vec::new();
    let result = (|| -> Result<()> {
        for edit in plan.edits.iter().filter(|edit| edit.note != plan.old) {
            check_original(root, edit)?;
            write(
                &checked_path(root, edit.note.as_path())?,
                &edit.updated,
                content_revision(&edit.original),
            )?;
            applied.push(edit);
        }
        check_original(root, source)?;
        ensure!(
            fs::read_to_string(&destination)? == source.updated,
            "New note changed during rename; original is preserved"
        );
        let history_move = history.move_note(&plan.old, &plan.new)?;
        fs::remove_file(&source_path).context("Could not finish renaming original note")?;
        history_move.commit();
        Ok(())
    })();
    if let Err(error) = result {
        let mut rollback_errors = Vec::new();
        for edit in applied.into_iter().rev() {
            let path = checked_path(root, edit.note.as_path())?;
            if fs::read_to_string(&path).ok().as_deref() == Some(edit.updated.as_str()) {
                if let Err(error) = atomic_write_if_unchanged(
                    &path,
                    &edit.original,
                    content_revision(&edit.updated),
                ) {
                    rollback_errors.push(error.to_string());
                }
            } else {
                rollback_errors.push(format!(
                    "{} changed externally and was left untouched",
                    edit.note
                ));
            }
        }
        if fs::read_to_string(&destination).ok().as_deref() == Some(source.updated.as_str()) {
            if let Err(error) = fs::remove_file(&destination) {
                rollback_errors.push(error.to_string());
            }
        } else {
            rollback_errors.push("New note changed externally and was left untouched".into());
        }
        if rollback_errors.is_empty() {
            return Err(error).context("Rename cancelled; original notes were restored");
        }
        bail!(
            "Rename interrupted: {error}. Original snapshots are in Version History. {}",
            rollback_errors.join("; ")
        );
    }
    Ok(())
}

fn checked_path(root: &Path, relative: &Path) -> Result<PathBuf> {
    let path = safe_join(root, relative)?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        for ancestor in path
            .ancestors()
            .take_while(|ancestor| ancestor.starts_with(root))
        {
            match fs::symlink_metadata(ancestor) {
                Ok(metadata) => ensure!(
                    metadata.file_attributes() & 0x400 == 0,
                    "Reparse points are not allowed in note rename paths"
                ),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(error.into()),
            }
        }
    }
    Ok(path)
}

fn check_original(root: &Path, edit: &RenameEdit) -> Result<()> {
    let path = checked_path(root, edit.note.as_path())?;
    ensure!(
        fs::read_to_string(path).with_context(|| format!("Could not re-read {}", edit.note))?
            == edit.original,
        "{} changed after preview; refresh the rename preview",
        edit.note
    );
    Ok(())
}

fn code_ranges(markdown: &str) -> Vec<std::ops::Range<usize>> {
    let mut options = Options::empty();
    options.insert(
        Options::ENABLE_YAML_STYLE_METADATA_BLOCKS
            | Options::ENABLE_PLUSES_DELIMITED_METADATA_BLOCKS,
    );
    let mut start = None;
    let mut result = Vec::new();
    for (event, range) in Parser::new_ext(markdown, options).into_offset_iter() {
        match event {
            Event::Start(Tag::CodeBlock(_) | Tag::MetadataBlock(_)) => start = Some(range.start),
            Event::End(TagEnd::CodeBlock | TagEnd::MetadataBlock(_)) => {
                if let Some(start) = start.take() {
                    result.push(start..range.end);
                }
            }
            Event::Code(_) => result.push(range),
            _ => {}
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rename_keeps_old_versions_under_the_new_note_identity() {
        let (root, index) = fixture(&[("Old.md", "current"), ("Source.md", "[[Old]]")]);
        let storage = tempfile::tempdir().unwrap();
        let history = HistoryStore::at(storage.path().into());
        let old = note("Old.md");
        let new = note("New.md");
        history.capture_before_write(&old, "earlier").unwrap();
        history
            .capture_before_write(&new, "previous occupant")
            .unwrap();
        let plan = build_plan(root.path(), &index, &old, "New").unwrap();
        apply_plan(root.path(), &plan, &history).unwrap();
        assert!(history.list(&old).unwrap().is_empty());
        let versions: Vec<_> = history
            .list(&new)
            .unwrap()
            .iter()
            .map(|snapshot| history.read(snapshot).unwrap())
            .collect();
        assert!(versions.contains(&"earlier".to_string()));
        assert!(versions.contains(&"current".to_string()));
        assert!(versions.contains(&"previous occupant".to_string()));
    }

    #[test]
    fn history_transfer_failure_rolls_back_note_and_incoming_links() {
        let (root, index) = fixture(&[("Old.md", "current"), ("Source.md", "[[Old]]")]);
        let storage = tempfile::tempdir().unwrap();
        let history = HistoryStore::at(storage.path().into());
        let old = note("Old.md");
        let snapshot = history
            .capture_before_write(&old, "current")
            .unwrap()
            .unwrap();
        let existing = storage.path().join("notes/New.md/snapshots");
        fs::create_dir_all(&existing).unwrap();
        fs::write(
            existing.join(format!("{}.md", snapshot.id)),
            "destination history",
        )
        .unwrap();
        let plan = build_plan(root.path(), &index, &old, "New").unwrap();
        assert!(apply_plan(root.path(), &plan, &history).is_err());
        assert_eq!(
            fs::read_to_string(root.path().join("Old.md")).unwrap(),
            "current"
        );
        assert_eq!(
            fs::read_to_string(root.path().join("Source.md")).unwrap(),
            "[[Old]]"
        );
        assert!(!root.path().join("New.md").exists());
        assert_eq!(history.read(&snapshot).unwrap(), "current");
        assert_eq!(
            history
                .read(&history.list(&note("New.md")).unwrap()[0])
                .unwrap(),
            "destination history"
        );
    }

    #[test]
    fn external_edit_between_validation_and_replacement_is_preserved() {
        let (root, index) = fixture(&[("Old.md", "original"), ("Source.md", "[[Old]]")]);
        let plan = build_plan(root.path(), &index, &note("Old.md"), "New").unwrap();
        let history_storage = tempfile::tempdir().unwrap();
        let history = HistoryStore::at(history_storage.path().to_path_buf());
        let result = apply_with_writer(root.path(), &plan, &history, |path, text, expected| {
            fs::write(path, "external edit").unwrap();
            atomic_write_if_unchanged(path, text, expected)
        });
        assert!(result.is_err());
        assert_eq!(
            fs::read_to_string(root.path().join("Source.md")).unwrap(),
            "external edit"
        );
        assert!(root.path().join("Old.md").exists());
        assert!(!root.path().join("New.md").exists());
    }

    #[test]
    fn linked_folders_and_attachments_cannot_be_silently_relocated() {
        let (root, index) = fixture(&[
            ("Folder/Note.md", ""),
            ("Source.md", "[[Folder/Note]] ![asset](image.png)"),
        ]);
        assert!(ensure_entry_relocation_safe(root.path(), &index, Path::new("Folder")).is_err());
        assert!(ensure_entry_relocation_safe(root.path(), &index, Path::new("image.png")).is_err());
        assert!(ensure_entry_relocation_safe(root.path(), &index, Path::new("Unlinked")).is_ok());
    }
    fn note(name: &str) -> NoteId {
        NoteId::parse(name).unwrap()
    }
    fn fixture(documents: &[(&str, &str)]) -> (tempfile::TempDir, LinkIndex) {
        let root = tempfile::tempdir().unwrap();
        let mut indexed = Vec::new();
        for (name, text) in documents {
            let id = note(name);
            let path = id.to_absolute(root.path());
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
            indexed.push((id, (*text).into()));
        }
        (root, LinkIndex::build(indexed))
    }
    #[test]
    fn rejects_destinations_that_cannot_be_represented_as_wikilinks() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("A.md"), "original").unwrap();
        let index = LinkIndex::build([(note("A.md"), "original".into())]);
        for name in ["Release #1.md", "[Release].md", "Folder#1/A.md"] {
            assert!(build_plan_to(root.path(), &index, &note("A.md"), &note(name)).is_err());
        }
        assert_eq!(
            std::fs::read_to_string(root.path().join("A.md")).unwrap(),
            "original"
        );
    }

    #[test]
    fn moving_between_folders_preserves_markdown_and_wikilink_destinations() {
        let (root, index) = fixture(&[
            ("A/Old.md", "[[A/Old#Section|self]] [asset](image.png)"),
            ("Source.md", "![[A/Old]] [old](A/Old.md)"),
        ]);
        fs::create_dir(root.path().join("B")).unwrap();
        let plan =
            build_plan_to(root.path(), &index, &note("A/Old.md"), &note("B/Old.md")).unwrap();
        let history_storage = tempfile::tempdir().unwrap();
        let history = HistoryStore::at(history_storage.path().to_path_buf());
        apply_plan(root.path(), &plan, &history).unwrap();
        assert_eq!(
            fs::read_to_string(root.path().join("B/Old.md")).unwrap(),
            "[[B/Old#Section|self]] [asset](../A/image.png)"
        );
        assert_eq!(
            fs::read_to_string(root.path().join("Source.md")).unwrap(),
            "![[B/Old]] [old](B/Old.md)"
        );
        assert!(!root.path().join("A/Old.md").exists());
    }

    #[test]
    fn failed_backlink_write_rolls_back_without_removing_original() {
        let (root, index) = fixture(&[
            ("Old.md", "original"),
            ("A.md", "[[Old]]"),
            ("B.md", "[[Old]]"),
        ]);
        let plan = build_plan(root.path(), &index, &note("Old.md"), "New").unwrap();
        let history_storage = tempfile::tempdir().unwrap();
        let history = HistoryStore::at(history_storage.path().to_path_buf());
        let mut writes = 0;
        let result = apply_with_writer(root.path(), &plan, &history, |path, text, expected| {
            writes += 1;
            if writes == 2 {
                bail!("simulated disk failure");
            }
            atomic_write_if_unchanged(path, text, expected)
        });
        assert!(result.is_err());
        assert_eq!(
            fs::read_to_string(root.path().join("A.md")).unwrap(),
            "[[Old]]"
        );
        assert_eq!(
            fs::read_to_string(root.path().join("B.md")).unwrap(),
            "[[Old]]"
        );
        assert_eq!(
            fs::read_to_string(root.path().join("Old.md")).unwrap(),
            "original"
        );
        assert!(!root.path().join("New.md").exists());
    }

    #[test]
    fn preserves_aliases_headings_embeds_unicode_and_code() {
        let (root, index) = fixture(&[
            ("Folder/Old.md", "Self [[Old]]"),
            (
                "Source.md",
                "日本語 ![[Folder/Old#Heading|Display]] [[Old.md]]\n`[[Old]]`\n\n    [[Old]]\n\n```\n[[Old]]\n```\n",
            ),
        ]);
        let plan = build_plan(root.path(), &index, &note("Folder/Old.md"), "New").unwrap();
        assert_eq!(plan.link_count(), 3);
        let changed = &plan
            .edits
            .iter()
            .find(|edit| edit.note == note("Source.md"))
            .unwrap()
            .updated;
        assert!(changed.contains("![[Folder/New#Heading|Display]] [[Folder/New.md]]"));
        assert!(changed.contains("`[[Old]]`"));
        assert!(changed.contains("    [[Old]]"));
    }
    #[test]
    fn ambiguous_stem_is_not_rewritten() {
        let (root, index) = fixture(&[
            ("A/Old.md", ""),
            ("B/Old.md", ""),
            ("Source.md", "[[Old]] [[A/Old|x]]"),
        ]);
        let plan = build_plan(root.path(), &index, &note("A/Old.md"), "New").unwrap();
        assert_eq!(plan.link_count(), 1);
        assert_eq!(
            plan.edits
                .iter()
                .find(|edit| edit.note == note("Source.md"))
                .unwrap()
                .updated,
            "[[Old]] [[A/New|x]]"
        );
    }
    #[test]
    fn multiple_code_spans_do_not_block_rewriting_real_links() {
        let (root, index) = fixture(&[
            ("Old.md", "original"),
            (
                "Source.md",
                "`[[dangling` [[Old]] then `[[Old]]` and [[Old|Alias]]",
            ),
        ]);
        let plan = build_plan(root.path(), &index, &note("Old.md"), "New").unwrap();
        assert_eq!(plan.link_count(), 2);
        let updated = &plan
            .edits
            .iter()
            .find(|edit| edit.note == note("Source.md"))
            .unwrap()
            .updated;
        assert_eq!(
            updated,
            "`[[dangling` [[New]] then `[[Old]]` and [[New|Alias]]"
        );
    }
    #[test]
    fn rejects_stale_source_and_collision_without_modifying_notes() {
        let (root, index) = fixture(&[("Old.md", "original"), ("Source.md", "[[Old]]")]);
        let plan = build_plan(root.path(), &index, &note("Old.md"), "New").unwrap();
        fs::write(root.path().join("Source.md"), "external").unwrap();
        let history_storage = tempfile::tempdir().unwrap();
        let history = HistoryStore::at(history_storage.path().to_path_buf());
        assert!(apply_plan(root.path(), &plan, &history).is_err());
        assert_eq!(
            fs::read_to_string(root.path().join("Old.md")).unwrap(),
            "original"
        );
        assert!(!root.path().join("New.md").exists());
        assert!(build_plan(root.path(), &index, &note("Old.md"), "../escape").is_err());
    }
    #[test]
    fn commits_rename_and_updates_incoming_links_with_history() {
        let (root, index) = fixture(&[("Old.md", "original"), ("Source.md", "[[Old]]")]);
        let plan = build_plan(root.path(), &index, &note("Old.md"), "New").unwrap();
        let history_storage = tempfile::tempdir().unwrap();
        let history = HistoryStore::at(history_storage.path().to_path_buf());
        apply_plan(root.path(), &plan, &history).unwrap();
        assert!(!root.path().join("Old.md").exists());
        assert_eq!(
            fs::read_to_string(root.path().join("New.md")).unwrap(),
            "original"
        );
        assert_eq!(
            fs::read_to_string(root.path().join("Source.md")).unwrap(),
            "[[New]]"
        );
        assert_eq!(history.list(&note("Source.md")).unwrap().len(), 1);
    }

    #[test]
    fn alias_links_follow_rename_and_preserve_frontmatter_aliases() {
        let (root, index) = fixture(&[
            (
                "Folder/Old.md",
                "---\naliases:\n  - Legacy\n  - \"Café\"\n---\nBody",
            ),
            ("Source.md", "[[Legacy]] and [[Folder/Old#Part]]"),
            ("Other.md", "---\naliases: [Other Alias]\n---\nOther body"),
            ("Links.md", "[[Other Alias]]"),
        ]);
        fs::create_dir(root.path().join("Archive")).unwrap();
        let plan = build_plan_to(
            root.path(),
            &index,
            &note("Folder/Old.md"),
            &note("Archive/New.md"),
        )
        .unwrap();
        assert_eq!(plan.link_count(), 2);
        let source = plan
            .edits
            .iter()
            .find(|edit| edit.note == note("Source.md"))
            .unwrap();
        assert_eq!(source.updated, "[[Archive/New]] and [[Archive/New#Part]]");
        assert!(plan.edits.iter().all(|edit| edit.note != note("Links.md")));

        let history_storage = tempfile::tempdir().unwrap();
        let history = HistoryStore::at(history_storage.path().to_path_buf());
        apply_plan(root.path(), &plan, &history).unwrap();
        let renamed = fs::read_to_string(root.path().join("Archive/New.md")).unwrap();
        assert_eq!(
            renamed,
            "---\naliases:\n  - Legacy\n  - \"Café\"\n---\nBody"
        );
        let updated_source = fs::read_to_string(root.path().join("Source.md")).unwrap();
        assert_eq!(updated_source, "[[Archive/New]] and [[Archive/New#Part]]");
        let untouched_links = fs::read_to_string(root.path().join("Links.md")).unwrap();
        assert_eq!(untouched_links, "[[Other Alias]]");

        let rebuilt = LinkIndex::build([
            (note("Archive/New.md"), renamed),
            (note("Source.md"), updated_source),
            (
                note("Other.md"),
                "---\naliases: [Other Alias]\n---\nOther body".into(),
            ),
            (note("Links.md"), untouched_links),
        ]);
        assert_eq!(
            rebuilt.resolve("Legacy"),
            LinkResolution::Note(note("Archive/New.md"))
        );
        assert_eq!(
            rebuilt.resolve("Café"),
            LinkResolution::Note(note("Archive/New.md"))
        );
        let outgoing = rebuilt.outgoing(&note("Source.md"));
        assert_eq!(outgoing.len(), 2);
        assert!(
            outgoing
                .iter()
                .all(|link| link.resolution == LinkResolution::Note(note("Archive/New.md")))
        );
        assert_eq!(rebuilt.backlinks(&note("Archive/New.md")).len(), 1);
        assert_eq!(
            rebuilt.resolve("Other Alias"),
            LinkResolution::Note(note("Other.md"))
        );
        assert_eq!(rebuilt.backlinks(&note("Other.md")).len(), 1);
    }
}
