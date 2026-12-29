//! Literal in-note find used by the editor's Find and Replace modal.
//!
//! Matching is case-insensitive and Unicode-safe: matches are computed by
//! walking source characters, so the returned byte ranges always fall on valid
//! UTF-8 boundaries. The editor keeps the resulting ranges for highlighting and
//! selection; this module has no UI dependencies.

use std::ops::Range;
use std::sync::Arc;
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FindOptions {
    pub match_case: bool,
    pub whole_word: bool,
    pub regex: bool,
    /// Fixed source scope, independent of the currently highlighted match.
    pub selection: Option<Range<usize>>,
}

/// One editor's literal Find results, shared with painting until its text
/// revision or query changes.
#[derive(Default)]
pub struct FindCache {
    revision: Option<u64>,
    query: String,
    options: FindOptions,
    matches: Arc<Vec<Range<usize>>>,
    error: Option<String>,
}

impl FindCache {
    pub fn matches(&mut self, text: &str, revision: u64, query: &str) -> Arc<Vec<Range<usize>>> {
        self.matches_with_options(text, revision, query, &FindOptions::default())
    }

    pub fn matches_with_options(
        &mut self,
        text: &str,
        revision: u64,
        query: &str,
        options: &FindOptions,
    ) -> Arc<Vec<Range<usize>>> {
        if self.revision != Some(revision) || self.query != query || self.options != *options {
            let result = try_find(text, query, options);
            self.error = result.as_ref().err().cloned();
            self.matches = Arc::new(result.unwrap_or_default());
            self.revision = Some(revision);
            query.clone_into(&mut self.query);
            self.options = options.clone();
        }
        self.matches.clone()
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }
}

pub fn find_with_options(text: &str, query: &str, options: &FindOptions) -> Vec<Range<usize>> {
    try_find(text, query, options).unwrap_or_default()
}

pub fn try_find(
    text: &str,
    query: &str,
    options: &FindOptions,
) -> Result<Vec<Range<usize>>, String> {
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let matches = if options.regex {
        compile(query, options)?
            .find_iter(text)
            .map(|found| found.range())
            .collect()
    } else {
        find_all(text, query)
    };
    let scope = options
        .selection
        .as_ref()
        .map(|range| range.start.min(range.end)..range.start.max(range.end));
    let boundaries: Vec<_> = if options.whole_word {
        text.split_word_bound_indices()
            .map(|(offset, _)| offset)
            .chain(std::iter::once(text.len()))
            .collect()
    } else {
        Vec::new()
    };
    Ok(matches
        .into_iter()
        .filter(|range| {
            (options.regex || !options.match_case || &text[range.clone()] == query)
                && scope
                    .as_ref()
                    .is_none_or(|scope| range.start >= scope.start && range.end <= scope.end)
                && (!options.whole_word
                    || (boundaries.binary_search(&range.start).is_ok()
                        && boundaries.binary_search(&range.end).is_ok()))
        })
        .collect())
}

fn compile(query: &str, options: &FindOptions) -> Result<regex::Regex, String> {
    regex::RegexBuilder::new(query)
        .case_insensitive(!options.match_case)
        .size_limit(8 * 1024 * 1024)
        .build()
        .map_err(|error| error.to_string())
}

/// One replacement edit keeps Replace All atomic and undoable, including
/// variable-length capture expansion and zero-width matches.
pub fn replacement_edit(
    text: &str,
    query: &str,
    options: &FindOptions,
    ranges: &[Range<usize>],
    replacement: &str,
) -> Result<Option<(Range<usize>, String, usize)>, String> {
    let Some(first) = ranges.first() else {
        return Ok(None);
    };
    let regex = options.regex.then(|| compile(query, options)).transpose()?;
    let end = ranges.last().expect("nonempty ranges").end;
    let mut updated = String::new();
    let mut cursor = first.start;
    let mut changed = 0;
    for range in ranges {
        let original = text
            .get(range.clone())
            .ok_or("The note changed. Find again before replacing.")?;
        if range.start < cursor {
            return Err("Overlapping Find matches".into());
        }
        updated.push_str(&text[cursor..range.start]);
        let mut expanded = String::new();
        if let Some(regex) = &regex {
            let captures = regex
                .captures_at(text, range.start)
                .filter(|captures| captures.get(0).is_some_and(|found| found.range() == *range))
                .ok_or("The note changed. Find again before replacing.")?;
            captures.expand(replacement, &mut expanded);
        } else {
            expanded.push_str(replacement);
        }
        changed += usize::from(original != expanded);
        updated.push_str(&expanded);
        cursor = range.end;
    }
    Ok((changed > 0).then_some((first.start..end, updated, changed)))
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
    fn options_use_unicode_boundaries_case_and_fixed_reversed_scope() {
        let text = "Cat cat scatter café cafe\u{301} 東京";
        let mut options = FindOptions {
            match_case: true,
            whole_word: true,
            ..Default::default()
        };
        assert_eq!(find_with_options(text, "cat", &options), vec![4..7]);
        options.match_case = false;
        assert_eq!(find_with_options(text, "cat", &options), vec![0..3, 4..7]);
        assert!(find_with_options(text, "cafe", &options).is_empty());
        options.selection = Some(Range { start: 7, end: 4 });
        assert_eq!(find_with_options(text, "cat", &options), vec![4..7]);
        options.selection = Some(4..4);
        assert!(find_with_options(text, "cat", &options).is_empty());
    }

    #[test]
    fn regex_errors_captures_zero_width_unicode_and_undo() {
        use crate::notes::{EditKind, NoteBuffer};
        let options = FindOptions {
            regex: true,
            ..Default::default()
        };
        assert!(try_find("text", "[", &options).is_err());
        assert_eq!(
            find_with_options("a.b", ".", &FindOptions::default()),
            vec![1..2]
        );
        let mut buffer = NoteBuffer::new("é task-12 task-34");
        let original = buffer.text().to_string();
        let ranges = try_find(buffer.text(), r"task-(\d+)", &options).unwrap();
        let (range, text, count) =
            replacement_edit(buffer.text(), r"task-(\d+)", &options, &ranges, "id:${1}$$")
                .unwrap()
                .unwrap();
        assert_eq!(count, 2);
        buffer.replace_range(range, &text, EditKind::Replace);
        assert_eq!(buffer.text(), "é id:12$ id:34$");
        buffer.undo();
        assert_eq!(buffer.text(), original);
        let ranges = try_find("é", "^|$", &options).unwrap();
        assert_eq!(ranges, vec![0..0, 2..2]);
        assert_eq!(
            replacement_edit("é", "^|$", &options, &ranges, "!")
                .unwrap()
                .unwrap()
                .1,
            "!é!"
        );
    }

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
