//! In-memory filename and full-text search.
//!
//! Documents are indexed when a workspace opens and replaced when a note is
//! saved. Queries are debounced by the UI; this layer is synchronous and
//! allocation-light so a search over 10,000 notes stays interactive.

pub mod find;

use std::collections::BTreeMap;
use std::ops::Range;

use crate::notes::NoteId;

/// One ranked search result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchHit {
    pub note: NoteId,
    pub title: String,
    pub score: i64,
    /// A single line of context, shortened around the first match.
    pub snippet: String,
    /// The matched byte range inside `snippet`, if the match is in the body.
    pub match_range: Range<usize>,
    /// How many times the query terms occur in the body (capped for scoring).
    pub matches: usize,
    /// Whether every query term occurs in the note title.
    pub title_match: bool,
}

#[derive(Clone, Debug)]
struct Document {
    title: String,
    title_lower: String,
    text: String,
    text_lower: String,
    tags: Vec<String>,
}

impl Document {
    fn new(title: &str, text: &str) -> Self {
        Self {
            title: title.to_string(),
            title_lower: title.to_lowercase(),
            text: text.to_string(),
            text_lower: text.to_lowercase(),
            tags: crate::tags::extract_tags(text),
        }
    }

    fn snippet(&self, terms: &[String]) -> (String, Range<usize>) {
        let Some((position, length)) = first_match(&self.text_lower, terms) else {
            return (
                self.text
                    .lines()
                    .find(|line| !line.trim().is_empty())
                    .map(|line| shorten(line.trim(), 140))
                    .unwrap_or_default(),
                0..0,
            );
        };
        let source_range = map_folded_range(&self.text, position, length);
        snippet_around(
            &self.text,
            source_range.start,
            source_range.end - source_range.start,
        )
    }
}

/// The searchable corpus for one workspace.
#[derive(Clone, Debug, Default)]
pub struct SearchIndex {
    docs: BTreeMap<NoteId, Document>,
}

impl SearchIndex {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.docs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.docs.is_empty()
    }

    pub fn contains(&self, note: &NoteId) -> bool {
        self.docs.contains_key(note)
    }

    /// Insert or replace a note.
    pub fn insert(&mut self, note: NoteId, title: &str, text: &str) {
        self.docs.insert(note, Document::new(title, text));
    }

    pub fn remove(&mut self, note: &NoteId) -> bool {
        self.docs.remove(note).is_some()
    }

    pub fn clear(&mut self) {
        self.docs.clear();
    }

    /// Find notes matching all terms and filters, ranked by title relevance and
    /// body frequency. Quotes group phrases; `-term` excludes title/body matches,
    /// while `title:term` and `path:term` restrict the matching field.
    pub fn search(&self, query: &str, limit: usize) -> Vec<SearchHit> {
        let query = SearchQuery::parse(query);
        if query.is_empty() || limit == 0 {
            return Vec::new();
        }
        let terms = &query.terms;
        // First pass: cheaply score every matching doc without building snippets.
        let mut candidates: Vec<(i64, NoteId, String, usize, bool)> = Vec::new();
        for (note, doc) in &self.docs {
            if !query.matches_filters(note, doc) {
                continue;
            }
            let mut score = 0i64;
            let mut body_matches = 0usize;
            let mut matches_all = true;
            for term in terms {
                let title_count = doc.title_lower.matches(term.as_str()).count();
                let body_count = doc.text_lower.matches(term.as_str()).count();
                if title_count == 0 && body_count == 0 {
                    matches_all = false;
                    break;
                }
                if doc.title_lower == *term {
                    score += 1_200;
                } else if doc.title_lower.starts_with(term.as_str()) {
                    score += 700;
                } else if title_has_word(&doc.title_lower, term) {
                    score += 500;
                } else if title_count > 0 {
                    score += 300;
                }
                score += (body_count.min(8) as i64) * 20;
                body_matches += body_count;
            }
            if !matches_all {
                continue;
            }
            let title_match = (!terms.is_empty() || !query.title_terms.is_empty())
                && terms
                    .iter()
                    .all(|term| doc.title_lower.contains(term.as_str()));
            if title_match {
                score += 200;
            }
            candidates.push((
                score,
                note.clone(),
                doc.title.clone(),
                body_matches,
                title_match,
            ));
        }
        // Sort and keep only the top `limit` before building snippets.
        candidates.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| a.2.to_lowercase().cmp(&b.2.to_lowercase()))
                .then_with(|| a.1.cmp(&b.1))
        });
        candidates.truncate(limit);

        let mut hits = Vec::with_capacity(candidates.len());
        for (score, note, title, body_matches, title_match) in candidates {
            let doc = self.docs.get(&note).unwrap();
            let (snippet, match_range) = doc.snippet(terms);
            hits.push(SearchHit {
                note,
                title,
                score,
                snippet,
                match_range,
                matches: body_matches,
                title_match,
            });
        }
        hits
    }
}

#[derive(Default)]
struct SearchQuery {
    terms: Vec<String>,
    excluded_terms: Vec<String>,
    title_terms: Vec<String>,
    path_terms: Vec<String>,
    tags: Vec<String>,
    excluded_tags: Vec<String>,
}

impl SearchQuery {
    fn parse(input: &str) -> Self {
        let mut query = Self::default();
        let mut token = String::new();
        let mut quoted = false;
        let mut token_quoted = false;
        let mut token_unquoted = false;
        for ch in input.chars() {
            if ch == '"' {
                quoted = !quoted;
            } else if ch.is_whitespace() && !quoted {
                query.push_token(&token, token_quoted && !token_unquoted);
                token.clear();
                token_quoted = false;
                token_unquoted = false;
            } else {
                if quoted {
                    token_quoted = true;
                } else {
                    token_unquoted = true;
                }
                token.push(ch);
            }
        }
        // An unfinished quote keeps the remaining phrase searchable while typing.
        query.push_token(&token, token_quoted && !token_unquoted);
        query
    }

    fn push_token(&mut self, token: &str, fully_quoted: bool) {
        let token = token.to_lowercase();
        if fully_quoted && !token.is_empty() {
            self.terms.push(token);
            return;
        }
        if let Some(value) = token.strip_prefix("-tag:") {
            let value = value.trim_start_matches('#');
            if !value.is_empty() {
                self.excluded_tags.push(value.to_string());
            }
            return;
        }
        if let Some(value) = token.strip_prefix("tag:") {
            let value = value.trim_start_matches('#');
            if !value.is_empty() {
                self.tags.push(value.to_string());
            }
            return;
        }
        let (target, value) = if let Some(value) = token.strip_prefix('-') {
            (&mut self.excluded_terms, value)
        } else if let Some(value) = token.strip_prefix("title:") {
            (&mut self.title_terms, value)
        } else if let Some(value) = token.strip_prefix("path:") {
            if !value.is_empty() {
                self.path_terms.push(value.replace('\\', "/"));
            }
            return;
        } else {
            (&mut self.terms, token.as_str())
        };
        if !value.is_empty() {
            target.push(value.to_string());
        }
    }

    fn is_empty(&self) -> bool {
        self.terms.is_empty()
            && self.excluded_terms.is_empty()
            && self.title_terms.is_empty()
            && self.path_terms.is_empty()
            && self.tags.is_empty()
            && self.excluded_tags.is_empty()
    }

    fn matches_filters(&self, note: &NoteId, doc: &Document) -> bool {
        self.tags.iter().all(|tag| doc.tags.contains(tag))
            && self.excluded_tags.iter().all(|tag| !doc.tags.contains(tag))
            && self.excluded_terms.iter().all(|term| {
                !doc.title_lower.contains(term.as_str()) && !doc.text_lower.contains(term.as_str())
            })
            && self
                .title_terms
                .iter()
                .all(|term| doc.title_lower.contains(term.as_str()))
            && (self.path_terms.is_empty() || {
                let path = note.key();
                self.path_terms
                    .iter()
                    .all(|term| path.contains(term.as_str()))
            })
    }
}

fn title_has_word(title: &str, term: &str) -> bool {
    title
        .split(|ch: char| !(ch.is_alphanumeric() || ch == '_' || ch == '-'))
        .any(|word| word == term)
}

fn first_match(text: &str, terms: &[String]) -> Option<(usize, usize)> {
    terms
        .iter()
        .filter_map(|term| {
            text.find(term.as_str())
                .map(|position| (position, term.len()))
        })
        .min_by_key(|(position, _)| *position)
}

/// Map a byte range in the lowercased text back to the corresponding range
/// in the original text.
///
/// Lowercasing can change a character's byte length (e.g. `İ` expands), so
/// the folded and original boundaries may differ even when total lengths
/// coincide. Walking per-char folded lengths aligns the two; whole-string
/// vs per-char lowercasing differs only for final sigma, which has the
/// same byte length either way, so folded lengths stay aligned.
fn map_folded_range(text: &str, folded_start: usize, folded_len: usize) -> Range<usize> {
    let folded_end = folded_start.saturating_add(folded_len);
    let mut folded_pos = 0usize;
    let mut start: Option<usize> = None;
    let mut end: Option<usize> = None;
    for (index, ch) in text.char_indices() {
        let folded_char_len: usize = ch.to_lowercase().map(|c| c.len_utf8()).sum();
        let char_folded_start = folded_pos;
        let char_folded_end = folded_pos + folded_char_len;
        folded_pos = char_folded_end;
        if char_folded_end > folded_start && char_folded_start < folded_end {
            if start.is_none() {
                start = Some(index);
            }
            end = Some(index + ch.len_utf8());
        }
    }
    match (start, end) {
        (Some(start), Some(end)) => start..end,
        _ => {
            let clamped = folded_start.min(text.len());
            let mut pos = clamped;
            while pos > 0 && !text.is_char_boundary(pos) {
                pos -= 1;
            }
            pos..pos
        }
    }
}

/// Take the line containing the match and keep a readable window around it.
fn snippet_around(text: &str, position: usize, length: usize) -> (String, Range<usize>) {
    let line_start = text[..position]
        .rfind('\n')
        .map(|index| index + 1)
        .unwrap_or(0);
    let line_end = text[position..]
        .find('\n')
        .map(|index| position + index)
        .unwrap_or(text.len());
    let line = &text[line_start..line_end];
    let match_start = position - line_start;
    let match_end = (match_start + length).min(line.len());

    let before = 64;
    let after = 96;
    let mut start = match_start.saturating_sub(before);
    while start > 0 && !line.is_char_boundary(start) {
        start -= 1;
    }
    let mut end = (match_end + after).min(line.len());
    while end < line.len() && !line.is_char_boundary(end) {
        end += 1;
    }
    let prefix = if start > 0 { "…" } else { "" };
    let suffix = if end < line.len() { "…" } else { "" };
    let snippet = format!("{prefix}{}{suffix}", &line[start..end]);
    let offset = prefix.len() + (match_start - start);
    (snippet, offset..offset + (match_end - match_start))
}

fn shorten(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(path: &str) -> NoteId {
        NoteId::parse(path).unwrap()
    }

    fn index(notes: &[(&str, &str)]) -> SearchIndex {
        let mut index = SearchIndex::new();
        for (path, text) in notes {
            let note = note(path);
            let title = note.title();
            index.insert(note, &title, text);
        }
        index
    }

    #[test]
    fn tag_filters_use_semantic_tags_and_support_exclusion() {
        let mut index = index(&[
            ("A.md", "---\ntags: [work]\n---\n#active"),
            ("B.md", "work in prose `#work`"),
            ("C.md", "#work #archive"),
        ]);
        let hits = index.search("tag:work -tag:archive", 10);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].note, note("A.md"));
        assert_eq!(index.search("tag:#WORK", 10).len(), 2);
        index.insert(note("A.md"), "A", "no tags");
        assert_eq!(index.search("tag:work -tag:archive", 10).len(), 0);
    }

    #[test]
    fn tag_filters_ignore_frontmatter_tag_comments() {
        let index = index(&[
            ("A.md", "---\ntags: [red, blue] # comment\n---\nbody"),
            ("B.md", "---\ntags:\n  - green # note\n---\nbody"),
        ]);
        assert_eq!(index.search("tag:blue", 10).len(), 1);
        assert_eq!(index.search("tag:green", 10).len(), 1);
        assert!(index.search("tag:comment", 10).is_empty());
        assert!(index.search("tag:note", 10).is_empty());
    }

    #[test]
    fn tag_filters_handle_unicode_nested_and_combining_tags() {
        let index = index(&[
            ("A.md", "#café #東京 #naïve/東京 #cafe\u{301}"),
            ("B.md", "`#café` \\#東京"),
        ]);
        assert_eq!(index.search("tag:café", 10).len(), 1);
        assert_eq!(index.search("tag:東京", 10).len(), 1);
        assert_eq!(index.search("tag:naïve/東京", 10).len(), 1);
        assert_eq!(index.search("tag:cafe\u{301}", 10).len(), 1);
        assert!(index.search("tag:caf", 10).is_empty());
    }

    #[test]
    fn finds_body_matches_case_insensitively() {
        let index = index(&[("A.md", "The NODUS graph is local."), ("B.md", "unrelated")]);
        let hits = index.search("nodus", 10);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].note, note("A.md"));
        assert!(hits[0].snippet.contains("NODUS"));
        assert_eq!(&hits[0].snippet[hits[0].match_range.clone()], "NODUS");
    }

    #[test]
    fn title_matches_rank_above_body_matches() {
        let index = index(&[
            ("Graph.md", "A note about edges."),
            ("Notes.md", "The graph is mentioned here."),
        ]);
        let hits = index.search("graph", 10);
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].note, note("Graph.md"));
        assert!(hits[0].title_match);
        assert!(!hits[1].title_match);
    }

    #[test]
    fn all_terms_must_match() {
        let index = index(&[("A.md", "local first knowledge"), ("B.md", "local only")]);
        let hits = index.search("local knowledge", 10);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].note, note("A.md"));
    }

    #[test]
    fn quoted_phrases_require_adjacent_words_and_keep_snippet_range() {
        let index = index(&[
            ("A.md", "A Local First workspace"),
            ("B.md", "local knowledge comes first"),
        ]);
        let hits = index.search("\"local first\"", 10);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].note, note("A.md"));
        assert_eq!(&hits[0].snippet[hits[0].match_range.clone()], "Local First");
        assert_eq!(index.search("\"local first", 10)[0].note, note("A.md"));
    }

    #[test]
    fn fully_quoted_operators_match_literally() {
        let index = index(&[(
            "A.md",
            "literal tag:work and title:draft and path:here -draft",
        )]);
        assert_eq!(index.search("\"tag:work\"", 10).len(), 1);
        assert_eq!(index.search("\"title:draft\"", 10).len(), 1);
        assert_eq!(index.search("\"path:here\"", 10).len(), 1);
        assert_eq!(index.search("\"-draft\"", 10).len(), 1);
        assert!(index.search("tag:work", 10).is_empty());
        assert!(index.search("title:draft -draft", 10).is_empty());
    }

    #[test]
    fn path_and_title_filters_combine_with_body_terms() {
        let index = index(&[
            ("Projects/Team Notes.md", "release ready"),
            ("Archive/Team Notes.md", "release ready"),
            ("Projects/Other.md", "release ready"),
            ("Projects/Draft Team Notes.md", "unrelated"),
        ]);
        let hits = index.search("release path:PROJECTS/ title:\"team notes\"", 10);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].note, note("Projects/Team Notes.md"));
    }

    #[test]
    fn filter_only_queries_and_windows_paths_work() {
        let index = index(&[
            ("Project Notes/Design/Plan.md", "ready"),
            ("Project Notes/Draft.md", "draft"),
            ("Archive/Plan.md", "old"),
        ]);
        let hits = index.search("path:\"project notes\\design\"", 10);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].note, note("Project Notes/Design/Plan.md"));
        let hits = index.search("path:\"Project Notes\"", 10);
        assert_eq!(hits.len(), 2);
        let hits = index.search("title:draft", 10);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].note, note("Project Notes/Draft.md"));
    }

    #[test]
    fn exclusions_match_titles_bodies_and_phrases() {
        let index = index(&[
            ("Ready.md", "release approved"),
            ("Draft.md", "release approved"),
            ("Review.md", "release draft pending"),
            ("Waiting.md", "release needs review"),
        ]);
        let hits = index.search("release -draft -\"needs review\"", 10);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].note, note("Ready.md"));
        let hits = index.search("-release", 10);
        assert!(hits.is_empty());
        assert_eq!(index.search("-draft", 10).len(), 2);
    }

    #[test]
    fn query_terms_are_never_silently_truncated() {
        let index = index(&[("A.md", "one two three four five six seven eight")]);
        assert_eq!(
            index
                .search("one two three four five six seven eight", 10)
                .len(),
            1
        );
        assert!(
            index
                .search("one two three four five six seven eight missing", 10)
                .is_empty()
        );
    }

    #[test]
    fn empty_operators_are_ignored_and_unknown_operators_are_literal() {
        let index = index(&[("A.md", "status:ready")]);
        assert!(index.search("title: path: - \"\"", 10).is_empty());
        assert_eq!(index.search("status:ready", 10)[0].note, note("A.md"));
    }

    #[test]
    fn snippets_include_context_and_ellipses() {
        let text = format!(
            "{} needle sits here in a long line of text. {}",
            "x".repeat(100),
            "y".repeat(100)
        );
        let index = index(&[("A.md", &text)]);
        let hits = index.search("needle", 10);
        assert_eq!(hits.len(), 1);
        assert!(hits[0].snippet.starts_with('…'));
        assert!(hits[0].snippet.ends_with('…'));
        assert_eq!(&hits[0].snippet[hits[0].match_range.clone()], "needle");
    }

    #[test]
    fn updates_replace_stale_content() {
        let mut index = index(&[("A.md", "alpha")]);
        assert_eq!(index.search("alpha", 10).len(), 1);
        let note = note("A.md");
        index.insert(note.clone(), "A", "beta");
        assert!(index.search("alpha", 10).is_empty());
        assert_eq!(index.search("beta", 10).len(), 1);
        assert!(index.remove(&note));
        assert!(index.search("beta", 10).is_empty());
    }

    #[test]
    fn empty_queries_and_zero_limits_return_nothing() {
        let index = index(&[("A.md", "text")]);
        assert!(index.search("", 10).is_empty());
        assert!(index.search("   ", 10).is_empty());
        assert!(index.search("text", 0).is_empty());
    }

    #[test]
    fn unicode_queries_do_not_panic() {
        let index = index(&[("Über.md", "Über alles")]);
        let hits = index.search("über", 10);
        assert_eq!(hits.len(), 1);
        assert_eq!(&hits[0].snippet[hits[0].match_range.clone()], "Über");
    }

    #[test]
    fn snippet_maps_unicode_case_expansions_back_to_source() {
        let index = index(&[("n.md", "İİXK"), ("m.md", "ABC İdef")]);
        let hits = index.search("x", 10);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].note, note("n.md"));
        assert_eq!(&hits[0].snippet[hits[0].match_range.clone()], "X");
        assert_eq!(hits[0].match_range, 4..5);
        let hits = index.search("abc", 10);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].note, note("m.md"));
        assert_eq!(&hits[0].snippet[hits[0].match_range.clone()], "ABC");
    }

    #[test]
    fn filename_search_matches_partial_titles() {
        let index = index(&[("Meeting notes.md", "nothing")]);
        let hits = index.search("meet", 10);
        assert_eq!(hits.len(), 1);
        assert!(hits[0].title_match);
        assert_eq!(hits[0].match_range, 0..0, "no body match");
    }

    #[test]
    fn results_are_capped() {
        let notes: Vec<(String, String)> = (0..20)
            .map(|index| (format!("Note {index}.md"), "shared term".to_string()))
            .collect();
        let mut search = SearchIndex::new();
        for (path, text) in &notes {
            let note = NoteId::parse(path).unwrap();
            let title = note.title();
            search.insert(note, &title, text);
        }
        assert_eq!(search.search("shared", 5).len(), 5);
        assert_eq!(search.len(), 20);
    }
}
