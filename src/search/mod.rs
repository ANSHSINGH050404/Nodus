//! In-memory filename and full-text search.
//!
//! Documents are indexed when a workspace opens and replaced when a note is
//! saved. Queries are debounced by the UI; this layer is synchronous and
//! allocation-light so a search over 10,000 notes stays interactive.

mod expression;
pub mod find;

use std::collections::HashMap;
use std::ops::Range;
use std::sync::{Arc, OnceLock};

use crate::notes::NoteId;

fn fold_search(text: &str) -> String {
    text.to_lowercase().replace('ς', "σ")
}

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
    text: Arc<str>,
    text_lower: Arc<OnceLock<String>>,
    tags: Vec<String>,
}

impl Document {
    fn from_title(title: String, text: Arc<str>, tags: &[String]) -> Self {
        let title_lower = fold_search(&title);
        Self {
            title,
            title_lower,
            text_lower: Arc::default(),
            text,
            tags: tags.iter().map(|tag| fold_search(tag)).collect(),
        }
    }

    fn from_parts(title: &str, text: Arc<str>, tags: &[String]) -> Self {
        Self::from_title(title.to_string(), text, tags)
    }

    fn new(title: &str, text: &str) -> Self {
        let tags = crate::tags::extract_tags(text);
        Self::from_parts(title, Arc::from(text), &tags)
    }

    fn folded_text(&self) -> &str {
        self.text_lower.get_or_init(|| fold_search(&self.text))
    }

    fn snippet(&self, terms: &[String]) -> (String, Range<usize>) {
        let matched = if terms.is_empty() {
            None
        } else {
            first_match(self.folded_text(), terms)
        };
        let Some((position, length)) = matched else {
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
    docs: HashMap<NoteId, Document>,
}

impl SearchIndex {
    pub fn new() -> Self {
        Self::default()
    }

    /// Build documents for a workspace index while sharing its stored source
    /// text and pre-extracted tags.
    pub(crate) fn from_shared(
        notes: &[(NoteId, Arc<str>)],
        tags_by_note: &HashMap<NoteId, Vec<String>>,
    ) -> Self {
        const PARALLEL_THRESHOLD: usize = 32;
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
            let mut docs = HashMap::with_capacity(notes.len());
            for (note, text) in notes {
                let tags = tags_by_note.get(note).map(Vec::as_slice).unwrap_or(&[]);
                docs.insert(
                    note.clone(),
                    Document::from_title(note.title(), text.clone(), tags),
                );
            }
            return Self { docs };
        }
        let mut built: Vec<Option<(NoteId, Document)>> = (0..notes.len()).map(|_| None).collect();
        let chunk_size = notes.len().div_ceil(workers);
        std::thread::scope(|scope| {
            for (note_chunk, built_chunk) in
                notes.chunks(chunk_size).zip(built.chunks_mut(chunk_size))
            {
                scope.spawn(move || {
                    for ((note, text), slot) in note_chunk.iter().zip(built_chunk.iter_mut()) {
                        let tags = tags_by_note.get(note).map(Vec::as_slice).unwrap_or(&[]);
                        *slot = Some((
                            note.clone(),
                            Document::from_title(note.title(), text.clone(), tags),
                        ));
                    }
                });
            }
        });
        let mut docs = HashMap::with_capacity(notes.len());
        for (note, document) in built.into_iter().map(|slot| slot.expect("built document")) {
            docs.insert(note, document);
        }
        Self { docs }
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

    /// Insert or replace a note whose source text is already shared and whose
    /// tags were extracted with the workspace index.
    pub(crate) fn insert_shared(
        &mut self,
        note: NoteId,
        title: &str,
        text: Arc<str>,
        tags: &[String],
    ) {
        self.docs
            .insert(note, Document::from_parts(title, text, tags));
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
        self.search_page(query, 0, limit)
    }

    /// A stable ranked page. Callers must discard pages when the corpus changes.
    pub fn search_page(&self, query: &str, offset: usize, limit: usize) -> Vec<SearchHit> {
        if let Some(expression) = expression::Expression::parse(query) {
            return self.search_expression(&expression, offset, limit);
        }
        let query = SearchQuery::parse(query);
        if query.is_empty() || limit == 0 {
            return Vec::new();
        }
        let terms = &query.terms;
        let snippet_terms: Vec<_> = terms.iter().chain(&query.content_terms).cloned().collect();
        // First pass: cheaply score every matching doc without building snippets.
        let mut candidates: Vec<(i64, &NoteId, &Document, usize, bool)> = Vec::new();
        for (note, doc) in &self.docs {
            if !query.matches_filters(note, doc) {
                continue;
            }
            let mut score = 0i64;
            let mut body_matches = 0usize;
            let mut matches_all = true;
            for term in terms {
                let title_count = doc.title_lower.matches(term.as_str()).count();
                let body_count = doc.folded_text().matches(term.as_str()).count();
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
            candidates.push((score, note, doc, body_matches, title_match));
        }
        // Sort and keep only the top `limit` before building snippets.
        candidates.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| a.2.title_lower.cmp(&b.2.title_lower))
                .then_with(|| a.1.cmp(b.1))
        });
        candidates.truncate(offset.saturating_add(limit));

        let mut hits = Vec::with_capacity(candidates.len().saturating_sub(offset));
        for (score, note, doc, body_matches, title_match) in candidates.into_iter().skip(offset) {
            let (snippet, match_range) = doc.snippet(&snippet_terms);
            hits.push(SearchHit {
                note: note.clone(),
                title: doc.title.clone(),
                score,
                snippet,
                match_range,
                matches: body_matches,
                title_match,
            });
        }
        hits
    }

    fn search_expression(
        &self,
        expression: &expression::Expression,
        offset: usize,
        limit: usize,
    ) -> Vec<SearchHit> {
        if limit == 0 {
            return Vec::new();
        }
        let mut candidates = Vec::new();
        for (note, doc) in &self.docs {
            let Some(query) = expression.resolve(note, doc) else {
                continue;
            };
            if let Some((score, matches, title_match)) = query.rank(note, doc) {
                candidates.push((score, note, doc, matches, title_match, query));
            }
        }
        candidates.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| a.2.title_lower.cmp(&b.2.title_lower))
                .then_with(|| a.1.cmp(b.1))
        });
        candidates
            .into_iter()
            .skip(offset)
            .take(limit)
            .map(|(score, note, doc, matches, title_match, query)| {
                let terms: Vec<_> = query.terms.into_iter().chain(query.content_terms).collect();
                let (snippet, match_range) = doc.snippet(&terms);
                SearchHit {
                    note: note.clone(),
                    title: doc.title.clone(),
                    score,
                    snippet,
                    match_range,
                    matches,
                    title_match,
                }
            })
            .collect()
    }
}

#[derive(Clone, Default)]
struct SearchQuery {
    terms: Vec<String>,
    excluded_terms: Vec<String>,
    title_terms: Vec<String>,
    path_terms: Vec<String>,
    file_terms: Vec<String>,
    excluded_file_terms: Vec<String>,
    content_terms: Vec<String>,
    excluded_content_terms: Vec<String>,
    tags: Vec<String>,
    excluded_tags: Vec<String>,
}

impl SearchQuery {
    fn extend(&mut self, other: Self) {
        self.terms.extend(other.terms);
        self.excluded_terms.extend(other.excluded_terms);
        self.title_terms.extend(other.title_terms);
        self.path_terms.extend(other.path_terms);
        self.file_terms.extend(other.file_terms);
        self.excluded_file_terms.extend(other.excluded_file_terms);
        self.content_terms.extend(other.content_terms);
        self.excluded_content_terms
            .extend(other.excluded_content_terms);
        self.tags.extend(other.tags);
        self.excluded_tags.extend(other.excluded_tags);
    }

    fn rank(&self, note: &NoteId, doc: &Document) -> Option<(i64, usize, bool)> {
        if self.is_empty() || !self.matches_filters(note, doc) {
            return None;
        }
        let mut score = 0;
        let mut matches = 0;
        for term in &self.terms {
            let title_count = doc.title_lower.matches(term.as_str()).count();
            let body_count = doc.folded_text().matches(term.as_str()).count();
            if title_count == 0 && body_count == 0 {
                return None;
            }
            score += if doc.title_lower == *term {
                1_200
            } else if doc.title_lower.starts_with(term.as_str()) {
                700
            } else if title_has_word(&doc.title_lower, term) {
                500
            } else if title_count > 0 {
                300
            } else {
                0
            };
            score += (body_count.min(8) as i64) * 20;
            matches += body_count;
        }
        let title_match = (!self.terms.is_empty() || !self.title_terms.is_empty())
            && self.terms.iter().all(|term| doc.title_lower.contains(term));
        if title_match {
            score += 200;
        }
        Some((score, matches, title_match))
    }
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
        let token = fold_search(token);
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
        let (target, value) = if let Some(value) = token.strip_prefix("-file:") {
            (&mut self.excluded_file_terms, value)
        } else if let Some(value) = token.strip_prefix("-content:") {
            (&mut self.excluded_content_terms, value)
        } else if let Some(value) = token.strip_prefix("file:") {
            (&mut self.file_terms, value)
        } else if let Some(value) = token.strip_prefix("content:") {
            (&mut self.content_terms, value)
        } else if let Some(value) = token.strip_prefix('-') {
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
            && self.file_terms.is_empty()
            && self.excluded_file_terms.is_empty()
            && self.content_terms.is_empty()
            && self.excluded_content_terms.is_empty()
            && self.tags.is_empty()
            && self.excluded_tags.is_empty()
    }

    fn matches_filters(&self, note: &NoteId, doc: &Document) -> bool {
        self.content_terms
            .iter()
            .all(|term| doc.folded_text().contains(term.as_str()))
            && self
                .excluded_content_terms
                .iter()
                .all(|term| !doc.folded_text().contains(term.as_str()))
            && ((self.file_terms.is_empty() && self.excluded_file_terms.is_empty()) || {
                let key = note.key();
                let filename = fold_search(key.rsplit('/').next().unwrap_or(&key));
                self.file_terms
                    .iter()
                    .all(|term| filename.contains(term.as_str()))
                    && self
                        .excluded_file_terms
                        .iter()
                        .all(|term| !filename.contains(term.as_str()))
            })
            && self.tags.iter().all(|tag| doc.tags.contains(tag))
            && self.excluded_tags.iter().all(|tag| !doc.tags.contains(tag))
            && self.excluded_terms.iter().all(|term| {
                !doc.title_lower.contains(term.as_str())
                    && !doc.folded_text().contains(term.as_str())
            })
            && self
                .title_terms
                .iter()
                .all(|term| doc.title_lower.contains(term.as_str()))
            && (self.path_terms.is_empty() || {
                let path = fold_search(&note.key());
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

/// Locate the first positive body term in current source text. Filters and
/// excluded terms do not select text. Recomputing against the editor keeps
/// navigation correct when an indexed note has unsaved edits.
pub fn body_match(text: &str, query: &str) -> Option<Range<usize>> {
    let anonymous = NoteId::parse("Untitled.md").expect("valid placeholder note");
    body_match_for_note(text, query, &anonymous)
}

/// Resolve boolean branches against this note's current title, path and tags.
/// Non-boolean navigation retains the positive-term behavior of body_match.
pub fn body_match_for_note(text: &str, query: &str, note: &NoteId) -> Option<Range<usize>> {
    let query = if let Some(expression) = expression::Expression::parse(query) {
        expression.resolve(note, &Document::new(&note.title(), text))?
    } else {
        SearchQuery::parse(query)
    };
    let terms: Vec<_> = query.terms.into_iter().chain(query.content_terms).collect();
    if terms.is_empty() {
        return None;
    }
    let folded = fold_search(text);
    let (start, length) = first_match(&folded, &terms)?;
    Some(map_folded_range(text, start, length))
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
        if folded_pos >= folded_end {
            break;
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

    #[test]
    fn field_filters_restrict_matches_and_preserve_body_ranges() {
        let index = index(&[
            ("Projects/Meeting Notes.md", "CAFÉ release #work"),
            ("Cafe.md", "Meeting Notes.md #work"),
            ("Other.md", "unrelated #archive"),
        ]);
        let hits = index.search("file:\"MEETING NOTES.md\" content:café tag:work", 10);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].note, note("Projects/Meeting Notes.md"));
        assert_eq!(&hits[0].snippet[hits[0].match_range.clone()], "CAFÉ");
        assert!(index.search("content:cafe", 10).is_empty());
        assert!(index.search("file:Projects", 10).is_empty());
        assert_eq!(index.search("-file:other.md -content:café", 10).len(), 1);
        assert_eq!(
            index
                .search("path:Projects file:.md content:release", 10)
                .len(),
            1
        );
        assert_eq!(body_match("CAFÉ release", "content:café"), Some(0..5));
    }

    #[test]
    fn boolean_groups_have_required_filters_stable_pages_and_literal_operators() {
        let index = index(&[
            ("A.md", "design #work"),
            ("B.md", "research #work"),
            ("C.md", "design draft #work"),
            ("D.md", "design research #home"),
            ("E.md", "OR (literal)"),
        ]);
        let hits = index.search("(design OR research) tag:work -draft", 10);
        assert_eq!(
            hits.iter().map(|hit| hit.note.clone()).collect::<Vec<_>>(),
            vec![note("A.md"), note("B.md")]
        );
        assert_eq!(index.search("design OR research tag:home", 10).len(), 3);
        assert_eq!(index.search("(design OR research", 10).len(), 4);
        assert_eq!(index.search("(design OR", 10).len(), 3);
        assert_eq!(index.search("\"OR\"", 10).len(), 4); // work also contains the literal substring
        assert_eq!(index.search("\"(literal)\"", 10).len(), 1);
        let all = index.search("design OR research", 10);
        assert_eq!(all.len(), 4);
        assert_eq!(index.search_page("design OR research", 1, 2), all[1..3]);
        assert!(index.search(&"(".repeat(1000), 10).is_empty());
    }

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
    fn title_and_path_filters_leave_bodies_lazy_and_body_cache_survives_snapshots() {
        let mut index = index(&[("Projects/Plan.md", "body term"), ("Other.md", "elsewhere")]);
        assert_eq!(index.search("title:plan path:projects", 10).len(), 1);
        assert!(
            index
                .docs
                .values()
                .all(|doc| doc.text_lower.get().is_none())
        );
        assert_eq!(index.search("body", 10).len(), 1);
        let old = index.clone();
        assert!(Arc::ptr_eq(
            &index.docs[&note("Projects/Plan.md")].text_lower,
            &old.docs[&note("Projects/Plan.md")].text_lower
        ));
        index.insert(note("Projects/Plan.md"), "Plan", "replacement");
        assert!(
            index.docs[&note("Projects/Plan.md")]
                .text_lower
                .get()
                .is_none()
        );
        assert!(index.search("body", 10).is_empty());
        assert_eq!(old.search("body", 10).len(), 1);
        assert_eq!(index.search("replacement", 10).len(), 1);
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
    fn tied_scores_sort_by_lowercased_title_then_path() {
        let index = index(&[
            ("Z/Same.md", "needle"),
            ("A/Same.md", "needle"),
            ("b.md", "needle"),
        ]);
        let hits = index.search("needle", 10);
        let notes: Vec<&NoteId> = hits.iter().map(|hit| &hit.note).collect();
        assert_eq!(
            notes,
            vec![&note("b.md"), &note("A/Same.md"), &note("Z/Same.md"),]
        );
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

#[cfg(test)]
mod navigation_branch_tests {
    use super::*;
    #[test]
    fn navigation_uses_the_same_matching_branch_as_snippets() {
        let text = "cat dog #home";
        let note = NoteId::parse("Projects/A.md").unwrap();
        for query in [
            "(cat tag:work) OR dog",
            "(cat file:B.md) OR dog",
            "(cat title:B) OR dog",
            "(cat path:Elsewhere) OR dog",
        ] {
            let mut index = SearchIndex::new();
            index.insert(note.clone(), &note.title(), text);
            let hits = index.search(query, 10);
            assert_eq!(&hits[0].snippet[hits[0].match_range.clone()], "dog");
            assert_eq!(
                &text[body_match_for_note(text, query, &note).unwrap()],
                "dog"
            );
        }
        assert_eq!(body_match(text, "(cat tag:work) OR dog"), Some(4..7));
    }
}
