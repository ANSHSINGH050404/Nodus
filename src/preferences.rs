//! User preferences and workspace navigation bookmarks.

use anyhow::{Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};

use crate::notes::{NoteId, is_safe_file_name};

pub const THEME_NAMES: [&str; 5] = ["Dark", "Nord", "Dracula", "Catppuccin Mocha", "One Dark"];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub theme_name: String,
    pub font_size: f32,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            theme_name: "Dark".into(),
            font_size: 15.0,
        }
    }
}

impl Preferences {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            THEME_NAMES.contains(&self.theme_name.as_str()),
            "Choose one of the available themes"
        );
        ensure!(
            self.font_size.is_finite() && (12.0..=28.0).contains(&self.font_size),
            "Editor font size must be between 12 and 28 pixels"
        );
        Ok(())
    }

    pub fn normalized(mut self) -> Self {
        if !THEME_NAMES.contains(&self.theme_name.as_str()) {
            self.theme_name = "Dark".into();
        }
        if !self.font_size.is_finite() || !(12.0..=28.0).contains(&self.font_size) {
            self.font_size = 15.0;
        }
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Bookmark {
    Note { note: NoteId },
    Folder { path: PathBuf },
    Search { query: String },
}

impl Bookmark {
    pub fn validate(&self) -> Result<()> {
        match self {
            Self::Note { note } => validate_relative(note.as_path()),
            Self::Folder { path } => validate_relative(path),
            Self::Search { query } => {
                ensure!(!query.trim().is_empty(), "Search query cannot be empty");
                ensure!(query.len() <= 4096, "Search query is too long to bookmark");
                Ok(())
            }
        }
    }

    pub fn label(&self) -> String {
        match self {
            Self::Note { note } => note.to_string(),
            Self::Folder { path } => format!("Folder: {}", path.display()),
            Self::Search { query } => format!("Search: {query}"),
        }
    }

    pub fn rename_prefix(&mut self, old: &Path, new: &Path) -> bool {
        let current = match self {
            Self::Note { note } => note.as_path(),
            Self::Folder { path } => path.as_path(),
            Self::Search { .. } => return false,
        };
        let Ok(suffix) = current.strip_prefix(old) else {
            return false;
        };
        let path = new.join(suffix);
        match self {
            Self::Note { note } => {
                let Some(updated) = NoteId::parse(path) else {
                    return false;
                };
                *note = updated;
            }
            Self::Folder { path: current } => *current = path,
            Self::Search { .. } => return false,
        }
        true
    }
}

fn validate_relative(path: &Path) -> Result<()> {
    if path.as_os_str().is_empty()
        || !path.components().all(|part| match part {
            Component::Normal(name) => name.to_str().is_some_and(is_safe_file_name),
            _ => false,
        })
    {
        bail!("Bookmark must point inside the workspace");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preferences_normalize_old_or_invalid_values() {
        assert!(
            Preferences {
                theme_name: "Unknown".into(),
                font_size: 200.0
            }
            .validate()
            .is_err()
        );
        assert_eq!(
            Preferences {
                theme_name: "Unknown".into(),
                font_size: f32::NAN
            }
            .normalized(),
            Preferences::default()
        );
        let legacy: Preferences = serde_json::from_str("{}").unwrap();
        assert_eq!(legacy, Preferences::default());
    }

    #[test]
    fn bookmarks_round_trip_and_renames_keep_search_queries() {
        let mut note = Bookmark::Note {
            note: NoteId::parse("Projects/Plan.md").unwrap(),
        };
        assert!(note.rename_prefix(Path::new("Projects"), Path::new("Archive")));
        assert_eq!(note.label(), "Archive/Plan.md");
        let text = serde_json::to_string(&note).unwrap();
        assert_eq!(serde_json::from_str::<Bookmark>(&text).unwrap(), note);
        let mut query = Bookmark::Search {
            query: "tag:work path:Projects/".into(),
        };
        assert!(!query.rename_prefix(Path::new("Projects"), Path::new("Archive")));
        assert!(
            Bookmark::Folder {
                path: PathBuf::from("../outside")
            }
            .validate()
            .is_err()
        );
        assert!(Bookmark::Search { query: " ".into() }.validate().is_err());
    }
}
