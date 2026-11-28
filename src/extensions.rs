//! Declarative, local extension templates.
//!
//! Extensions are data only: this module reads JSON manifests and Markdown
//! files, and never loads or executes extension code.

use std::{
    collections::HashSet,
    fs,
    path::{Component, Path, PathBuf},
};

use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExtensionManifest {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub templates: Vec<ExtensionTemplate>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExtensionTemplate {
    pub name: String,
    pub path: PathBuf,
}

#[derive(Debug, Clone, Default)]
pub struct TemplateCatalog {
    pub templates: Vec<LoadedTemplate>,
}

#[derive(Debug, Clone)]
pub struct LoadedTemplate {
    pub extension_id: String,
    pub name: String,
    pub contents: String,
}

/// Load templates declared by `nodus-extension.json` files in immediate child
/// directories of `directory`.
///
/// Template paths must be relative paths contained in their extension folder,
/// and must point to UTF-8 Markdown files. Symlinks are allowed only when their
/// final target remains inside that folder.
pub fn load_from(directory: &Path) -> Result<TemplateCatalog> {
    let root = fs::canonicalize(directory).with_context(|| {
        format!(
            "could not open extension catalog directory {}",
            directory.display()
        )
    })?;
    ensure!(
        root.is_dir(),
        "extension catalog path is not a directory: {}",
        root.display()
    );

    let mut entries = fs::read_dir(&root)
        .with_context(|| {
            format!(
                "could not list extension catalog directory {}",
                root.display()
            )
        })?
        .collect::<std::io::Result<Vec<_>>>()
        .with_context(|| format!("could not read entries in {}", root.display()))?;
    entries.sort_by_key(|entry| entry.file_name());

    let mut catalog = TemplateCatalog::default();
    let mut ids = HashSet::new();
    let mut names = HashSet::new();

    for entry in entries {
        let file_type = entry.file_type().with_context(|| {
            format!(
                "could not inspect extension entry {}",
                entry.path().display()
            )
        })?;
        if !file_type.is_dir() {
            continue;
        }

        let extension_dir = fs::canonicalize(entry.path()).with_context(|| {
            format!(
                "could not resolve extension directory {}",
                entry.path().display()
            )
        })?;
        let manifest_path = extension_dir.join("nodus-extension.json");
        let manifest_real_path = fs::canonicalize(&manifest_path).with_context(|| {
            format!(
                "extension {} is missing nodus-extension.json",
                entry.path().display()
            )
        })?;
        ensure!(
            manifest_real_path.starts_with(&extension_dir),
            "manifest for extension directory {} resolves outside that directory",
            entry.path().display()
        );
        ensure!(
            manifest_real_path.is_file(),
            "manifest is not a file: {}",
            manifest_path.display()
        );

        let manifest_text = fs::read_to_string(&manifest_real_path).with_context(|| {
            format!(
                "could not read manifest {} as UTF-8",
                manifest_path.display()
            )
        })?;
        let manifest: ExtensionManifest = serde_json::from_str(&manifest_text)
            .with_context(|| format!("invalid manifest {}", manifest_path.display()))?;
        validate_id(&manifest.id)
            .with_context(|| format!("invalid id in {}", manifest_path.display()))?;
        validate_name(&manifest.name)
            .with_context(|| format!("invalid extension name in {}", manifest_path.display()))?;
        ensure!(
            ids.insert(manifest.id.clone()),
            "duplicate extension id {:?} in {}",
            manifest.id,
            manifest_path.display()
        );

        for template in manifest.templates {
            validate_name(&template.name)
                .with_context(|| format!("invalid template name in {}", manifest_path.display()))?;
            let normalized_name = template.name.to_lowercase();
            ensure!(
                names.insert(normalized_name),
                "duplicate template name {:?} in {}",
                template.name,
                manifest_path.display()
            );
            validate_relative_template_path(&template.path).with_context(|| {
                format!(
                    "invalid path for template {:?} in {}",
                    template.name,
                    manifest_path.display()
                )
            })?;

            let candidate = extension_dir.join(&template.path);
            let real_path = fs::canonicalize(&candidate).with_context(|| {
                format!(
                    "template {:?} does not exist: {}",
                    template.name,
                    candidate.display()
                )
            })?;
            ensure!(
                real_path.starts_with(&extension_dir),
                "template {:?} resolves outside extension directory {}",
                template.name,
                extension_dir.display()
            );
            ensure!(
                real_path.is_file(),
                "template {:?} is not a file: {}",
                template.name,
                candidate.display()
            );
            ensure!(
                real_path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("md")),
                "template {:?} must point to a Markdown (.md) file: {}",
                template.name,
                candidate.display()
            );
            let contents = fs::read_to_string(&real_path).with_context(|| {
                format!(
                    "could not read Markdown template {:?} as UTF-8: {}",
                    template.name,
                    candidate.display()
                )
            })?;

            catalog.templates.push(LoadedTemplate {
                extension_id: manifest.id.clone(),
                name: template.name,
                contents,
            });
        }
    }

    Ok(catalog)
}

fn validate_id(id: &str) -> Result<()> {
    ensure!(!id.is_empty(), "must not be empty");
    ensure!(
        id.len() <= 64
            && id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_'),
        "must be at most 64 ASCII letters, digits, hyphens, or underscores"
    );
    Ok(())
}

fn validate_name(name: &str) -> Result<()> {
    ensure!(!name.trim().is_empty(), "must not be empty or whitespace");
    ensure!(name.trim() == name, "must not start or end with whitespace");
    ensure!(
        name.chars().count() <= 128 && !name.chars().any(char::is_control),
        "must be at most 128 characters and contain no control characters"
    );
    Ok(())
}

fn validate_relative_template_path(path: &Path) -> Result<()> {
    ensure!(!path.as_os_str().is_empty(), "must not be empty");
    ensure!(!path.is_absolute(), "must be relative");
    for component in path.components() {
        match component {
            Component::Normal(_) => {}
            Component::CurDir => bail!("must not contain `.` path components"),
            Component::ParentDir => bail!("must not contain parent traversal (`..`)"),
            Component::RootDir | Component::Prefix(_) => bail!("must be relative"),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_markdown_templates_declared_by_manifest() {
        let root = tempfile::tempdir().unwrap();
        let extension = root.path().join("starter");
        fs::create_dir_all(&extension).unwrap();
        fs::write(
            extension.join("nodus-extension.json"),
            r#"{"id":"starter","name":"Starter","templates":[{"name":"Project","path":"project.md"}]}"#,
        ).unwrap();
        fs::write(
            extension.join("project.md"),
            "---\nstatus: active\n---\n# Project\n",
        )
        .unwrap();

        let catalog = load_from(root.path()).unwrap();
        assert_eq!(catalog.templates.len(), 1);
        assert_eq!(catalog.templates[0].name, "Project");
        assert_eq!(
            catalog.templates[0].contents,
            "---\nstatus: active\n---\n# Project\n"
        );
    }

    #[test]
    fn rejects_template_paths_that_escape_extension_directory() {
        let root = tempfile::tempdir().unwrap();
        let extension = root.path().join("unsafe");
        fs::create_dir_all(&extension).unwrap();
        fs::write(
            extension.join("nodus-extension.json"),
            r#"{"id":"unsafe","name":"Unsafe","templates":[{"name":"Escape","path":"../outside.md"}]}"#,
        ).unwrap();
        fs::write(root.path().join("outside.md"), "outside").unwrap();

        assert!(load_from(root.path()).is_err());
    }
}
