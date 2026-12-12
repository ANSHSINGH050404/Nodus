//! Plan dropped Markdown imports separately from the user-confirmed copies.
use super::{Workspace, fs, is_ignored, safe_join};
use crate::notes::{NoteId, is_markdown_path, is_safe_file_name};
use anyhow::{Context, Result, ensure};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

#[derive(Default)]
pub(crate) struct ImportPlan {
    pub files: Vec<Import>,
    pub existing: usize,
    pub skipped: usize,
}

pub(crate) struct Import {
    parent: PathBuf,
    source: PathBuf,
    target: NoteId,
}

impl ImportPlan {
    pub fn build(root: &Path, paths: &[PathBuf]) -> Result<Self> {
        let destination_root = std::fs::canonicalize(root)?;
        let mut plan = Self::default();
        let mut reserved = HashSet::new();
        for path in paths {
            let metadata = std::fs::symlink_metadata(path)?;
            if fs::is_link(&metadata) {
                plan.skipped += 1;
                continue;
            }
            // Compare resolved roots before walking anything. An ancestor of
            // the workspace would otherwise import the workspace into itself.
            let path = std::fs::canonicalize(path)?;
            if path.starts_with(&destination_root)
                || (metadata.is_dir() && destination_root.starts_with(&path))
            {
                plan.skipped += 1;
                continue;
            }
            let (parent, sources) = if metadata.is_dir() {
                let workspace = Workspace::open(&path)?;
                let mut pending = vec![workspace.tree()];
                let mut files = Vec::new();
                while let Some(node) = pending.pop() {
                    if node.is_folder() {
                        pending.extend(&node.children);
                    } else {
                        files.push(node.path.clone());
                    }
                }
                (path, files)
            } else if metadata.is_file() {
                (
                    path.parent().context("missing source folder")?.to_owned(),
                    vec![PathBuf::from(path.file_name().context("missing filename")?)],
                )
            } else {
                plan.skipped += 1;
                continue;
            };
            for source in sources {
                if !source.iter().all(|part| {
                    part.to_str()
                        .is_some_and(|name| is_safe_file_name(name) && !is_ignored(name))
                }) {
                    plan.skipped += 1;
                    continue;
                }
                let mut destination = source.clone();
                if !is_markdown_path(&source) {
                    if !source
                        .extension()
                        .and_then(|ext| ext.to_str())
                        .is_some_and(|ext| {
                            ext.eq_ignore_ascii_case("mdown") || ext.eq_ignore_ascii_case("mkd")
                        })
                    {
                        plan.skipped += 1;
                        continue;
                    }
                    destination.set_extension("md");
                }
                let target = NoteId::parse(destination).context("invalid note name")?;
                if safe_join(root, target.as_path())?.try_exists()?
                    || !reserved.insert(target.key())
                {
                    plan.existing += 1;
                } else {
                    plan.files.push(Import {
                        parent: parent.clone(),
                        source,
                        target,
                    });
                }
            }
        }
        Ok(plan)
    }
}

impl Import {
    pub fn copy(&self, root: &Path) -> Result<()> {
        // safe_join checks descendants. Recheck the planned root itself
        // after confirmation, including redirects in its ancestors.
        let parent = std::fs::symlink_metadata(&self.parent)?;
        ensure!(
            parent.is_dir()
                && !fs::is_link(&parent)
                && std::fs::canonicalize(&self.parent)? == self.parent,
            "the import source folder changed"
        );
        let source = safe_join(&self.parent, &self.source)?;
        ensure!(source.is_file(), "not a regular file");
        let contents = fs::read_note(&source)?;
        if let Some(parent) = self.target.parent() {
            std::fs::create_dir_all(safe_join(root, &parent)?)?;
        }
        fs::write_new_note(&safe_join(root, self.target.as_path())?, &contents)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::atomic_write;

    #[test]
    fn review_rejects_overlapping_directories_in_both_directions() {
        let projects = tempfile::tempdir().unwrap();
        let root = projects.path().join("Notes");
        let child = root.join("Folder");
        std::fs::create_dir_all(&child).unwrap();
        atomic_write(&child.join("A.md"), "original").unwrap();
        atomic_write(&projects.path().join("Outside.md"), "outside").unwrap();
        let paths = [
            projects.path().to_owned(),
            root.clone(),
            child.clone(),
            child.join(".."),
        ];
        for _ in 0..2 {
            let plan = ImportPlan::build(&root, &paths).unwrap();
            assert!(plan.files.is_empty());
            assert_eq!(plan.skipped, paths.len());
        }
    }

    #[cfg(any(unix, windows))]
    #[test]
    fn review_confirmation_rechecks_the_dropped_root() {
        let base = tempfile::tempdir().unwrap();
        let output = tempfile::tempdir().unwrap();
        let dropped = base.path().join("input");
        let other = base.path().join("unrelated");
        std::fs::create_dir(&dropped).unwrap();
        std::fs::create_dir(&other).unwrap();
        atomic_write(&dropped.join("A.md"), "planned").unwrap();
        atomic_write(&other.join("A.md"), "different").unwrap();
        let plan = ImportPlan::build(output.path(), std::slice::from_ref(&dropped)).unwrap();
        assert_eq!(plan.files.len(), 1);
        std::fs::rename(&dropped, base.path().join("moved")).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&other, &dropped).unwrap();
        #[cfg(windows)]
        assert!(std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command",
                "New-Item -ItemType Junction -Path $env:NODUS_TEST_LINK -Target $env:NODUS_TEST_TARGET -ErrorAction Stop | Out-Null"])
            .env("NODUS_TEST_LINK", &dropped).env("NODUS_TEST_TARGET", &other)
            .status().unwrap().success());
        assert!(plan.files[0].copy(output.path()).is_err());
        assert!(!output.path().join("A.md").exists());
    }

    #[test]
    fn imports_files_and_nested_notes_only_after_confirmation() {
        let source = tempfile::tempdir().unwrap();
        let workspace = tempfile::tempdir().unwrap();
        let root = workspace.path();
        let file = source.path().join("A.MD");
        let folder = source.path().join("folder");
        std::fs::create_dir_all(folder.join("sub")).unwrap();
        atomic_write(&file, "direct").unwrap();
        atomic_write(&folder.join("sub/B.markdown"), "大\r\n").unwrap();
        atomic_write(&folder.join("C.mkd"), "legacy").unwrap();
        atomic_write(&folder.join("skip.txt"), "skip").unwrap();
        let plan = ImportPlan::build(root, &[file.clone(), file, folder]).unwrap();
        assert_eq!((plan.files.len(), plan.existing, plan.skipped), (3, 1, 1));
        assert!(Workspace::open(root).unwrap().is_empty());
        for file in plan.files {
            file.copy(root).unwrap();
            assert!(file.copy(root).is_err());
        }
        assert_eq!(fs::read_note(&root.join("A.MD")).unwrap(), "direct");
        assert_eq!(
            fs::read_note(&root.join("sub/B.markdown")).unwrap(),
            "大\r\n"
        );
        assert_eq!(fs::read_note(&root.join("C.md")).unwrap(), "legacy");
    }
}
