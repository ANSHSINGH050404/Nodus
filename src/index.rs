//! The aggregate knowledge index: links and search for one workspace.
//!
//! The UI owns a `NoteIndex` and updates it on save. Both halves are built from
//! the same text so they cannot drift apart.

use crate::backlinks::{Backlink, LinkIndex, LinkResolution, OutgoingLink, UnresolvedLink};
use crate::notes::NoteId;
use crate::search::{SearchHit, SearchIndex};

#[derive(Clone, Debug, Default)]
pub struct NoteIndex {
    links: LinkIndex,
    search: SearchIndex,
}

impl NoteIndex {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn build(notes: impl IntoIterator<Item = (NoteId, String)>) -> Self {
        let entries: Vec<(NoteId, String)> = notes.into_iter().collect();
        let mut search = SearchIndex::new();
        for (note, text) in &entries {
            search.insert(note.clone(), &note.title(), text);
        }
        let links = LinkIndex::build(entries);
        Self { links, search }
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
        self.links.update(note.clone(), text);
        self.search.insert(note.clone(), &note.title(), text);
    }

    /// Add a note that was just created. This re-resolves links across the
    /// workspace, because the new note may satisfy a previously missing link.
    pub fn add(&mut self, note: NoteId, text: &str) {
        self.search.insert(note.clone(), &note.title(), text);
        self.links.insert(note, text);
    }

    pub fn remove(&mut self, note: &NoteId) {
        self.links.remove(note);
        self.search.remove(note);
    }

    pub fn clear(&mut self) {
        self.links.clear();
        self.search.clear();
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

    pub fn search(&self, query: &str, limit: usize) -> Vec<SearchHit> {
        self.search.search(query, limit)
    }

    pub fn links(&self) -> &LinkIndex {
        &self.links
    }

    pub fn search_index(&self) -> &SearchIndex {
        &self.search
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(path: &str) -> NoteId {
        NoteId::parse(path).unwrap()
    }

    fn index() -> NoteIndex {
        NoteIndex::build(vec![
            (note("A.md"), "See [[B]].".to_string()),
            (note("B.md"), "The local graph lives here.".to_string()),
        ])
    }

    #[test]
    fn links_and_search_share_one_corpus() {
        let index = index();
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
    }
}
