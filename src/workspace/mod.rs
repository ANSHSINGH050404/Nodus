//! Workspace discovery and the file tree shown in the explorer.
//!
//! A workspace is a plain folder. Opening one scans it on a background thread
//! and produces an immutable tree plus the list of Markdown notes. Nothing in
//! this module writes to the workspace.

mod fs;
pub(crate) mod import;
mod lease;
pub use lease::WorkspaceLease;

pub use fs::{
    atomic_write, atomic_write_if_unchanged, content_revision, create_folder, create_note,
    create_note_with_contents, delete_entry, modified_time, move_entry, open_external, read_note,
    rename_entry, safe_join, unique_path,
};

use anyhow::{Context, Result, bail};
use std::fs as std_fs;
use std::path::{Path, PathBuf};

use crate::notes::{NoteId, is_markdown_path};

/// What an entry in the explorer is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileKind {
    Folder,
    Note,
    Image,
    Other,
}

impl FileKind {
    fn from_path(path: &Path) -> Self {
        if path.is_dir() {
            FileKind::Folder
        } else if is_markdown_path(path) {
            FileKind::Note
        } else if is_image_path(path) {
            FileKind::Image
        } else {
            FileKind::Other
        }
    }

    pub fn is_folder(self) -> bool {
        matches!(self, FileKind::Folder)
    }

    pub fn is_note(self) -> bool {
        matches!(self, FileKind::Note)
    }
}

/// One entry in the workspace tree. `path` is always relative to the workspace
/// root and uses the platform's separator; use `NoteId` for normalized note
/// identity.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileNode {
    pub path: PathBuf,
    pub name: String,
    pub kind: FileKind,
    pub children: Vec<FileNode>,
}

impl FileNode {
    pub fn is_folder(&self) -> bool {
        self.kind.is_folder()
    }

    /// Depth-first count of notes below this node, including itself.
    pub fn note_count(&self) -> usize {
        usize::from(self.kind.is_note())
            + self
                .children
                .iter()
                .map(FileNode::note_count)
                .sum::<usize>()
    }

    pub fn find(&self, path: &Path) -> Option<&FileNode> {
        if self.path == path {
            return Some(self);
        }
        self.children.iter().find_map(|child| child.find(path))
    }
}

/// A scanned workspace.
#[derive(Clone, Debug)]
pub struct Workspace {
    root: PathBuf,
    name: String,
    tree: FileNode,
    notes: Vec<NoteId>,
    file_count: usize,
}

impl Workspace {
    /// Open an existing folder. The path is made absolute but symlinks are not
    /// resolved, so the workspace keeps the name the user chose.
    pub fn open(root: impl AsRef<Path>) -> Result<Self> {
        let root = std::path::absolute(root.as_ref())
            .with_context(|| format!("could not resolve {}", root.as_ref().display()))?;
        if !root.is_dir() {
            bail!("{} is not a folder", root.display());
        }
        let name = root
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| root.display().to_string());

        let mut notes = Vec::new();
        let mut file_count = 0usize;
        let children = scan_children(&root, Path::new(""), 0, &mut notes, &mut file_count)?;
        let tree = FileNode {
            path: PathBuf::new(),
            name: name.clone(),
            kind: FileKind::Folder,
            children,
        };

        notes.sort();
        Ok(Self {
            root,
            name,
            tree,
            notes,
            file_count,
        })
    }

    /// Create a workspace folder if it does not exist, then open it.
    pub fn create(root: impl AsRef<Path>) -> Result<Self> {
        let root = root.as_ref();
        std_fs::create_dir_all(root)
            .with_context(|| format!("could not create {}", root.display()))?;
        Self::open(root)
    }

    pub fn create_new(root: impl AsRef<Path>) -> Result<Self> {
        let root = root.as_ref();
        std_fs::create_dir(root)
            .with_context(|| format!("could not create new workspace {}", root.display()))?;
        Self::open(root)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn tree(&self) -> &FileNode {
        &self.tree
    }

    /// Every Markdown note, sorted by relative path.
    pub fn notes(&self) -> &[NoteId] {
        &self.notes
    }

    /// Every file and folder, excluding the root.
    pub fn file_count(&self) -> usize {
        self.file_count
    }

    pub fn is_empty(&self) -> bool {
        self.file_count == 0
    }

    pub fn note_path(&self, note: &NoteId) -> PathBuf {
        note.to_absolute(&self.root)
    }

    pub fn read_note(&self, note: &NoteId) -> Result<String> {
        fs::read_note(&safe_join(&self.root, note.as_path())?)
    }

    /// Read every note for indexing. Unreadable notes are reported instead of
    /// aborting the scan.
    #[allow(clippy::type_complexity)]
    pub fn read_all_notes(&self) -> (Vec<(NoteId, String)>, Vec<(NoteId, String)>) {
        let mut loaded = Vec::with_capacity(self.notes.len());
        let mut failed = Vec::new();
        for note in &self.notes {
            match self.read_note(note) {
                Ok(text) => loaded.push((note.clone(), text)),
                Err(error) => failed.push((note.clone(), error.to_string())),
            }
        }
        (loaded, failed)
    }

    /// Re-scan the folder after external changes.
    pub fn refresh(&self) -> Result<Self> {
        Self::open(&self.root)
    }
}

fn scan_children(
    root: &Path,
    relative: &Path,
    depth: usize,
    notes: &mut Vec<NoteId>,
    file_count: &mut usize,
) -> Result<Vec<FileNode>> {
    if depth > 64 {
        bail!("folder nesting is too deep at {}", relative.display());
    }
    let directory = root.join(relative);
    let entries = std_fs::read_dir(&directory)
        .with_context(|| format!("could not read {}", directory.display()))?;
    let mut nodes = Vec::new();
    for entry in entries {
        let entry = entry.with_context(|| format!("could not read {}", directory.display()))?;
        // Never substitute a different path when a native filename cannot
        // round-trip through a normalized note identifier.
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        #[cfg(unix)]
        if name.contains('\\') {
            continue;
        }
        if is_ignored(&name) {
            continue;
        }
        let file_type = entry
            .file_type()
            .with_context(|| format!("could not inspect {}", entry.path().display()))?;
        // Symlinks are skipped: following them can escape the workspace or
        // create cycles, and the tree should reflect real folders only.
        if file_type.is_symlink() {
            continue;
        }
        #[cfg(windows)]
        if fs::is_link(&entry.metadata()?) {
            continue;
        }
        let child_relative = relative.join(&name);
        *file_count += 1;
        if file_type.is_dir() {
            let children = scan_children(root, &child_relative, depth + 1, notes, file_count)?;
            nodes.push(FileNode {
                path: child_relative,
                name,
                kind: FileKind::Folder,
                children,
            });
        } else {
            let kind = FileKind::from_path(&entry.path());
            if kind.is_note()
                && let Some(id) = NoteId::from_absolute(root, &entry.path())
            {
                notes.push(id);
            }
            nodes.push(FileNode {
                path: child_relative,
                name,
                kind,
                children: Vec::new(),
            });
        }
    }
    nodes.sort_by(|a, b| {
        b.kind
            .is_folder()
            .cmp(&a.kind.is_folder())
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.name.cmp(&b.name))
    });
    Ok(nodes)
}

/// Folders and files the explorer hides. These are build products, version
/// control internals, or editor caches, never notes a user wants to browse.
fn is_ignored(name: &str) -> bool {
    if name.starts_with('.') {
        return true;
    }
    matches!(
        name.to_ascii_lowercase().as_str(),
        "node_modules" | "target" | "dist" | "build" | "__pycache__"
    )
}

pub fn is_image_path(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            matches!(
                extension.to_ascii_lowercase().as_str(),
                "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "bmp" | "ico" | "avif"
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn sample_workspace() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::write(root.join("Alpha.md"), "# Alpha").unwrap();
        fs::write(root.join("notes.md"), "# Notes").unwrap();
        fs::write(root.join("picture.png"), b"png").unwrap();
        fs::write(root.join("data.json"), "{}").unwrap();
        fs::create_dir(root.join("Guides")).unwrap();
        fs::write(root.join("Guides/Setup.md"), "# Setup").unwrap();
        fs::create_dir(root.join("Guides/Advanced")).unwrap();
        fs::write(root.join("Guides/Advanced/Graph.md"), "# Graph").unwrap();
        fs::create_dir(root.join(".git")).unwrap();
        fs::write(root.join(".git/config"), "secret").unwrap();
        fs::create_dir(root.join("node_modules")).unwrap();
        fs::write(root.join("node_modules/pkg.md"), "# Not a note").unwrap();
        dir
    }

    #[test]
    fn scan_finds_notes_and_hides_noise() {
        let dir = sample_workspace();
        let workspace = Workspace::open(dir.path()).unwrap();
        assert_eq!(
            workspace.name(),
            dir.path().file_name().unwrap().to_string_lossy()
        );
        assert_eq!(workspace.notes().len(), 4);
        assert_eq!(workspace.file_count(), 8);
        assert!(
            workspace
                .tree()
                .find(Path::new("Guides/Advanced/Graph.md"))
                .is_some()
        );
        assert!(workspace.tree().find(Path::new(".git")).is_none());
        assert!(workspace.tree().find(Path::new("node_modules")).is_none());
    }

    #[test]
    fn folders_sort_before_files() {
        let dir = sample_workspace();
        let workspace = Workspace::open(dir.path()).unwrap();
        let names: Vec<&str> = workspace
            .tree()
            .children
            .iter()
            .map(|node| node.name.as_str())
            .collect();
        assert_eq!(names[0], "Guides");
        assert_eq!(names.last(), Some(&"picture.png"));
        assert!(names.contains(&"Alpha.md"));
    }

    #[test]
    fn kinds_are_classified() {
        let dir = sample_workspace();
        let workspace = Workspace::open(dir.path()).unwrap();
        let tree = workspace.tree();
        assert_eq!(
            tree.find(Path::new("Alpha.md")).unwrap().kind,
            FileKind::Note
        );
        assert_eq!(
            tree.find(Path::new("picture.png")).unwrap().kind,
            FileKind::Image
        );
        assert_eq!(
            tree.find(Path::new("data.json")).unwrap().kind,
            FileKind::Other
        );
        assert_eq!(
            tree.find(Path::new("Guides")).unwrap().kind,
            FileKind::Folder
        );
        assert_eq!(tree.find(Path::new("Guides")).unwrap().note_count(), 2);
    }

    #[test]
    fn reading_and_refreshing() {
        let dir = sample_workspace();
        let workspace = Workspace::open(dir.path()).unwrap();
        let note = NoteId::parse("Alpha.md").unwrap();
        assert_eq!(workspace.read_note(&note).unwrap(), "# Alpha");
        fs::write(dir.path().join("Beta.md"), "# Beta").unwrap();
        let refreshed = workspace.refresh().unwrap();
        assert_eq!(refreshed.notes().len(), 5);
    }

    #[test]
    fn create_makes_missing_folder() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Fresh");
        let workspace = Workspace::create(&root).unwrap();
        assert!(root.is_dir());
        assert!(workspace.is_empty());
    }

    #[test]
    fn opening_a_file_fails() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("not-a-folder.md");
        fs::write(&file, "x").unwrap();
        assert!(Workspace::open(file).is_err());
    }

    #[test]
    fn image_extensions_are_case_insensitive() {
        assert!(is_image_path(Path::new("a.PNG")));
        assert!(is_image_path(Path::new("a.webp")));
        assert!(!is_image_path(Path::new("a.md")));
        assert!(!is_image_path(Path::new("a")));
    }
}
