//! Local developer context derived from Git and Markdown code references.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail, ensure};

use crate::markdown::{WikiLink, extract_wikilinks};
use crate::notes::NoteId;

/// A repository-relative path that cannot escape the repository root.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RepositoryPath(String);

impl RepositoryPath {
    pub fn parse(value: &str) -> Option<Self> {
        let value = value.trim().replace('\\', "/");
        if value.is_empty() || value.len() > 1_024 || value.starts_with('/') || value.contains('\0')
        {
            return None;
        }
        if Path::new(&value).is_absolute()
            || value
                .split('/')
                .any(|part| part.is_empty() || matches!(part, "." | ".." | ".git"))
        {
            return None;
        }
        Some(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    fn to_absolute(&self, root: &Path) -> PathBuf {
        root.join(&self.0)
    }
}

impl std::fmt::Display for RepositoryPath {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// An inclusive, one-based line range in a source file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CodeLineRange {
    pub start: u32,
    pub end: u32,
}

impl CodeLineRange {
    fn parse(value: &str) -> Option<Self> {
        let value = value.strip_prefix('L')?;
        let (start, end) = match value.split_once("-L") {
            Some((start, end)) => (start.parse().ok()?, end.parse().ok()?),
            None => {
                let line = value.parse().ok()?;
                (line, line)
            }
        };
        (start > 0 && end >= start).then_some(Self { start, end })
    }
}

impl std::fmt::Display for CodeLineRange {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.start == self.end {
            write!(formatter, "L{}", self.start)
        } else {
            write!(formatter, "L{}-L{}", self.start, self.end)
        }
    }
}

/// A code location written as `path/to/file#L12-L24`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodeLocation {
    pub path: RepositoryPath,
    pub lines: CodeLineRange,
}

impl CodeLocation {
    pub fn parse(value: &str) -> Option<Self> {
        let (path, lines) = value.trim().split_once('#')?;
        Some(Self {
            path: RepositoryPath::parse(path)?,
            lines: CodeLineRange::parse(lines.trim())?,
        })
    }

    pub fn wikilink(&self) -> String {
        format!("[[code:{}#{}]]", self.path, self.lines)
    }
}

impl std::fmt::Display for CodeLocation {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}#{}", self.path, self.lines)
    }
}

/// A source reference found in a Markdown note.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodeReference {
    pub note: NoteId,
    pub location: CodeLocation,
    pub line: usize,
    pub label: Option<String>,
}

/// The notes that mention source files, grouped by repository path.
#[derive(Clone, Debug, Default)]
pub struct CodeReferenceIndex {
    by_path: BTreeMap<RepositoryPath, Vec<CodeReference>>,
    paths_by_note: HashMap<NoteId, Vec<RepositoryPath>>,
}

impl CodeReferenceIndex {
    pub fn build(notes: &[(NoteId, String)]) -> Self {
        let mut index = Self::default();
        for (note, text) in notes {
            let links = extract_wikilinks(text);
            index.insert_links(note, &links);
        }
        index.finish_build();
        index
    }

    /// Add code references from Wikilinks already extracted during indexing.
    pub(crate) fn insert_links(&mut self, note: &NoteId, links: &[WikiLink]) {
        let references = extract_code_references_from_links(note, links);
        self.insert_references(note, references);
    }

    pub(crate) fn finish_build(&mut self) {
        for references in self.by_path.values_mut() {
            sort_references(references);
        }
    }

    fn insert_references(&mut self, note: &NoteId, references: Vec<CodeReference>) {
        if references.is_empty() {
            return;
        }
        let mut paths = Vec::new();
        for reference in references {
            let path = reference.location.path.clone();
            self.by_path
                .entry(path.clone())
                .or_default()
                .push(reference);
            paths.push(path);
        }
        paths.sort();
        paths.dedup();
        self.paths_by_note.insert(note.clone(), paths);
    }

    /// Like [`Self::update`], reusing links already extracted from one
    /// Markdown pass.
    pub(crate) fn replace_links(&mut self, note: &NoteId, links: &[WikiLink]) {
        let references = extract_code_references_from_links(note, links);
        self.replace_references(note, references);
    }

    pub fn update(&mut self, note: NoteId, text: &str) {
        let links = extract_wikilinks(text);
        self.replace_links(&note, &links);
    }

    fn replace_references(&mut self, note: &NoteId, references: Vec<CodeReference>) {
        let mut touched = self.remove_note(note);
        if !references.is_empty() {
            let mut paths = Vec::new();
            for reference in references {
                let path = reference.location.path.clone();
                self.by_path
                    .entry(path.clone())
                    .or_default()
                    .push(reference);
                touched.push(path.clone());
                paths.push(path);
            }
            paths.sort();
            paths.dedup();
            self.paths_by_note.insert(note.clone(), paths);
        }
        touched.sort();
        touched.dedup();
        for path in touched {
            if let Some(references) = self.by_path.get_mut(&path) {
                sort_references(references);
            }
        }
    }

    pub fn remove(&mut self, note: &NoteId) {
        self.remove_note(note);
    }

    fn remove_note(&mut self, note: &NoteId) -> Vec<RepositoryPath> {
        let Some(paths) = self.paths_by_note.remove(note) else {
            return Vec::new();
        };
        for path in &paths {
            if let Some(references) = self.by_path.get_mut(path) {
                references.retain(|reference| &reference.note != note);
                if references.is_empty() {
                    self.by_path.remove(path);
                }
            }
        }
        paths
    }

    pub fn references_for(&self, path: &RepositoryPath) -> &[CodeReference] {
        self.by_path.get(path).map(Vec::as_slice).unwrap_or(&[])
    }

    pub fn paths(&self) -> impl Iterator<Item = &RepositoryPath> {
        self.by_path.keys()
    }
}

pub fn extract_code_references(note: NoteId, text: &str) -> Vec<CodeReference> {
    let links = extract_wikilinks(text);
    extract_code_references_from_links(&note, &links)
}

fn extract_code_references_from_links(note: &NoteId, links: &[WikiLink]) -> Vec<CodeReference> {
    links
        .iter()
        .filter_map(|link| {
            let path = link.target.strip_prefix("code:")?;
            let heading = link.heading.as_deref()?;
            let location = CodeLocation {
                path: RepositoryPath::parse(path)?,
                lines: CodeLineRange::parse(heading.trim())?,
            };
            Some(CodeReference {
                note: note.clone(),
                location,
                line: link.line,
                label: link.label.clone(),
            })
        })
        .collect()
}

fn sort_references(references: &mut [CodeReference]) {
    references.sort_by(|left, right| {
        left.note
            .cmp(&right.note)
            .then_with(|| left.line.cmp(&right.line))
    });
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RepositoryChangeKind {
    Added,
    Modified,
    Deleted,
    Renamed,
    Copied,
    Conflicted,
    TypeChanged,
    Untracked,
}

impl RepositoryChangeKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Added => "Added",
            Self::Modified => "Modified",
            Self::Deleted => "Deleted",
            Self::Renamed => "Renamed",
            Self::Copied => "Copied",
            Self::Conflicted => "Conflicted",
            Self::TypeChanged => "Type changed",
            Self::Untracked => "Untracked",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RepositoryChange {
    pub path: RepositoryPath,
    pub kind: RepositoryChangeKind,
}

#[derive(Clone, Debug)]
pub struct RepositorySnapshot {
    pub root: PathBuf,
    pub branch: String,
    pub head: Option<String>,
    pub changes: Vec<RepositoryChange>,
}

#[derive(Clone, Debug)]
pub enum RepositoryState {
    Pending,
    NotRepository,
    Unavailable,
    Ready(RepositorySnapshot),
}

impl RepositoryState {
    pub fn inspect(workspace_root: &Path) -> Self {
        let root = match git_output(workspace_root, ["rev-parse", "--show-toplevel"]) {
            Ok(output) if output.status.success() => {
                let path = String::from_utf8_lossy(&output.stdout).trim().to_owned();
                if path.is_empty() {
                    return Self::Unavailable;
                }
                PathBuf::from(path)
            }
            Ok(_) => return Self::NotRepository,
            Err(_) => return Self::Unavailable,
        };
        let root = match fs::canonicalize(root) {
            Ok(root) if root.is_dir() => root,
            _ => return Self::Unavailable,
        };

        let branch = git_output(&root, ["branch", "--show-current"])
            .ok()
            .filter(|output| output.status.success())
            .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned())
            .filter(|branch| !branch.is_empty())
            .unwrap_or_else(|| "Detached HEAD".to_owned());
        let head = git_output(&root, ["rev-parse", "--short", "HEAD"])
            .ok()
            .filter(|output| output.status.success())
            .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned())
            .filter(|head| !head.is_empty());
        let changes = match git_output(
            &root,
            ["status", "--porcelain=v1", "-z", "--untracked-files=normal"],
        ) {
            Ok(output) if output.status.success() => parse_status_records(&output.stdout),
            _ => return Self::Unavailable,
        };
        Self::Ready(RepositorySnapshot {
            root,
            branch,
            head,
            changes,
        })
    }
}

fn git_output<const N: usize>(
    root: &Path,
    arguments: [&str; N],
) -> std::io::Result<std::process::Output> {
    crate::process::background_command("git")
        .arg("-C")
        .arg(root)
        .args(arguments)
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
}

fn parse_status_records(raw: &[u8]) -> Vec<RepositoryChange> {
    let records: Vec<&[u8]> = raw
        .split(|byte| *byte == 0)
        .filter(|record| !record.is_empty())
        .collect();
    let mut changes = Vec::new();
    let mut position = 0usize;
    while let Some(record) = records.get(position) {
        if record.len() < 4 || record[2] != b' ' {
            position += 1;
            continue;
        }
        let status = [record[0], record[1]];
        let Some(path) = RepositoryPath::parse(&String::from_utf8_lossy(&record[3..])) else {
            position += 1;
            continue;
        };
        let kind = change_kind(status);
        changes.push(RepositoryChange { path, kind });
        position += usize::from(matches!(
            kind,
            RepositoryChangeKind::Renamed | RepositoryChangeKind::Copied
        )) + 1;
    }
    changes.sort_by(|left, right| left.path.cmp(&right.path));
    changes
}

fn change_kind(status: [u8; 2]) -> RepositoryChangeKind {
    if status == *b"??" {
        return RepositoryChangeKind::Untracked;
    }
    if status.contains(&b'U') {
        return RepositoryChangeKind::Conflicted;
    }
    if status.contains(&b'R') {
        return RepositoryChangeKind::Renamed;
    }
    if status.contains(&b'C') {
        return RepositoryChangeKind::Copied;
    }
    if status.contains(&b'D') {
        return RepositoryChangeKind::Deleted;
    }
    if status.contains(&b'A') {
        return RepositoryChangeKind::Added;
    }
    if status.contains(&b'T') {
        return RepositoryChangeKind::TypeChanged;
    }
    RepositoryChangeKind::Modified
}

/// Read the selected source lines after confirming the resolved file is inside
/// the repository.
pub fn read_code_location(
    repository: &RepositorySnapshot,
    location: &CodeLocation,
) -> Result<String> {
    let root = fs::canonicalize(&repository.root).context("could not resolve repository root")?;
    let candidate = location.path.to_absolute(&root);
    let source = fs::canonicalize(&candidate)
        .with_context(|| format!("could not find {}", location.path))?;
    ensure!(
        source.starts_with(&root),
        "source path escapes the repository"
    );
    ensure!(source.is_file(), "source path is not a file");
    let source_text = fs::read_to_string(&source)
        .with_context(|| format!("could not read {} as UTF-8", location.path))?;
    let lines: Vec<&str> = source_text.lines().collect();
    let start = usize::try_from(location.lines.start - 1).unwrap_or(usize::MAX);
    let end = usize::try_from(location.lines.end).unwrap_or(usize::MAX);
    if start >= lines.len() || end > lines.len() {
        bail!("{} does not contain {}", location.path, location.lines);
    }
    Ok(lines[start..end].join("\n"))
}

/// Derived developer context held by the active workspace.
#[derive(Clone, Debug)]
pub struct DeveloperWorkspace {
    pub repository: RepositoryState,
    references: CodeReferenceIndex,
}

impl DeveloperWorkspace {
    pub fn build(workspace_root: &Path, notes: &[(NoteId, String)]) -> Self {
        Self {
            repository: RepositoryState::inspect(workspace_root),
            references: CodeReferenceIndex::build(notes),
        }
    }

    /// Build code references without blocking on a Git subprocess. The
    /// repository state starts as [`RepositoryState::Pending`] and can be
    /// filled in by the caller on a background thread.
    pub fn build_references(notes: &[(NoteId, String)]) -> Self {
        Self {
            repository: RepositoryState::Pending,
            references: CodeReferenceIndex::build(notes),
        }
    }

    pub(crate) fn from_references(references: CodeReferenceIndex) -> Self {
        Self {
            repository: RepositoryState::Pending,
            references,
        }
    }

    pub fn update_note(&mut self, note: NoteId, text: &str) {
        self.references.update(note, text);
    }

    /// Replace code references using WikiLinks already extracted during
    /// indexing, avoiding a second Markdown pass.
    pub(crate) fn update_links(&mut self, note: &NoteId, links: &[WikiLink]) {
        self.references.replace_links(note, links);
    }

    pub fn rebuild_references(&mut self, notes: &[(NoteId, String)]) {
        self.references = CodeReferenceIndex::build(notes);
    }

    pub fn remove_note(&mut self, note: &NoteId) {
        self.references.remove(note);
    }

    pub fn refresh_repository(&mut self, workspace_root: &Path) {
        self.repository = RepositoryState::inspect(workspace_root);
    }

    pub fn references_for(&self, path: &RepositoryPath) -> &[CodeReference] {
        self.references.references_for(path)
    }

    pub fn referenced_paths(&self) -> impl Iterator<Item = &RepositoryPath> {
        self.references.paths()
    }

    pub fn referenced_notes_for(&self, path: &RepositoryPath) -> Vec<NoteId> {
        self.references_for(path)
            .iter()
            .map(|reference| reference.note.clone())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(path: &str) -> NoteId {
        NoteId::parse(path).unwrap()
    }

    #[test]
    fn parses_code_locations_without_allowing_path_escape() {
        let location = CodeLocation::parse("src/app.rs#L4-L12").unwrap();
        assert_eq!(location.path.as_str(), "src/app.rs");
        assert_eq!(location.lines, CodeLineRange { start: 4, end: 12 });
        assert_eq!(location.wikilink(), "[[code:src/app.rs#L4-L12]]");
        assert!(CodeLocation::parse("../secret.rs#L1").is_none());
        assert!(CodeLocation::parse("src/app.rs#L0").is_none());
        assert!(CodeLocation::parse("src/app.rs#L4-L2").is_none());
        assert!(CodeLocation::parse(".git/config#L1").is_none());
    }

    #[test]
    fn indexes_code_references_without_touching_regular_wikilinks() {
        let notes = vec![
            (
                note("Design.md"),
                "[[Architecture]]\n[[code:src/lib.rs#L8-L13|entry point]]".into(),
            ),
            (note("Bug.md"), "[[code:src/lib.rs#L40]]".into()),
        ];
        let index = CodeReferenceIndex::build(&notes);
        let references = index.references_for(&RepositoryPath::parse("src/lib.rs").unwrap());
        assert_eq!(references.len(), 2);
        assert_eq!(references[0].note, note("Bug.md"));
        assert_eq!(
            references[0].location.lines,
            CodeLineRange { start: 40, end: 40 }
        );
        assert_eq!(references[1].label.as_deref(), Some("entry point"));
    }

    #[test]
    fn build_references_leaves_repository_inspection_pending() {
        let notes = vec![(note("Design.md"), "[[code:src/lib.rs#L4|source]]".into())];
        let workspace = DeveloperWorkspace::build_references(&notes);
        assert!(matches!(workspace.repository, RepositoryState::Pending));
        let path = RepositoryPath::parse("src/lib.rs").unwrap();
        assert_eq!(
            workspace.referenced_notes_for(&path),
            vec![note("Design.md")]
        );
    }

    #[test]
    fn code_reference_updates_replace_paths_and_keep_sorted_order() {
        let lib = RepositoryPath::parse("src/lib.rs").unwrap();
        let other = RepositoryPath::parse("src/other.rs").unwrap();
        let mut index = CodeReferenceIndex::build(&[
            (
                note("B.md"),
                "[[code:src/lib.rs#L20]]\n[[code:src/lib.rs#L3]]".into(),
            ),
            (note("A.md"), "[[code:src/lib.rs#L8-L9]]".into()),
        ]);
        let ordered = |index: &CodeReferenceIndex, path: &RepositoryPath| {
            index
                .references_for(path)
                .iter()
                .map(|reference| (reference.note.clone(), reference.line))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            ordered(&index, &lib),
            vec![(note("A.md"), 0), (note("B.md"), 0), (note("B.md"), 1),]
        );

        index.update(note("B.md"), "[[code:src/other.rs#L1]]");
        assert_eq!(ordered(&index, &lib), vec![(note("A.md"), 0)]);
        assert_eq!(ordered(&index, &other), vec![(note("B.md"), 0)]);

        index.update(note("B.md"), "no references now");
        assert!(ordered(&index, &other).is_empty());
        assert_eq!(index.paths().count(), 1);

        index.remove(&note("A.md"));
        assert!(index.paths().next().is_none());
    }

    #[test]
    fn parses_git_status_records_and_skips_rename_source_record() {
        let changes =
            parse_status_records(b" M src/lib.rs\0?? notes/idea.md\0R  src/new.rs\0src/old.rs\0");
        assert_eq!(changes.len(), 3);
        assert_eq!(changes[0].path.as_str(), "notes/idea.md");
        assert_eq!(changes[0].kind, RepositoryChangeKind::Untracked);
        assert_eq!(changes[2].path.as_str(), "src/new.rs");
        assert_eq!(changes[2].kind, RepositoryChangeKind::Renamed);
    }

    #[test]
    fn reads_only_the_requested_source_range_inside_the_repository() {
        let directory = tempfile::tempdir().unwrap();
        fs::write(directory.path().join("main.rs"), "one\ntwo\nthree\n").unwrap();
        let repository = RepositorySnapshot {
            root: directory.path().to_path_buf(),
            branch: "main".into(),
            head: None,
            changes: Vec::new(),
        };
        let text = read_code_location(&repository, &CodeLocation::parse("main.rs#L2-L3").unwrap())
            .unwrap();
        assert_eq!(text, "two\nthree");
    }
}
