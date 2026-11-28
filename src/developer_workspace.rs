//! Local developer context derived from Git and Markdown code references.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail, ensure};

use crate::markdown::extract_wikilinks;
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
}

impl CodeReferenceIndex {
    pub fn build(notes: &[(NoteId, String)]) -> Self {
        let mut index = Self::default();
        for (note, text) in notes {
            index.update(note.clone(), text);
        }
        index
    }

    pub fn update(&mut self, note: NoteId, text: &str) {
        self.remove(&note);
        for reference in extract_code_references(note, text) {
            self.by_path
                .entry(reference.location.path.clone())
                .or_default()
                .push(reference);
        }
        for references in self.by_path.values_mut() {
            references.sort_by(|left, right| {
                left.note
                    .cmp(&right.note)
                    .then_with(|| left.line.cmp(&right.line))
            });
        }
    }

    pub fn remove(&mut self, note: &NoteId) {
        self.by_path.retain(|_, references| {
            references.retain(|reference| &reference.note != note);
            !references.is_empty()
        });
    }

    pub fn references_for(&self, path: &RepositoryPath) -> &[CodeReference] {
        self.by_path.get(path).map(Vec::as_slice).unwrap_or(&[])
    }

    pub fn paths(&self) -> impl Iterator<Item = &RepositoryPath> {
        self.by_path.keys()
    }
}

pub fn extract_code_references(note: NoteId, text: &str) -> Vec<CodeReference> {
    extract_wikilinks(text)
        .into_iter()
        .filter_map(|link| {
            let path = link.target.strip_prefix("code:")?;
            let location = CodeLocation::parse(&format!("{path}#{}", link.heading?))?;
            Some(CodeReference {
                note: note.clone(),
                location,
                line: link.line,
                label: link.label,
            })
        })
        .collect()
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
    Command::new("git")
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

    pub fn update_note(&mut self, note: NoteId, text: &str) {
        self.references.update(note, text);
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
