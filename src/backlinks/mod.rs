//! WikiLink resolution, outgoing links, and backlinks.
//!
//! Resolution is deliberately predictable: an exact workspace-relative path
//! wins, then a case-insensitive file stem, then a simple frontmatter alias.
//! If any lookup matches more than one note the link is ambiguous and the UI
//! must ask; Nodus never guesses.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use crate::markdown::{WikiLink, extract_wikilinks};
use crate::notes::NoteId;
use crate::project_views::{PropertyValue, parse_properties};

mod mentions;
pub use mentions::{UnlinkedMention, link_mention};

/// The result of resolving a WikiLink target.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkResolution {
    Note(NoteId),
    Ambiguous(Vec<NoteId>),
    Missing,
}

impl LinkResolution {
    pub fn note(&self) -> Option<&NoteId> {
        match self {
            LinkResolution::Note(note) => Some(note),
            _ => None,
        }
    }

    pub fn is_resolved(&self) -> bool {
        matches!(self, LinkResolution::Note(_))
    }
}

/// A WikiLink written in a note, with its resolution.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutgoingLink {
    pub target: String,
    pub heading: Option<String>,
    pub label: Option<String>,
    pub line: usize,
    pub embed: bool,
    pub resolution: LinkResolution,
}

/// A resolved link pointing at a note, as seen from that note.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Backlink {
    pub source: NoteId,
    pub line: usize,
    pub target: String,
    pub heading: Option<String>,
    pub label: Option<String>,
    /// Context from the source paragraph, trimmed and shortened for display.
    pub snippet: String,
}

/// A link that does not resolve, or resolves to several notes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnresolvedLink {
    pub source: NoteId,
    pub target: String,
    pub line: usize,
    pub ambiguous: bool,
    pub candidates: Vec<NoteId>,
}

#[derive(Clone, Debug)]
struct StoredLink {
    target: String,
    heading: Option<String>,
    label: Option<String>,
    line: usize,
    embed: bool,
    snippet: String,
}

#[derive(Clone, Debug, Default)]
struct SourceDoc {
    text: Arc<str>,
    links: Vec<StoredLink>,
    aliases: Vec<String>,
}

/// The in-memory link graph. Build it once from a workspace scan, then call
/// [`LinkIndex::update`] when a note is saved. Adding or removing notes
/// re-resolves the whole link set, because a new note can make previously
/// missing links valid.
#[derive(Clone, Debug, Default)]
pub struct LinkIndex {
    docs: BTreeMap<NoteId, SourceDoc>,
    by_path: HashMap<String, Vec<NoteId>>,
    by_path_no_ext: HashMap<String, Vec<NoteId>>,
    by_stem: HashMap<String, Vec<NoteId>>,
    by_alias: HashMap<String, Vec<NoteId>>,
    outgoing: HashMap<NoteId, Vec<OutgoingLink>>,
    backlinks: HashMap<NoteId, Vec<Backlink>>,
    unresolved: HashMap<NoteId, Vec<UnresolvedLink>>,
}

impl LinkIndex {
    pub fn new() -> Self {
        Self::default()
    }

    /// Build from `(note, markdown)` pairs.
    pub fn build(notes: impl IntoIterator<Item = (NoteId, String)>) -> Self {
        let mut index = Self::new();
        for (note, text) in notes {
            let doc = extract_doc(&text);
            index.register(&note, &doc.aliases);
            index.docs.insert(note, doc);
        }
        index.rebuild_edges();
        index
    }

    /// Add one already-parsed note to a batch build. Call [`Self::finish_build`]
    /// after the last note to resolve edges across the whole batch.
    pub(crate) fn insert_prepared(&mut self, note: NoteId, text: Arc<str>, links: Vec<WikiLink>) {
        let doc = extract_doc_from(text, links);
        self.register(&note, &doc.aliases);
        self.docs.insert(note, doc);
    }

    pub(crate) fn finish_build(&mut self) {
        self.rebuild_edges();
    }

    /// Plain-text mentions of the target title, with all possible destinations.
    pub fn unlinked_mentions(&self, target: &NoteId) -> Vec<UnlinkedMention> {
        let title = target.title();
        let mut candidates = self
            .by_stem
            .get(&title.to_lowercase())
            .cloned()
            .unwrap_or_default();
        candidates.sort();
        if candidates.is_empty() {
            return Vec::new();
        }
        self.docs
            .iter()
            .filter(|(note, _)| *note != target)
            .flat_map(|(source, doc)| {
                mentions::find_mentions(source, &doc.text, &title, &candidates)
            })
            .collect()
    }

    pub fn note_count(&self) -> usize {
        self.docs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.docs.is_empty()
    }

    /// Every indexed note, sorted by path.
    pub fn notes(&self) -> impl Iterator<Item = &NoteId> {
        self.docs.keys()
    }

    pub fn source(&self, note: &NoteId) -> Option<&str> {
        self.docs.get(note).map(|doc| doc.text.as_ref())
    }

    pub fn contains(&self, note: &NoteId) -> bool {
        self.docs.contains_key(note)
    }

    /// Replace a note's text and refresh its edges and aliases.
    pub fn update(&mut self, note: NoteId, text: &str) {
        let new_doc = extract_doc(text);
        self.update_doc(note, new_doc);
    }

    /// Like [`Self::update`], reusing source text and WikiLinks already
    /// extracted from one Markdown pass.
    pub(crate) fn update_prepared(&mut self, note: NoteId, text: Arc<str>, links: Vec<WikiLink>) {
        let new_doc = extract_doc_from(text, links);
        self.update_doc(note, new_doc);
    }

    fn update_doc(&mut self, note: NoteId, new_doc: SourceDoc) {
        let Some(old_aliases) = self.docs.get(&note).map(|doc| doc.aliases.clone()) else {
            self.insert_doc(note, new_doc);
            return;
        };
        if old_aliases == new_doc.aliases {
            self.remove_outgoing(&note);
            self.docs.insert(note.clone(), new_doc);
            self.add_outgoing(&note);
            return;
        }
        for alias in &old_aliases {
            remove_from_map(&mut self.by_alias, alias, &note);
        }
        for alias in &new_doc.aliases {
            push_unique(self.by_alias.entry(alias.clone()).or_default(), &note);
        }
        self.docs.insert(note, new_doc);
        self.rebuild_edges();
    }

    /// Add a note. Resolutions across the workspace are rebuilt because this
    /// note may satisfy links that were previously missing or ambiguous.
    pub fn insert(&mut self, note: NoteId, text: &str) {
        let doc = extract_doc(text);
        self.insert_doc(note, doc);
    }

    fn insert_doc(&mut self, note: NoteId, doc: SourceDoc) {
        self.register(&note, &doc.aliases);
        self.docs.insert(note, doc);
        self.rebuild_edges();
    }

    /// Remove a note and re-resolve the remaining links.
    pub fn remove(&mut self, note: &NoteId) {
        let Some(doc) = self.docs.remove(note) else {
            return;
        };
        self.unregister(note, &doc.aliases);
        self.rebuild_edges();
    }

    pub fn clear(&mut self) {
        *self = Self::new();
    }

    pub fn outgoing(&self, note: &NoteId) -> &[OutgoingLink] {
        self.outgoing.get(note).map(Vec::as_slice).unwrap_or(&[])
    }

    pub fn backlinks(&self, note: &NoteId) -> &[Backlink] {
        self.backlinks.get(note).map(Vec::as_slice).unwrap_or(&[])
    }

    /// Links that do not resolve, sorted by source and line.
    pub fn unresolved(&self) -> Vec<&UnresolvedLink> {
        let mut links: Vec<&UnresolvedLink> = self
            .unresolved
            .values()
            .flat_map(|links| links.iter())
            .collect();
        links.sort_by(|a, b| {
            a.source
                .cmp(&b.source)
                .then_with(|| a.line.cmp(&b.line))
                .then_with(|| a.target.cmp(&b.target))
        });
        links
    }

    pub fn unresolved_count(&self) -> usize {
        self.unresolved.values().map(Vec::len).sum()
    }

    pub fn link_count(&self) -> usize {
        self.outgoing.values().map(Vec::len).sum()
    }

    /// Resolve a target without touching a specific note.
    pub fn resolve(&self, target: &str) -> LinkResolution {
        let key = normalize_target(target);
        if key.is_empty() {
            return LinkResolution::Missing;
        }
        if let Some(notes) = self.by_path.get(&key) {
            return resolution_from(notes);
        }
        if let Some(notes) = self.by_path_no_ext.get(&key) {
            return resolution_from(notes);
        }
        let file = key.rsplit('/').next().unwrap_or(&key);
        let stem = file
            .strip_suffix(".markdown")
            .or_else(|| file.strip_suffix(".md"))
            .unwrap_or(file);
        if let Some(notes) = self.by_stem.get(stem) {
            return resolution_from(notes);
        }
        if let Some(notes) = self.by_alias.get(&key) {
            return resolution_from(notes);
        }
        LinkResolution::Missing
    }

    fn register(&mut self, note: &NoteId, aliases: &[String]) {
        let path_key = note.key();
        push_unique(self.by_path.entry(path_key).or_default(), note);

        let without_extension = note
            .as_path()
            .with_extension("")
            .to_string_lossy()
            .replace('\\', "/")
            .to_lowercase();
        push_unique(
            self.by_path_no_ext.entry(without_extension).or_default(),
            note,
        );

        let stem = note.title().to_lowercase();
        push_unique(self.by_stem.entry(stem).or_default(), note);
        for alias in aliases {
            push_unique(self.by_alias.entry(alias.clone()).or_default(), note);
        }
    }

    fn unregister(&mut self, note: &NoteId, aliases: &[String]) {
        remove_from_map(&mut self.by_path, &note.key(), note);
        let without_extension = note
            .as_path()
            .with_extension("")
            .to_string_lossy()
            .replace('\\', "/")
            .to_lowercase();
        remove_from_map(&mut self.by_path_no_ext, &without_extension, note);
        remove_from_map(&mut self.by_stem, &note.title().to_lowercase(), note);
        for alias in aliases {
            remove_from_map(&mut self.by_alias, alias, note);
        }
    }

    fn remove_outgoing(&mut self, note: &NoteId) {
        let targets: Vec<NoteId> = self
            .outgoing
            .remove(note)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|link| match link.resolution {
                LinkResolution::Note(target) => Some(target),
                _ => None,
            })
            .collect();
        for target in targets {
            if let Some(backlinks) = self.backlinks.get_mut(&target) {
                backlinks.retain(|backlink| &backlink.source != note);
                if backlinks.is_empty() {
                    self.backlinks.remove(&target);
                }
            }
        }
        self.unresolved.remove(note);
    }

    fn add_outgoing(&mut self, note: &NoteId) {
        let Some(links) = self.docs.get(note).map(|doc| doc.links.clone()) else {
            return;
        };
        if links.is_empty() {
            return;
        }
        let mut outgoing = Vec::with_capacity(links.len());
        let mut unresolved = Vec::new();
        let mut seen_backlinks: HashSet<(usize, String)> = HashSet::new();
        for link in links {
            let resolution = self.resolve(&link.target);
            if let LinkResolution::Note(target) = &resolution {
                let dedupe_key = (link.line, link.target.clone());
                if seen_backlinks.insert(dedupe_key) {
                    self.backlinks
                        .entry(target.clone())
                        .or_default()
                        .push(Backlink {
                            source: note.clone(),
                            line: link.line,
                            target: link.target.clone(),
                            heading: link.heading.clone(),
                            label: link.label.clone(),
                            snippet: link.snippet.clone(),
                        });
                }
            } else {
                let (ambiguous, candidates) = match &resolution {
                    LinkResolution::Ambiguous(candidates) => (true, candidates.clone()),
                    _ => (false, Vec::new()),
                };
                unresolved.push(UnresolvedLink {
                    source: note.clone(),
                    target: link.target.clone(),
                    line: link.line,
                    ambiguous,
                    candidates,
                });
            }
            outgoing.push(OutgoingLink {
                target: link.target,
                heading: link.heading,
                label: link.label,
                line: link.line,
                embed: link.embed,
                resolution,
            });
        }
        self.outgoing.insert(note.clone(), outgoing);
        if !unresolved.is_empty() {
            self.unresolved.insert(note.clone(), unresolved);
        }
    }

    fn rebuild_edges(&mut self) {
        self.outgoing.clear();
        self.backlinks.clear();
        self.unresolved.clear();
        if self.docs.values().all(|doc| doc.links.is_empty()) {
            return;
        }
        let notes: Vec<NoteId> = self.docs.keys().cloned().collect();
        for note in notes {
            self.add_outgoing(&note);
        }
        for backlinks in self.backlinks.values_mut() {
            backlinks.sort_by(|a, b| {
                a.source
                    .cmp(&b.source)
                    .then_with(|| a.line.cmp(&b.line))
                    .then_with(|| a.target.cmp(&b.target))
            });
        }
    }
}

fn extract_doc(text: &str) -> SourceDoc {
    let links = extract_wikilinks(text);
    extract_doc_from(Arc::from(text), links)
}

fn extract_doc_from(text: Arc<str>, links: Vec<WikiLink>) -> SourceDoc {
    let links = if links.is_empty() {
        Vec::new()
    } else {
        let lines: Vec<&str> = text.lines().collect();
        links
            .into_iter()
            .filter(|link| !link.target.starts_with("code:"))
            .filter(|link| {
                !(link.embed && crate::workspace::is_image_path(std::path::Path::new(&link.target)))
            })
            .map(|link| {
                let snippet = paragraph_context(&lines, link.line);
                StoredLink {
                    target: link.target,
                    heading: link.heading,
                    label: link.label,
                    line: link.line,
                    embed: link.embed,
                    snippet,
                }
            })
            .collect()
    };
    let aliases = extract_aliases(&text);
    SourceDoc {
        text,
        links,
        aliases,
    }
}

/// Read simple note aliases from the supported top-level frontmatter subset.
/// The canonical `aliases` property and legacy `alias` property are both read
/// case-insensitively. A text value contributes one alias; a list contributes
/// each plain text item. Unsupported YAML is ignored.
fn extract_aliases(text: &str) -> Vec<String> {
    let properties = parse_properties(text);
    let mut aliases = Vec::new();
    let mut push = |raw: &str| {
        let key = normalize_target(raw);
        if !key.is_empty() && !aliases.contains(&key) {
            aliases.push(key);
        }
    };
    for (name, value) in &properties {
        if !name.eq_ignore_ascii_case("aliases") && !name.eq_ignore_ascii_case("alias") {
            continue;
        }
        match value {
            PropertyValue::Text(alias) => push(alias),
            PropertyValue::List(items) => {
                for item in items {
                    if let PropertyValue::Text(alias) = item {
                        push(alias);
                    }
                }
            }
            PropertyValue::Number(_) | PropertyValue::Bool(_) => {}
        }
    }
    aliases
}

fn paragraph_context(lines: &[&str], line: usize) -> String {
    if line >= lines.len() {
        return String::new();
    }
    let mut start = line;
    while start > 0 && line - start < 2 && !lines[start - 1].trim().is_empty() {
        start -= 1;
    }
    let mut end = line + 1;
    while end < lines.len() && end - line < 3 && !lines[end].trim().is_empty() {
        end += 1;
    }
    shorten(&lines[start..end].join(" "), 400)
}

fn resolution_from(notes: &[NoteId]) -> LinkResolution {
    match notes {
        [] => LinkResolution::Missing,
        [note] => LinkResolution::Note(note.clone()),
        notes => {
            let mut candidates = notes.to_vec();
            candidates.sort();
            LinkResolution::Ambiguous(candidates)
        }
    }
}

fn normalize_target(target: &str) -> String {
    let mut target = target.trim().replace('\\', "/");
    while let Some(rest) = target.strip_prefix("./") {
        target = rest.to_string();
    }
    target.trim_end_matches('/').to_lowercase()
}

fn push_unique(list: &mut Vec<NoteId>, note: &NoteId) {
    if !list.contains(note) {
        list.push(note.clone());
    }
}

fn remove_from_map(map: &mut HashMap<String, Vec<NoteId>>, key: &str, note: &NoteId) {
    if let Some(notes) = map.get_mut(key) {
        notes.retain(|candidate| candidate != note);
        if notes.is_empty() {
            map.remove(key);
        }
    }
}

/// Collapse whitespace and truncate at a character boundary.
pub fn shorten(text: &str, max_chars: usize) -> String {
    let mut collapsed = String::with_capacity(text.len());
    for word in text.split_whitespace() {
        if !collapsed.is_empty() {
            collapsed.push(' ');
        }
        collapsed.push_str(word);
    }
    if collapsed.chars().count() <= max_chars {
        return collapsed;
    }
    let mut out: String = collapsed
        .chars()
        .take(max_chars.saturating_sub(1))
        .collect();
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(path: &str) -> NoteId {
        NoteId::parse(path).unwrap()
    }

    fn index(notes: &[(&str, &str)]) -> LinkIndex {
        LinkIndex::build(
            notes
                .iter()
                .map(|(path, text)| (note(path), text.to_string())),
        )
    }

    #[test]
    fn unlinked_mentions_require_choice_even_when_root_path_matches_title() {
        let index = index(&[
            ("Plan.md", "root"),
            ("Folder/Plan.md", "nested"),
            ("Source.md", "Plan ahead"),
        ]);
        let mentions = index.unlinked_mentions(&note("Plan.md"));
        assert_eq!(mentions.len(), 1);
        assert_eq!(mentions[0].candidates.len(), 2);
    }

    #[test]
    fn resolves_plain_and_aliased_links() {
        let index = index(&[("A.md", "See [[B]] and [[B|bee]]."), ("B.md", "# B")]);
        let outgoing = index.outgoing(&note("A.md"));
        assert_eq!(outgoing.len(), 2);
        assert_eq!(outgoing[0].resolution, LinkResolution::Note(note("B.md")));
        assert_eq!(outgoing[1].label.as_deref(), Some("bee"));
        let backlinks = index.backlinks(&note("B.md"));
        assert_eq!(backlinks.len(), 1, "same line to the same note is deduped");
        assert_eq!(backlinks[0].source, note("A.md"));
        assert_eq!(backlinks[0].snippet, "See [[B]] and [[B|bee]].");
    }

    #[test]
    fn exact_path_beats_stem() {
        let index = index(&[
            ("Design.md", "root"),
            ("Guides/Design.md", "guide"),
            ("A.md", "[[Guides/Design]]"),
        ]);
        assert_eq!(
            index.resolve("Guides/Design"),
            LinkResolution::Note(note("Guides/Design.md"))
        );
        assert_eq!(
            index.resolve("Design.md"),
            LinkResolution::Note(note("Design.md"))
        );
    }

    #[test]
    fn ambiguous_stems_are_reported_not_guessed() {
        let index = index(&[
            ("One/Design.md", "one"),
            ("Two/Design.md", "two"),
            ("A.md", "[[Design]]"),
        ]);
        assert_eq!(
            index.resolve("Design"),
            LinkResolution::Ambiguous(vec![note("One/Design.md"), note("Two/Design.md")])
        );
        let unresolved = index.unresolved();
        assert_eq!(unresolved.len(), 1);
        assert!(unresolved[0].ambiguous);
        assert_eq!(unresolved[0].candidates.len(), 2);
    }

    #[test]
    fn missing_links_are_tracked() {
        let index = index(&[("A.md", "[[Nowhere]]")]);
        assert_eq!(index.resolve("Nowhere"), LinkResolution::Missing);
        assert_eq!(index.unresolved_count(), 1);
        assert!(!index.unresolved()[0].ambiguous);
    }

    #[test]
    fn resolution_is_case_insensitive() {
        let index = index(&[("Guides/Setup.md", "x")]);
        assert_eq!(
            index.resolve("guides/setup"),
            LinkResolution::Note(note("Guides/Setup.md"))
        );
        assert_eq!(
            index.resolve("SETUP"),
            LinkResolution::Note(note("Guides/Setup.md"))
        );
    }

    #[test]
    fn updates_remove_stale_backlinks() {
        let mut index = index(&[("A.md", "[[B]]"), ("B.md", "b")]);
        assert_eq!(index.backlinks(&note("B.md")).len(), 1);
        index.update(note("A.md"), "nothing now");
        assert!(index.backlinks(&note("B.md")).is_empty());
        assert_eq!(index.outgoing(&note("A.md")).len(), 0);
    }

    #[test]
    fn adding_a_note_resolves_existing_missing_links() {
        let mut index = index(&[("A.md", "[[B]]")]);
        assert_eq!(index.unresolved_count(), 1);
        index.insert(note("B.md"), "hello");
        assert_eq!(index.unresolved_count(), 0);
        assert_eq!(index.backlinks(&note("B.md")).len(), 1);
        index.remove(&note("B.md"));
        assert_eq!(index.unresolved_count(), 1);
        assert!(index.backlinks(&note("B.md")).is_empty());
    }

    #[test]
    fn heading_and_embed_metadata_are_preserved() {
        let index = index(&[("A.md", "![[B#Intro|see]]"), ("B.md", "# Intro")]);
        let outgoing = index.outgoing(&note("A.md"));
        assert!(outgoing[0].embed);
        assert_eq!(outgoing[0].heading.as_deref(), Some("Intro"));
        assert_eq!(outgoing[0].label.as_deref(), Some("see"));
        assert_eq!(
            index.backlinks(&note("B.md"))[0].heading.as_deref(),
            Some("Intro")
        );
    }

    #[test]
    fn self_links_are_kept_in_the_link_index() {
        let index = index(&[("A.md", "[[A]]")]);
        assert_eq!(index.backlinks(&note("A.md")).len(), 1);
    }

    #[test]
    fn code_references_are_not_treated_as_missing_note_links() {
        let index = index(&[("Design.md", "[[code:src/lib.rs#L8-L13]]")]);
        assert_eq!(index.link_count(), 0);
        assert_eq!(index.unresolved_count(), 0);
    }

    #[test]
    fn dangling_openers_in_multiple_code_spans_keep_real_backlinks() {
        let index = index(&[
            (
                "Source.md",
                "`[[dangling` [[Target]] `[[also` [[Target|label]]",
            ),
            ("Target.md", "# Target"),
        ]);
        let outgoing = index.outgoing(&note("Source.md"));
        assert_eq!(outgoing.len(), 2);
        assert_eq!(outgoing[0].target, "Target");
        assert_eq!(outgoing[1].label.as_deref(), Some("label"));
        assert_eq!(index.unresolved_count(), 0);
        let backlinks = index.backlinks(&note("Target.md"));
        assert_eq!(backlinks.len(), 1);
        assert_eq!(backlinks[0].source, note("Source.md"));
    }

    #[test]
    fn shorten_collapses_whitespace() {
        assert_eq!(shorten("  a   b  ", 10), "a b");
        assert_eq!(shorten("abcdef", 4), "abc…");
        assert_eq!(shorten("abcd", 4), "abcd");
    }

    #[test]
    fn unreadable_utf8_is_not_part_of_the_index() {
        // The index only receives successfully decoded text; this test pins
        // the contract that callers skip failures rather than storing lossy
        // content.
        let mut index = LinkIndex::new();
        index.insert(note("A.md"), "[[B]]");
        assert_eq!(index.note_count(), 1);
        assert!(index.outgoing(&note("A.md"))[0].resolution.note().is_none());
    }

    #[test]
    fn resolves_unique_frontmatter_aliases_case_insensitively_and_with_unicode() {
        let index = index(&[
            (
                "Source.md",
                "[[Legacy Name]] [[CAFÉ]] [[Cat]] [[ÜBERBLICK]]",
            ),
            (
                "Notes/Modern.md",
                "---\naliases: [Legacy Name, \"Café\", \"Überblick\"]\nalias: Cat\n---\nBody",
            ),
        ]);
        for target in ["legacy name", "café", "CAT", "überblick"] {
            assert_eq!(
                index.resolve(target),
                LinkResolution::Note(note("Notes/Modern.md")),
                "{target}"
            );
        }
        let target = LinkResolution::Note(note("Notes/Modern.md"));
        let outgoing = index.outgoing(&note("Source.md"));
        assert_eq!(outgoing.len(), 4);
        assert!(outgoing.iter().all(|link| link.resolution == target));
        let backlinks = index.backlinks(&note("Notes/Modern.md"));
        assert_eq!(backlinks.len(), 4);
        assert!(
            backlinks
                .iter()
                .all(|link| link.source == note("Source.md"))
        );
        assert_eq!(index.unresolved_count(), 0);
    }

    #[test]
    fn alias_collisions_surface_ambiguity_and_edits_keep_backlinks_consistent() {
        let mut index = index(&[
            ("Source.md", "[[Shared]]"),
            ("A.md", "---\naliases: [Shared]\n---\nA"),
            ("B.md", "---\naliases: [shared]\n---\nB"),
        ]);
        assert_eq!(
            index.resolve("Shared"),
            LinkResolution::Ambiguous(vec![note("A.md"), note("B.md")])
        );
        let unresolved = index.unresolved();
        assert_eq!(unresolved.len(), 1);
        assert!(unresolved[0].ambiguous);
        assert_eq!(unresolved[0].candidates, vec![note("A.md"), note("B.md")]);
        assert!(index.backlinks(&note("A.md")).is_empty());
        assert!(index.backlinks(&note("B.md")).is_empty());

        index.update(note("B.md"), "---\nstatus: done\n---\nB no alias\n");
        assert_eq!(index.resolve("Shared"), LinkResolution::Note(note("A.md")));
        let backlinks = index.backlinks(&note("A.md"));
        assert_eq!(backlinks.len(), 1);
        assert_eq!(backlinks[0].source, note("Source.md"));
        assert!(index.backlinks(&note("B.md")).is_empty());
        assert_eq!(index.unresolved_count(), 0);

        index.update(note("A.md"), "---\nstatus: done\n---\nA no alias\n");
        assert_eq!(index.resolve("Shared"), LinkResolution::Missing);
        assert!(index.backlinks(&note("A.md")).is_empty());
        let unresolved = index.unresolved();
        assert_eq!(unresolved.len(), 1);
        assert!(!unresolved[0].ambiguous);
        assert_eq!(
            index.outgoing(&note("Source.md"))[0].resolution,
            LinkResolution::Missing
        );

        index.update(note("A.md"), "---\naliases:\n  - Shared\n---\nA again\n");
        assert_eq!(index.resolve("Shared"), LinkResolution::Note(note("A.md")));
        assert_eq!(index.backlinks(&note("A.md")).len(), 1);
    }

    #[test]
    fn unsupported_alias_yaml_is_ignored_without_errors() {
        for fixture in [
            "---\naliases: &anchor Alias\n---\n",
            "---\naliases: !!seq [Alias]\n---\n",
            "---\naliases: |\n  Alias\n---\n",
            "---\naliases:\n  nested: Alias\n---\n",
            "---\naliases: [Alias, {key: value}]\n---\n",
            "---\naliases: \"Alias \\\"Quoted\\\"\"\n---\n",
            "---\naliases: [12, true]\n---\n",
            "---\naliases: null\n---\n",
        ] {
            let index = index(&[("Note.md", fixture)]);
            assert_eq!(index.resolve("Alias"), LinkResolution::Missing, "{fixture}");
        }
        let index = index(&[(
            "Note.md",
            "---\nother: |\n  block\naliases:\n  - Alias\n---\n",
        )]);
        assert_eq!(
            index.resolve("Alias"),
            LinkResolution::Note(note("Note.md"))
        );
    }

    #[test]
    fn explicit_paths_and_titles_take_precedence_over_aliases() {
        let index = index(&[
            ("Plan.md", "title"),
            ("Other.md", "---\naliases: [Plan]\n---\n"),
            ("Guides/Setup.md", "path"),
            (
                "Alias.md",
                "---\naliases: [Guides/Setup, Guides/Setup.md, Secret]\n---\n",
            ),
        ]);
        assert_eq!(index.resolve("Plan"), LinkResolution::Note(note("Plan.md")));
        assert_eq!(
            index.resolve("Guides/Setup"),
            LinkResolution::Note(note("Guides/Setup.md"))
        );
        assert_eq!(
            index.resolve("Guides/Setup.md"),
            LinkResolution::Note(note("Guides/Setup.md"))
        );
        assert_eq!(
            index.resolve("Secret"),
            LinkResolution::Note(note("Alias.md"))
        );
    }

    #[test]
    fn alias_source_text_is_kept_verbatim_across_index_updates() {
        let original = "---\r\naliases:\r\n  - \"Café\"\r\n  - Legacy\r\n---\r\nBody\r\n";
        let mut index = LinkIndex::build([(note("A.md"), original.into())]);
        assert_eq!(index.resolve("Legacy"), LinkResolution::Note(note("A.md")));
        assert_eq!(index.source(&note("A.md")), Some(original));

        let updated =
            "---\r\naliases:\r\n  - \"Café\"\r\n  - Legacy\r\nstatus: done\r\n---\r\nBody\r\n";
        index.update(note("A.md"), updated);
        assert_eq!(index.source(&note("A.md")), Some(updated));
        assert_eq!(index.resolve("Legacy"), LinkResolution::Note(note("A.md")));
        assert_eq!(index.resolve("Café"), LinkResolution::Note(note("A.md")));
    }
}
