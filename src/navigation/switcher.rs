//! Cached, bounded note ranking shared by rendering and keyboard navigation.
use crate::{index::IndexRevision, notes::NoteId};
use std::{collections::HashSet, ops::Deref, sync::Arc};

pub const MAX_RESULTS: usize = 50;
pub const MAX_RECENT_NOTES: usize = 64;

#[derive(Default)]
pub struct SwitcherCache {
    key: Option<(IndexRevision, String, Vec<NoteId>)>,
    matches: Arc<Matches>,
}

#[derive(Default, Debug)]
pub struct Matches {
    notes: Vec<NoteId>,
    pub has_exact_title: bool,
}

impl Deref for Matches {
    type Target = [NoteId];
    fn deref(&self) -> &Self::Target {
        &self.notes
    }
}

impl SwitcherCache {
    /// `revision` must identify the current note corpus; a rebuild or rename
    /// receives a fresh index revision. Recency only affects an empty query.
    pub fn matches(
        &mut self,
        notes: &[NoteId],
        revision: IndexRevision,
        filter: &str,
        recent: &[NoteId],
    ) -> Arc<Matches> {
        let relevant_recent = if filter.is_empty() { recent } else { &[] };
        if self
            .key
            .as_ref()
            .is_some_and(|(old_revision, query, old_recent)| {
                *old_revision == revision && query == filter && old_recent == relevant_recent
            })
        {
            return self.matches.clone();
        }
        self.matches = Arc::new(rank(notes, filter, relevant_recent));
        self.key = Some((revision, filter.to_owned(), relevant_recent.to_vec()));
        self.matches.clone()
    }
}

pub fn remember_recent(recent: &mut Vec<NoteId>, note: NoteId) {
    recent.retain(|existing| existing != &note);
    recent.insert(0, note);
    recent.truncate(MAX_RECENT_NOTES);
}

fn rank(notes: &[NoteId], filter: &str, recent: &[NoteId]) -> Matches {
    if filter.is_empty() {
        let existing: HashSet<_> = notes.iter().collect();
        let mut seen = HashSet::new();
        let selected = recent
            .iter()
            .filter(|note| existing.contains(note))
            .chain(notes.iter())
            .filter(|note| seen.insert(*note))
            .take(MAX_RESULTS)
            .cloned()
            .collect();
        return Matches {
            notes: selected,
            has_exact_title: false,
        };
    }
    let needle = filter.to_lowercase();
    let needle_chars: Vec<_> = needle.chars().collect();
    let title = crate::notes::note_file_name(filter)
        .and_then(NoteId::parse)
        .map(|note| note.title());
    let mut has_exact_title = false;
    let mut scored: Vec<_> = notes
        .iter()
        .enumerate()
        .filter_map(|(order, note)| {
            has_exact_title |= title.as_ref().is_some_and(|title| {
                note.as_path()
                    .file_stem()
                    .and_then(std::ffi::OsStr::to_str)
                    .is_some_and(|stem| stem.eq_ignore_ascii_case(title))
            });
            score_prepared(&needle, &needle_chars, &note.as_path().to_string_lossy())
                .map(|score| (score, order, note))
        })
        .collect();
    let compare =
        |a: &(i32, usize, &NoteId), b: &(i32, usize, &NoteId)| b.0.cmp(&a.0).then(a.1.cmp(&b.1));
    if scored.len() > MAX_RESULTS {
        scored.select_nth_unstable_by(MAX_RESULTS, compare);
        scored.truncate(MAX_RESULTS);
    }
    scored.sort_unstable_by(compare);
    Matches {
        notes: scored
            .into_iter()
            .map(|(_, _, note)| note.clone())
            .collect(),
        has_exact_title,
    }
}

#[cfg(test)]
pub(crate) fn score(needle: &str, path: &str) -> Option<i32> {
    score_prepared(needle, &needle.chars().collect::<Vec<_>>(), path)
}

fn score_prepared(needle: &str, needle_chars: &[char], path: &str) -> Option<i32> {
    if needle.is_empty() {
        return Some(0);
    }
    let lowered = path.to_lowercase();
    let mut chars = lowered.chars();
    if !needle.chars().all(|c| chars.any(|next| next == c)) {
        return None;
    }
    let title = lowered
        .rsplit('/')
        .next()
        .unwrap_or(&lowered)
        .trim_end_matches(".md")
        .trim_end_matches(".markdown");
    let mut score = if title == needle {
        1000
    } else if title.starts_with(needle) {
        600
    } else if title.contains(needle) {
        400
    } else {
        0
    };
    if lowered.contains(needle) {
        score += 200;
    }
    let haystack: Vec<_> = lowered.chars().collect();
    let needle = needle_chars;
    let mut best = 0;
    for start in 0..haystack.len() {
        let mut run = 0;
        while start + run < haystack.len()
            && run < needle.len()
            && haystack[start + run] == needle[run]
        {
            run += 1;
        }
        best = best.max(run);
    }
    Some(score + best as i32 * 10)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn note(value: &str) -> NoteId {
        NoteId::parse(value).unwrap()
    }
    #[test]
    fn cache_reuses_ranking_and_invalidates_for_queries_corpus_and_recency() {
        let notes = [note("A.md"), note("B.md")];
        let mut cache = SwitcherCache::default();
        let revision = IndexRevision::default();
        let first = cache.matches(&notes, revision.clone(), "", &notes[1..]);
        assert_eq!(first[0], notes[1]);
        assert!(Arc::ptr_eq(
            &first,
            &cache.matches(&notes, revision.clone(), "", &notes[1..])
        ));
        let reordered = cache.matches(&notes, revision.clone(), "", &notes[..1]);
        assert!(!Arc::ptr_eq(&first, &reordered));
        assert_eq!(reordered[0], notes[0]);
        let filtered = cache.matches(&notes, revision, "b", &[]);
        assert_eq!(&**filtered, &notes[1..]);
        assert!(!Arc::ptr_eq(
            &filtered,
            &cache.matches(&notes, IndexRevision::default(), "b", &[])
        ));
    }
    #[test]
    fn ranking_is_bounded_stable_and_exact_title_creation_checks_all_notes() {
        let notes: Vec<_> = (0..100).map(|i| note(&format!("{i:03}/Plan.md"))).collect();
        let matches = rank(&notes, "Plan.md", &[]);
        assert_eq!(matches.len(), MAX_RESULTS);
        assert_eq!(&*matches, &notes[..MAX_RESULTS]);
        assert!(matches.has_exact_title);
        let dotted = [note("Plan.md.markdown.md")];
        assert!(rank(&dotted, "Plan.md.markdown", &[]).has_exact_title);
        assert!(!rank(&[note("Plan.markdown")], "Plan.markdown", &[]).has_exact_title);
        let mut recent = vec![note("missing.md"), notes[99].clone(), notes[99].clone()];
        remember_recent(&mut recent, notes[50].clone());
        let matches = rank(&notes, "", &recent);
        assert_eq!(&matches[..2], &[notes[50].clone(), notes[99].clone()]);
    }
    #[test]
    fn exact_titles_and_unicode_subsequences_keep_their_ranking() {
        let notes = [
            note("Archive/Planning.md"),
            note("Work/Plan.md"),
            note("Projects/Launch Plan Review.md"),
        ];
        assert_eq!(rank(&notes, "plan", &[])[0], notes[1]);
        assert!(score("wkpn", "Work/Plan.md").is_some());
        assert!(score("zzq", "Work/Plan.md").is_none());
        assert!(score("é文", "Café/文.md").is_some());
    }
}
