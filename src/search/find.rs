//! Literal in-note find used by the editor's Find and Replace modal.
//!
//! Matching is case-insensitive and Unicode-safe: matches are computed by
//! walking source characters, so the returned byte ranges always fall on valid
//! UTF-8 boundaries. The editor keeps the resulting ranges for highlighting and
//! selection; this module has no UI dependencies.

use std::ops::Range;
use std::sync::Arc;

/// One editor's literal Find results, shared with painting until its text
/// revision or query changes.
#[derive(Default)]
pub struct FindCache {
    revision: Option<u64>,
    query: String,
    matches: Arc<Vec<Range<usize>>>,
}

impl FindCache {
    pub fn matches(&mut self, text: &str, revision: u64, query: &str) -> Arc<Vec<Range<usize>>> {
        if self.revision != Some(revision) || self.query != query {
            self.matches = Arc::new(find_all(text, query));
            self.revision = Some(revision);
            query.clone_into(&mut self.query);
        }
        self.matches.clone()
    }
}

/// Return every non-overlapping, case-insensitive match of `query` in `text`.
///
/// An empty query produces no matches. Overlapping occurrences are skipped so
/// replacing match-by-match always makes forward progress.
pub fn find_all(text: &str, query: &str) -> Vec<Range<usize>> {
    let query: Vec<char> = query
        .chars()
        .flat_map(char::to_lowercase)
        .map(fold_sigma)
        .collect();
    if query.is_empty() || text.is_empty() {
        return Vec::new();
    }

    let mut matches = Vec::new();
    let mut offset = 0;
    while offset < text.len() {
        let slice = &text[offset..];
        if let Some(length) = match_prefix(slice, &query) {
            matches.push(offset..offset + length);
            offset += length.max(1);
        } else {
            offset += slice
                .chars()
                .next()
                .map(char::len_utf8)
                .unwrap_or(text.len() - offset);
        }
    }
    matches
}

/// Choose the next match index for a cursor, wrapping at the ends.
///
/// Forward search starts at the first match beginning at or after `cursor`;
/// backward search starts at the last match ending at or before `cursor`.
pub fn next_index(matches: &[Range<usize>], cursor: usize, forward: bool) -> Option<usize> {
    if matches.is_empty() {
        return None;
    }
    if forward {
        matches
            .iter()
            .position(|range| range.start >= cursor)
            .or(Some(0))
    } else {
        matches
            .iter()
            .rposition(|range| range.end <= cursor)
            .or(Some(matches.len() - 1))
    }
}

fn fold_sigma(ch: char) -> char {
    if ch == 'ς' { 'σ' } else { ch }
}

fn match_prefix(text: &str, query: &[char]) -> Option<usize> {
    let mut query_index = 0;
    let mut end = 0;
    for (offset, ch) in text.char_indices() {
        if query_index == query.len() {
            return Some(offset);
        }
        let mut folded = ch.to_lowercase();
        let mut consumed = 0;
        for lowered in folded.by_ref() {
            let lowered = fold_sigma(lowered);
            if query.get(query_index) != Some(&lowered) {
                return None;
            }
            query_index += 1;
            consumed += 1;
        }
        if consumed == 0 {
            return None;
        }
        end = offset + ch.len_utf8();
    }
    (query_index == query.len()).then_some(end)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn results_are_shared_until_the_query_or_source_revision_changes() {
        let mut cache = FindCache::default();
        let first = cache.matches("ΟΣ café ΟΣ", 1, "οσ");
        assert_eq!(*first, find_all("ΟΣ café ΟΣ", "οσ"));
        let repeated = cache.matches("ΟΣ café ΟΣ", 1, "οσ");
        assert!(Arc::ptr_eq(&first, &repeated));
        let edited = cache.matches("new ΟΣ café ΟΣ", 2, "οσ");
        assert!(!Arc::ptr_eq(&first, &edited));
        assert_eq!(*edited, find_all("new ΟΣ café ΟΣ", "οσ"));
        let query = cache.matches("new ΟΣ café ΟΣ", 2, "café");
        assert!(!Arc::ptr_eq(&edited, &query));
        assert_eq!(*query, find_all("new ΟΣ café ΟΣ", "café"));
        assert!(cache.matches("new ΟΣ café ΟΣ", 2, "").is_empty());
    }

    #[test]
    fn finds_case_insensitive_non_overlapping_matches() {
        assert_eq!(
            find_all("Hello hello HELLO", "hello"),
            vec![0..5, 6..11, 12..17]
        );
        assert_eq!(find_all("aaaa", "aa"), vec![0..2, 2..4]);
        assert_eq!(find_all("one", ""), Vec::<Range<usize>>::new());
    }

    #[test]
    fn handles_unicode_without_splitting_characters() {
        let text = "Café café";
        let matches = find_all(text, "CAFÉ");
        assert_eq!(matches, vec![0..5, 6..11]);
        for range in &matches {
            assert!(text.is_char_boundary(range.start));
            assert!(text.is_char_boundary(range.end));
        }
        assert_eq!(find_all("Aüber aüber", "aÜBER").len(), 2);
    }

    #[test]
    fn greek_final_and_medial_sigma_match_consistently() {
        assert_eq!(find_all("ΟΣ", "ΟΣ"), vec![0..4]);
        assert_eq!(find_all("ΟΣ", "ος"), vec![0..4]);
        assert_eq!(find_all("Ος", "οΣ"), vec![0..4]);
        assert_eq!(find_all("ΟΣΑ", "οσα"), vec![0..6]);
    }

    #[test]
    fn next_index_wraps_and_skips_the_active_match() {
        let matches = find_all("foo foo foo", "foo");
        assert_eq!(next_index(&matches, 0, true), Some(0));
        assert_eq!(next_index(&matches, 3, true), Some(1));
        assert_eq!(next_index(&matches, 11, true), Some(0));
        assert_eq!(next_index(&matches, 11, false), Some(2));
        assert_eq!(next_index(&matches, 3, false), Some(0));
        assert_eq!(next_index(&[], 0, true), None);
    }
}
