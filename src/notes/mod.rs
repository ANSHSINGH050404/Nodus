//! Note identity and the pure text-editing buffer used by the editor.

mod buffer;
mod changes;
pub(crate) mod composition;
pub(crate) mod lines;
pub mod link_completion;
mod metrics;
pub mod writing;

pub use buffer::{EditKind, NoteBuffer};
pub use changes::{BufferEpoch, TextChanges, TextPatch};

use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};

/// A note's identity: its workspace-relative path, stored with `/` separators.
///
/// The path is never absolute and never escapes the workspace. Two notes are the
/// same note when their normalized relative paths are equal.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(transparent)]
pub struct NoteId(PathBuf);

impl<'de> Deserialize<'de> for NoteId {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Self::parse(String::deserialize(deserializer)?)
            .ok_or_else(|| serde::de::Error::custom("invalid workspace-relative note path"))
    }
}

impl NoteId {
    /// Build an id from a workspace-relative path. Separators are normalized to
    /// `/`; `.` components are dropped. Returns `None` for absolute paths,
    /// parent traversal, or empty paths.
    pub fn parse(path: impl AsRef<Path>) -> Option<Self> {
        let path = path.as_ref();
        if path.is_absolute() {
            return None;
        }
        let raw = path.to_str()?.replace('\\', "/");
        if raw.starts_with('/') {
            return None;
        }
        let mut parts = Vec::new();
        for part in raw.split('/') {
            match part {
                "" | "." => {}
                ".." => return None,
                part => parts.push(part),
            }
        }
        // Check the first *normalized* component on every platform. A leading
        // "./" must not hide a drive-relative name from deserialization.
        let first = parts.first()?.as_bytes();
        if first.get(1) == Some(&b':') && first[0].is_ascii_alphabetic() {
            return None;
        }
        let normalized = PathBuf::from(parts.join("/"));
        is_contained_relative(&normalized).then_some(Self(normalized))
    }

    /// Build an id from a path known to be inside `root`.
    pub fn from_absolute(root: &Path, path: &Path) -> Option<Self> {
        let rel = path.strip_prefix(root).ok()?;
        Self::parse(rel)
    }

    /// The normalized relative path.
    pub fn as_path(&self) -> &Path {
        &self.0
    }

    /// Resolve against a workspace root.
    pub fn to_absolute(&self, root: &Path) -> PathBuf {
        root.join(&self.0)
    }

    /// The file name, including its extension.
    pub fn file_name(&self) -> String {
        self.0
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    /// The file stem, used as the visible note title.
    pub fn title(&self) -> String {
        self.0
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    /// The parent folder, or `None` at the workspace root.
    pub fn parent(&self) -> Option<PathBuf> {
        let parent = self.0.parent()?;
        if parent.as_os_str().is_empty() {
            None
        } else {
            Some(parent.to_path_buf())
        }
    }

    /// A case-folded key for resolution and lookups.
    pub fn key(&self) -> String {
        self.0.to_string_lossy().replace('\\', "/").to_lowercase()
    }

    /// Replace the file stem while keeping the extension.
    pub fn with_title(&self, title: &str) -> Option<Self> {
        let mut path = self.0.clone();
        let extension = path.extension().map(|ext| ext.to_os_string());
        path.set_file_name(title);
        if let Some(extension) = extension {
            path.set_extension(extension);
        }
        Self::parse(path)
    }

    /// Whether this id is a Markdown note.
    pub fn is_markdown(&self) -> bool {
        is_markdown_path(&self.0)
    }
}

impl std::fmt::Display for NoteId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0.to_string_lossy().replace('\\', "/"))
    }
}

/// Markdown extensions Nodus treats as notes.
pub fn is_markdown_path(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| matches!(ext.to_ascii_lowercase().as_str(), "md" | "markdown"))
}

/// Whether a path component is safe to create or rename to.
pub fn is_safe_file_name(name: &str) -> bool {
    let name = name.trim();
    if name.is_empty() || name == "." || name == ".." {
        return false;
    }
    if name.chars().any(|ch| {
        matches!(
            ch,
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '\0'
        ) || ch.is_control()
    }) {
        return false;
    }
    let stem = name.split('.').next().unwrap_or(name).to_ascii_uppercase();
    !matches!(
        stem.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    ) && !name.ends_with('.')
}

/// Turn a user-entered title into a Markdown file name.
pub fn note_file_name(title: &str) -> Option<String> {
    let title = title.trim();
    if title.is_empty() {
        return None;
    }
    let mut name = title.to_string();
    if !name.to_ascii_lowercase().ends_with(".md") {
        name.push_str(".md");
    }
    if !is_safe_file_name(&name) {
        return None;
    }
    Some(name)
}

/// Normalize a user-entered folder path into safe components.
pub fn normalize_folder_path(path: &str) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for part in path.replace('\\', "/").split('/') {
        let part = part.trim();
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." || !is_safe_file_name(part) {
            return None;
        }
        out.push(part);
    }
    if out.as_os_str().is_empty() {
        None
    } else {
        Some(out)
    }
}

/// Ensure a path's components are all normal and relative.
pub fn is_contained_relative(path: &Path) -> bool {
    !path.is_absolute()
        && path
            .components()
            .all(|component| matches!(component, Component::Normal(_) | Component::CurDir))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn note_id_normalizes_separators() {
        let id = NoteId::parse("notes\\ideas\\nodus.md").unwrap();
        assert_eq!(id.as_path(), Path::new("notes/ideas/nodus.md"));
        assert_eq!(id.title(), "nodus");
        assert_eq!(id.key(), "notes/ideas/nodus.md");
    }

    #[test]
    fn note_id_rejects_escape_and_absolute() {
        assert!(NoteId::parse("../secret.md").is_none());
        assert!(NoteId::parse("notes/../../secret.md").is_none());
        let absolute = std::env::current_dir().unwrap().join("secret.md");
        assert!(NoteId::parse(absolute).is_none());
        assert!(NoteId::parse("").is_none());
    }

    #[test]
    fn review_normalized_note_ids_reject_drive_prefixes_and_round_trip() {
        for raw in ["./C:report.md", ".//./z:/report.md", r".\D:report.md"] {
            assert!(NoteId::parse(raw).is_none(), "{raw}");
            assert!(serde_json::from_value::<NoteId>(serde_json::json!(raw)).is_err());
        }
        for raw in ["./Reports/C.md", r".\folder\file.md", "./a//b.md"] {
            let id = NoteId::parse(raw).unwrap();
            let encoded = serde_json::to_string(&id).unwrap();
            assert_eq!(serde_json::from_str::<NoteId>(&encoded).unwrap(), id);
        }
    }

    #[test]
    fn audit_deserialization_enforces_note_identity() {
        for invalid in [
            "",
            "../other.md",
            "/rooted.md",
            "C:report.md",
            "C:/external.md",
        ] {
            assert!(NoteId::parse(invalid).is_none(), "{invalid}");
            assert!(
                serde_json::from_value::<NoteId>(serde_json::json!(invalid)).is_err(),
                "{invalid}"
            );
        }
        let restored: NoteId =
            serde_json::from_value(serde_json::json!("folder/./Note.md")).unwrap();
        assert_eq!(restored.to_string(), "folder/Note.md");
    }

    #[test]
    fn from_absolute_requires_root() {
        let root = Path::new("C:/vault");
        let id = NoteId::from_absolute(root, Path::new("C:/vault/a/b.md")).unwrap();
        assert_eq!(id.to_string(), "a/b.md");
        assert!(NoteId::from_absolute(root, Path::new("C:/other/b.md")).is_none());
    }

    #[test]
    fn file_names_are_validated() {
        assert!(is_safe_file_name("My note"));
        assert!(!is_safe_file_name("a/b"));
        assert!(!is_safe_file_name("CON"));
        assert!(!is_safe_file_name("trailing."));
        assert_eq!(note_file_name("Hello").as_deref(), Some("Hello.md"));
        assert_eq!(note_file_name("Hello.md").as_deref(), Some("Hello.md"));
        assert!(note_file_name("bad/name").is_none());
    }
}
