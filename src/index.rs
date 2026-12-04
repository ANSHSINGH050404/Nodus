//! The aggregate knowledge index: links and search for one workspace.
//!
//! The UI owns a `NoteIndex` and updates it on save. Both halves are built from
//! the same text so they cannot drift apart.

use crate::backlinks::{Backlink, LinkIndex, LinkResolution, OutgoingLink, UnresolvedLink};
use crate::notes::NoteId;
use crate::search::{SearchHit, SearchIndex};
use crate::tags::extract_tags;
use std::collections::BTreeMap;
use std::{
    ops::{Deref, DerefMut},
    sync::Arc,
};

/// Cloning a UI snapshot only retains a reader. Mutating/searching a snapshot
/// copies its data on the executor that performs that work.
#[derive(Clone, Debug, Default)]
pub struct SharedNoteIndex(Arc<NoteIndex>);

impl From<NoteIndex> for SharedNoteIndex {
    fn from(index: NoteIndex) -> Self {
        Self(Arc::new(index))
    }
}

impl Deref for SharedNoteIndex {
    type Target = NoteIndex;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for SharedNoteIndex {
    fn deref_mut(&mut self) -> &mut Self::Target {
        Arc::make_mut(&mut self.0)
    }
}

#[derive(Clone, Debug, Default)]
pub struct NoteIndex {
    /// Stored note texts, kept so the full-text index can be built lazily.
    note_texts: Vec<(NoteId, Arc<str>)>,
    links: LinkIndex,
    /// Full-text index, built on first search to save memory when search is unused.
    search: Option<SearchIndex>,
    tags: BTreeMap<String, Vec<NoteId>>,
    /// Monotonic counter bumped whenever the link index changes, for cache invalidation.
    links_revision: u64,
}

impl NoteIndex {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn build(notes: impl IntoIterator<Item = (NoteId, String)>) -> Self {
        let entries: Vec<(NoteId, String)> = notes.into_iter().collect();
        let mut tags: BTreeMap<String, Vec<NoteId>> = BTreeMap::new();
        for (note, text) in &entries {
            for tag in extract_tags(text) {
                tags.entry(tag).or_default().push(note.clone());
            }
        }
        let links = LinkIndex::build(entries.clone());
        // Full-text search is built lazily on first query to keep idle memory low.
        Self {
            note_texts: entries
                .into_iter()
                .map(|(note, text)| (note, text.into()))
                .collect(),
            links,
            search: None,
            tags,
            links_revision: 1,
        }
    }

    /// Indexed source text, without triggering a disk read or search rebuild.
    pub fn note_texts(&self) -> &[(NoteId, Arc<str>)] {
        &self.note_texts
    }

    pub fn note_count(&self) -> usize {
        self.links.note_count()
    }

    pub fn is_empty(&self) -> bool {
        self.links.is_empty()
    }

    pub fn link_count(&self) -> usize {
        self.links.link_count()
    }

    /// Replace a note's text after a save.
    pub fn update(&mut self, note: NoteId, text: &str) {
        // Keep the stored text in sync so a lazily-built search index sees it.
        if let Some(existing) = self.note_texts.iter_mut().find(|(n, _)| n == &note) {
            existing.1 = text.into();
        } else {
            self.note_texts.push((note.clone(), text.into()));
        }
        self.remove_tags_for(&note);
        self.insert_tags_for(&note, text);
        self.links.update(note.clone(), text);
        self.links_revision = self.links_revision.wrapping_add(1);
        if let Some(search) = &mut self.search {
            search.insert(note.clone(), &note.title(), text);
        }
    }

    /// Add a note that was just created. This re-resolves links across the
    /// workspace, because the new note may satisfy a previously missing link.
    pub fn add(&mut self, note: NoteId, text: &str) {
        self.note_texts.push((note.clone(), text.into()));
        self.remove_tags_for(&note);
        self.insert_tags_for(&note, text);
        if let Some(search) = &mut self.search {
            search.insert(note.clone(), &note.title(), text);
        }
        self.links.insert(note, text);
        self.links_revision = self.links_revision.wrapping_add(1);
    }

    pub fn remove(&mut self, note: &NoteId) {
        self.note_texts.retain(|(n, _)| n != note);
        self.remove_tags_for(note);
        self.links.remove(note);
        self.links_revision = self.links_revision.wrapping_add(1);
        if let Some(search) = &mut self.search {
            search.remove(note);
        }
    }

    pub fn clear(&mut self) {
        self.note_texts.clear();
        self.links.clear();
        self.links_revision = self.links_revision.wrapping_add(1);
        if let Some(search) = &mut self.search {
            search.clear();
        }
        self.tags.clear();
    }

    pub fn resolve(&self, target: &str) -> LinkResolution {
        self.links.resolve(target)
    }

    pub fn outgoing(&self, note: &NoteId) -> &[OutgoingLink] {
        self.links.outgoing(note)
    }

    pub fn backlinks(&self, note: &NoteId) -> &[Backlink] {
        self.links.backlinks(note)
    }

    pub fn unresolved(&self) -> Vec<&UnresolvedLink> {
        self.links.unresolved()
    }

    pub fn search(&mut self, query: &str, limit: usize) -> Vec<SearchHit> {
        self.ensure_search();
        self.search.as_ref().unwrap().search(query, limit)
    }

    pub fn tags(&self) -> &BTreeMap<String, Vec<NoteId>> {
        &self.tags
    }

    fn remove_tags_for(&mut self, note: &NoteId) {
        self.tags.retain(|_, notes| {
            notes.retain(|item| item != note);
            !notes.is_empty()
        });
    }

    fn insert_tags_for(&mut self, note: &NoteId, text: &str) {
        for tag in extract_tags(text) {
            self.tags.entry(tag).or_default().push(note.clone());
        }
    }

    pub fn links(&self) -> &LinkIndex {
        &self.links
    }

    pub fn links_revision(&self) -> u64 {
        self.links_revision
    }

    pub fn search_index(&self) -> Option<&SearchIndex> {
        self.search.as_ref()
    }

    /// Build the full-text index on first use, so idle memory stays low.
    fn ensure_search(&mut self) {
        if self.search.is_some() {
            return;
        }
        let mut search = SearchIndex::new();
        for (note, text) in &self.note_texts {
            search.insert(note.clone(), &note.title(), text);
        }
        self.search = Some(search);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(path: &str) -> NoteId {
        NoteId::parse(path).unwrap()
    }

    #[test]
    fn shared_snapshots_preserve_search_and_links_after_the_writer_changes() {
        let mut writer: SharedNoteIndex = NoteIndex::build([
            (note("A.md"), "original [[B]]".into()),
            (note("B.md"), "destination".into()),
        ])
        .into();
        let mut snapshot = writer.clone();
        writer.update(note("A.md"), "replacement [[Missing]]");
        assert_eq!(snapshot.search("original", 10)[0].note, note("A.md"));
        assert!(snapshot.search("replacement", 10).is_empty());
        assert_eq!(snapshot.backlinks(&note("B.md")).len(), 1);
        assert_eq!(writer.search("replacement", 10)[0].note, note("A.md"));
        assert!(writer.search("original", 10).is_empty());
        assert!(writer.backlinks(&note("B.md")).is_empty());
    }

    #[test]
    fn background_search_can_build_its_cache_without_mutating_the_owner() {
        let owner: SharedNoteIndex = NoteIndex::build([(note("A.md"), "searchable".into())]).into();
        let mut snapshot = owner.clone();
        let result = std::thread::spawn(move || snapshot.search("searchable", 10))
            .join()
            .unwrap();
        assert_eq!(result[0].note, note("A.md"));
        assert!(owner.search_index().is_none());
        assert_eq!(owner.note_count(), 1);
    }

    fn index() -> NoteIndex {
        NoteIndex::build(vec![
            (note("A.md"), "See [[B]].".to_string()),
            (note("B.md"), "The local graph lives here.".to_string()),
        ])
    }

    #[test]
    fn links_and_search_share_one_corpus() {
        let mut index = index();
        assert_eq!(index.note_count(), 2);
        assert_eq!(index.backlinks(&note("B.md")).len(), 1);
        assert_eq!(index.search("local graph", 10).len(), 1);
        assert_eq!(index.search("local graph", 10)[0].note, note("B.md"));
    }

    #[test]
    fn update_keeps_both_halves_in_sync() {
        let mut index = index();
        index.update(note("A.md"), "Now [[Missing]] and atlas.");
        assert!(index.backlinks(&note("B.md")).is_empty());
        assert_eq!(index.unresolved().len(), 1);
        assert_eq!(index.search("atlas", 10).len(), 1);
        assert!(index.search("[[B]]", 10).is_empty());
    }

    #[test]
    fn adding_resolves_links_and_removing_reopens_them() {
        let mut index = NoteIndex::build(vec![(note("A.md"), "[[B]]".to_string())]);
        assert_eq!(index.unresolved().len(), 1);
        index.add(note("B.md"), "B is here");
        assert!(index.unresolved().is_empty());
        assert_eq!(index.backlinks(&note("B.md")).len(), 1);
        index.remove(&note("B.md"));
        assert_eq!(index.unresolved().len(), 1);
        assert!(index.search("here", 10).is_empty());
    }

    #[test]
    fn clear_empties_everything() {
        let mut index = index();
        index.clear();
        assert!(index.is_empty());
        assert_eq!(index.link_count(), 0);
        assert!(index.search("graph", 10).is_empty());
        assert!(index.tags().is_empty());
    }

    #[test]
    fn tags_follow_note_updates_and_removal() {
        let mut index = NoteIndex::build(vec![(note("A.md"), "#old #shared".to_string())]);
        assert_eq!(index.tags()["old"], vec![note("A.md")]);
        index.update(note("A.md"), "#new #shared");
        assert!(!index.tags().contains_key("old"));
        assert_eq!(index.tags()["new"], vec![note("A.md")]);
        index.remove(&note("A.md"));
        assert!(index.tags().is_empty());
    }
}
