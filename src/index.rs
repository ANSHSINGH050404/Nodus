//! The aggregate knowledge index: links and search for one workspace.
//!
//! The UI owns a `NoteIndex` and updates it on save. Both halves are built from
//! the same text so they cannot drift apart.

use crate::backlinks::{Backlink, LinkIndex, LinkResolution, OutgoingLink, UnresolvedLink};
use crate::developer_workspace::CodeReferenceIndex;
use crate::markdown::{NoteSignals, extract_note_signals};
use crate::notes::NoteId;
use crate::search::{SearchHit, SearchIndex};
use std::collections::{BTreeMap, HashMap};
use std::{
    ops::{Deref, DerefMut},
    sync::{Arc, OnceLock},
};

/// Cloning retains a reader and shares the lazy search cache. Mutations copy
/// the knowledge index when another reader still holds it.
#[derive(Clone, Debug, Default)]
pub struct SharedNoteIndex(Arc<NoteIndex>);

/// Retained identity of a particular corpus. Full replacements and edits
/// receive distinct identities even when their numeric link revisions match.
#[derive(Clone, Debug, Default)]
pub struct IndexRevision(Arc<()>);

impl PartialEq for IndexRevision {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}
impl Eq for IndexRevision {}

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
    search: Arc<OnceLock<SearchIndex>>,
    tags: BTreeMap<String, Vec<NoteId>>,
    tags_by_note: HashMap<NoteId, Vec<String>>,
    /// Monotonic counter bumped whenever the link index changes, for cache invalidation.
    links_revision: u64,
    revision: IndexRevision,
}

type PreparedNote = (NoteId, Arc<str>, NoteSignals);

impl NoteIndex {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn build(notes: impl IntoIterator<Item = (NoteId, String)>) -> Self {
        Self::assemble(prepare_notes(notes), None)
    }

    /// Build the aggregate index and code-reference index from one Markdown
    /// parse per note.
    pub fn build_with_code_references(
        notes: impl IntoIterator<Item = (NoteId, String)>,
    ) -> (Self, CodeReferenceIndex) {
        let prepared = prepare_notes(notes);
        let mut code_references = CodeReferenceIndex::default();
        let index = Self::assemble(prepared, Some(&mut code_references));
        code_references.finish_build();
        (index, code_references)
    }

    fn assemble(
        prepared: Vec<PreparedNote>,
        mut code_references: Option<&mut CodeReferenceIndex>,
    ) -> Self {
        let mut note_texts: Vec<(NoteId, Arc<str>)> = Vec::with_capacity(prepared.len());
        let mut tags: BTreeMap<String, Vec<NoteId>> = BTreeMap::new();
        let mut tags_by_note: HashMap<NoteId, Vec<String>> = HashMap::new();
        let mut links = LinkIndex::new();
        for (note, text, signals) in prepared {
            let NoteSignals {
                links: note_links,
                tags: note_tags,
            } = signals;
            if let Some(code_references) = code_references.as_mut() {
                code_references.insert_links(&note, &note_links);
            }
            if !note_tags.is_empty() {
                for tag in &note_tags {
                    tags.entry(tag.clone()).or_default().push(note.clone());
                }
                tags_by_note.insert(note.clone(), note_tags);
            }
            links.insert_prepared(note.clone(), text.clone(), note_links);
            note_texts.push((note, text));
        }
        links.finish_build();
        Self {
            note_texts,
            links,
            search: Arc::default(),
            tags,
            tags_by_note,
            links_revision: 1,
            revision: Default::default(),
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
        let text: Arc<str> = Arc::from(text);
        let signals = extract_note_signals(&text);
        self.update_prepared(note, text, signals);
    }

    /// Replace a note's text using signals parsed once for all index halves.
    pub(crate) fn update_prepared(&mut self, note: NoteId, text: Arc<str>, signals: NoteSignals) {
        let NoteSignals {
            links: note_links,
            tags: note_tags,
        } = signals;
        // Keep the stored text in sync so a lazily-built search index sees it.
        if let Some(existing) = self.note_texts.iter_mut().find(|(n, _)| n == &note) {
            existing.1 = text.clone();
        } else {
            self.note_texts.push((note.clone(), text.clone()));
        }
        if let Some(search) = self.writable_search() {
            search.insert_shared(note.clone(), &note.title(), text.clone(), &note_tags);
        }
        self.replace_tags_for(&note, note_tags);
        self.links.update_prepared(note.clone(), text, note_links);
        self.bump_revision();
    }

    /// Add a note that was just created. This re-resolves links across the
    /// workspace, because the new note may satisfy a previously missing link.
    pub fn add(&mut self, note: NoteId, text: &str) {
        let text: Arc<str> = Arc::from(text);
        let signals = extract_note_signals(&text);
        self.add_prepared(note, text, signals);
    }

    /// Add a new note using signals parsed once for all index halves.
    pub(crate) fn add_prepared(&mut self, note: NoteId, text: Arc<str>, signals: NoteSignals) {
        let NoteSignals {
            links: note_links,
            tags: note_tags,
        } = signals;
        self.note_texts.push((note.clone(), text.clone()));
        if let Some(search) = self.writable_search() {
            search.insert_shared(note.clone(), &note.title(), text.clone(), &note_tags);
        }
        self.replace_tags_for(&note, note_tags);
        self.links.insert_prepared(note, text, note_links);
        self.links.finish_build();
        self.bump_revision();
    }

    pub fn remove(&mut self, note: &NoteId) {
        self.note_texts.retain(|(n, _)| n != note);
        self.remove_tags_for(note);
        self.links.remove(note);
        self.bump_revision();
        if let Some(search) = self.writable_search() {
            search.remove(note);
        }
    }

    pub fn clear(&mut self) {
        self.note_texts.clear();
        self.links.clear();
        self.bump_revision();
        if let Some(search) = self.writable_search() {
            search.clear();
        }
        self.tags.clear();
        self.tags_by_note.clear();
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
        self.search_page(query, 0, limit)
    }

    pub fn search_page(&self, query: &str, offset: usize, limit: usize) -> Vec<SearchHit> {
        if query.trim().is_empty() || limit == 0 {
            return Vec::new();
        }
        self.search
            .get_or_init(|| SearchIndex::from_shared(&self.note_texts, &self.tags_by_note))
            .search_page(query, offset, limit)
    }

    pub fn tags(&self) -> &BTreeMap<String, Vec<NoteId>> {
        &self.tags
    }

    fn remove_tags_for(&mut self, note: &NoteId) {
        if let Some(old_tags) = self.tags_by_note.remove(note) {
            for tag in old_tags {
                if let Some(notes) = self.tags.get_mut(&tag) {
                    notes.retain(|item| item != note);
                    if notes.is_empty() {
                        self.tags.remove(&tag);
                    }
                }
            }
        }
    }

    fn replace_tags_for(&mut self, note: &NoteId, note_tags: Vec<String>) {
        self.remove_tags_for(note);
        if note_tags.is_empty() {
            return;
        }
        for tag in &note_tags {
            self.tags.entry(tag.clone()).or_default().push(note.clone());
        }
        self.tags_by_note.insert(note.clone(), note_tags);
    }

    pub fn links(&self) -> &LinkIndex {
        &self.links
    }

    pub fn revision_token(&self) -> IndexRevision {
        self.revision.clone()
    }

    fn bump_revision(&mut self) {
        self.links_revision = self.links_revision.wrapping_add(1);
        self.revision = IndexRevision::default();
    }

    pub fn links_revision(&self) -> u64 {
        self.links_revision
    }

    pub fn search_index(&self) -> Option<&SearchIndex> {
        self.search.get()
    }

    // A writer owns a separate cache after a snapshot is copied. Existing readers
    // keep their original corpus and its lazily initialized search index.
    fn writable_search(&mut self) -> Option<&mut SearchIndex> {
        if Arc::strong_count(&self.search) != 1 {
            self.search = Arc::default();
        }
        Arc::get_mut(&mut self.search).and_then(OnceLock::get_mut)
    }
}

/// Parse notes in parallel while preserving the input order and running one
/// Markdown source pass per note.
fn prepare_notes(notes: impl IntoIterator<Item = (NoteId, String)>) -> Vec<PreparedNote> {
    const PARALLEL_THRESHOLD: usize = 32;
    let notes: Vec<(NoteId, String)> = notes.into_iter().collect();
    let workers = if notes.len() >= PARALLEL_THRESHOLD {
        std::thread::available_parallelism()
            .map(std::num::NonZeroUsize::get)
            .unwrap_or(1)
            .min(notes.len())
            .min(16)
    } else {
        1
    };
    if workers <= 1 {
        return notes
            .into_iter()
            .map(|(note, text)| {
                let text: Arc<str> = Arc::from(text);
                let signals = extract_note_signals(&text);
                (note, text, signals)
            })
            .collect();
    }
    let mut pending: Vec<Option<(NoteId, String)>> = notes.into_iter().map(Some).collect();
    let mut prepared: Vec<Option<PreparedNote>> = (0..pending.len()).map(|_| None).collect();
    let chunk_size = pending.len().div_ceil(workers);
    std::thread::scope(|scope| {
        for (note_chunk, prepared_chunk) in pending
            .chunks_mut(chunk_size)
            .zip(prepared.chunks_mut(chunk_size))
        {
            scope.spawn(move || {
                for (note_slot, prepared_slot) in
                    note_chunk.iter_mut().zip(prepared_chunk.iter_mut())
                {
                    let (note, text) = note_slot.take().expect("pending note");
                    let text: Arc<str> = Arc::from(text);
                    let signals = extract_note_signals(&text);
                    *prepared_slot = Some((note, text, signals));
                }
            });
        }
    });
    prepared
        .into_iter()
        .map(|slot| slot.expect("prepared note"))
        .collect()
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
        let snapshot = writer.clone();
        writer.update(note("A.md"), "replacement [[Missing]]");
        assert_eq!(snapshot.search("original", 10)[0].note, note("A.md"));
        assert!(snapshot.search("replacement", 10).is_empty());
        assert_eq!(snapshot.backlinks(&note("B.md")).len(), 1);
        assert_eq!(writer.search("replacement", 10)[0].note, note("A.md"));
        assert!(writer.search("original", 10).is_empty());
        assert!(writer.backlinks(&note("B.md")).is_empty());
    }

    #[test]
    fn background_search_shares_its_cache_with_the_owner() {
        let owner: SharedNoteIndex = NoteIndex::build([(note("A.md"), "searchable".into())]).into();
        let snapshot = owner.clone();
        let result = std::thread::spawn(move || snapshot.search("searchable", 10))
            .join()
            .unwrap();
        assert_eq!(result[0].note, note("A.md"));
        assert!(owner.search_index().is_some());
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
    fn combined_build_reuses_one_parse_for_links_and_code_references() {
        let notes = vec![
            (
                note("Design.md"),
                "[[Architecture]]\n[[code:src/lib.rs#L8-L13|entry point]]\n#design".into(),
            ),
            (note("Bug.md"), "[[code:src/lib.rs#L40]]\n#bug".into()),
        ];
        let expected = crate::developer_workspace::CodeReferenceIndex::build(&notes);
        let (index, references) = NoteIndex::build_with_code_references(notes);
        let lib = crate::developer_workspace::RepositoryPath::parse("src/lib.rs").unwrap();
        assert_eq!(
            references.references_for(&lib),
            expected.references_for(&lib)
        );
        assert_eq!(references.paths().count(), 1);
        assert_eq!(index.tags()["design"], vec![note("Design.md")]);
        assert_eq!(index.tags()["bug"], vec![note("Bug.md")]);
        assert_eq!(index.search("entry point", 10)[0].note, note("Design.md"));
        assert_eq!(index.unresolved().len(), 1);
    }

    #[test]
    fn parallel_build_preserves_note_order_and_indexes_every_note() {
        let notes: Vec<(NoteId, String)> = (0..64)
            .map(|i| {
                (
                    note(&format!("N{i:02}.md")),
                    format!("#group{}\nLink [[N{:02}]]\n", i % 3, (i + 1) % 64),
                )
            })
            .collect();
        let (index, _) = NoteIndex::build_with_code_references(notes);
        let paths: Vec<&NoteId> = index.note_texts().iter().map(|(note, _)| note).collect();
        let expected: Vec<NoteId> = (0..64).map(|i| note(&format!("N{i:02}.md"))).collect();
        assert_eq!(paths, expected.iter().collect::<Vec<_>>());
        assert_eq!(index.note_count(), 64);
        assert_eq!(
            index.tags()["group0"],
            vec![
                note("N00.md"),
                note("N03.md"),
                note("N06.md"),
                note("N09.md"),
                note("N12.md"),
                note("N15.md"),
                note("N18.md"),
                note("N21.md"),
                note("N24.md"),
                note("N27.md"),
                note("N30.md"),
                note("N33.md"),
                note("N36.md"),
                note("N39.md"),
                note("N42.md"),
                note("N45.md"),
                note("N48.md"),
                note("N51.md"),
                note("N54.md"),
                note("N57.md"),
                note("N60.md"),
                note("N63.md"),
            ]
        );
        assert_eq!(index.backlinks(&note("N00.md")).len(), 1);
        assert_eq!(index.backlinks(&note("N00.md"))[0].source, note("N63.md"));
        assert_eq!(index.unresolved().len(), 0);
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
