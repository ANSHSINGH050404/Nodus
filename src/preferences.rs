//! User preferences and workspace navigation bookmarks.

use anyhow::{Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};

use crate::notes::{NoteId, is_safe_file_name};
use crate::themes::{self, ColorScheme, DEFAULT_THEME};

fn read_theme_id<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    let saved = String::deserialize(deserializer)?;
    // Older versions saved a display name. Only Classic palettes existed then.
    Ok(themes::CATALOG
        .iter()
        .find(|t| t.id == saved || (t.fixed_scheme().is_some() && t.name == saved))
        .map_or(DEFAULT_THEME, |t| &t.id)
        .to_owned())
}

pub const MIN_FONT_SIZE: f32 = 12.0;
pub const MAX_FONT_SIZE: f32 = 28.0;
pub const DEFAULT_FONT_SIZE: f32 = 14.0;
pub const MIN_LINE_HEIGHT: f32 = 1.2;
pub const MAX_LINE_HEIGHT: f32 = 2.2;
pub const DEFAULT_LINE_HEIGHT: f32 = 1.6;
pub const MIN_EDITOR_WIDTH: f32 = 480.0;
pub const MAX_EDITOR_WIDTH: f32 = 1600.0;
pub const DEFAULT_EDITOR_WIDTH: f32 = 696.0;
const TYPOGRAPHY_VERSION: u8 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    #[serde(alias = "theme_name", deserialize_with = "read_theme_id")]
    pub theme_id: String,
    pub color_scheme: ColorScheme,
    pub increase_contrast: bool,
    /// Missing on older profiles. Only upgrade old defaults once.
    #[serde(default)]
    pub typography_version: u8,
    pub font_size: f32,
    /// Line-height multiplier for Source, Live Preview, and reading text.
    pub line_height: f32,
    /// Maximum reading column width in CSS pixels; the editor centers it.
    pub editor_width: f32,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            theme_id: DEFAULT_THEME.into(),
            color_scheme: ColorScheme::default(),
            increase_contrast: false,
            typography_version: TYPOGRAPHY_VERSION,
            font_size: DEFAULT_FONT_SIZE,
            line_height: DEFAULT_LINE_HEIGHT,
            editor_width: DEFAULT_EDITOR_WIDTH,
        }
    }
}

impl Preferences {
    pub fn reset_typography(&mut self) {
        self.font_size = DEFAULT_FONT_SIZE;
        self.line_height = DEFAULT_LINE_HEIGHT;
        self.editor_width = DEFAULT_EDITOR_WIDTH;
        self.typography_version = TYPOGRAPHY_VERSION;
    }

    pub fn validate(&self) -> Result<()> {
        ensure!(
            themes::find(&self.theme_id).is_some(),
            "Choose one of the available themes"
        );
        ensure!(
            self.font_size.is_finite() && (MIN_FONT_SIZE..=MAX_FONT_SIZE).contains(&self.font_size),
            "Editor font size must be between 12 and 28 pixels"
        );
        ensure!(
            self.line_height.is_finite()
                && (MIN_LINE_HEIGHT..=MAX_LINE_HEIGHT).contains(&self.line_height),
            "Line height must be between 1.2 and 2.2"
        );
        ensure!(
            self.editor_width.is_finite()
                && (MIN_EDITOR_WIDTH..=MAX_EDITOR_WIDTH).contains(&self.editor_width),
            "Editor width must be between 480 and 1600 pixels"
        );
        Ok(())
    }

    pub fn normalized(mut self) -> Self {
        if self.typography_version == 0 {
            if self.font_size == 15.0 {
                self.font_size = DEFAULT_FONT_SIZE;
            }
            if self.editor_width == 860.0 {
                self.editor_width = DEFAULT_EDITOR_WIDTH;
            }
            // The previous 1.6 line-height default is unchanged.
            self.typography_version = TYPOGRAPHY_VERSION;
        }
        if themes::find(&self.theme_id).is_none() {
            self.theme_id = DEFAULT_THEME.into();
        }
        if !self.font_size.is_finite() || !(MIN_FONT_SIZE..=MAX_FONT_SIZE).contains(&self.font_size)
        {
            self.font_size = DEFAULT_FONT_SIZE;
        }
        if !self.line_height.is_finite()
            || !(MIN_LINE_HEIGHT..=MAX_LINE_HEIGHT).contains(&self.line_height)
        {
            self.line_height = DEFAULT_LINE_HEIGHT;
        }
        if !self.editor_width.is_finite()
            || !(MIN_EDITOR_WIDTH..=MAX_EDITOR_WIDTH).contains(&self.editor_width)
        {
            self.editor_width = DEFAULT_EDITOR_WIDTH;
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
                theme_id: "Unknown".into(),
                font_size: 200.0,
                ..Preferences::default()
            }
            .validate()
            .is_err()
        );
        assert_eq!(
            Preferences {
                theme_id: "Unknown".into(),
                font_size: f32::NAN,
                ..Preferences::default()
            }
            .normalized(),
            Preferences::default()
        );
        let legacy: Preferences = serde_json::from_str("{}").unwrap();
        assert_eq!(legacy.normalized(), Preferences::default());
    }

    #[test]
    fn old_theme_names_keep_their_original_palette_and_custom_typography() {
        for entry in themes::matching("Classic") {
            let prefs: Preferences = serde_json::from_value(serde_json::json!({
                "theme_name": entry.name, "font_size": 18.0
            }))
            .unwrap();
            assert_eq!(prefs.theme_id, entry.id);
            assert_eq!(prefs.font_size, 18.0);
            assert_eq!(prefs.color_scheme, ColorScheme::Dark);
        }
        for old in ["System", "Unknown"] {
            let prefs: Preferences =
                serde_json::from_value(serde_json::json!({"theme_name": old})).unwrap();
            assert_eq!(prefs.normalized(), Preferences::default());
        }
    }

    #[test]
    fn old_defaults_migrate_once_and_reset_preserves_appearance() {
        let old: Preferences = serde_json::from_str(
            r#"{
            "theme_id":"rune:nord", "color_scheme":"system", "increase_contrast":true,
            "font_size":18.0, "line_height":1.8, "editor_width":860.0
        }"#,
        )
        .unwrap();
        let mut prefs = old.normalized();
        assert_eq!(prefs.font_size, 18.0);
        assert_eq!(prefs.line_height, 1.8);
        assert_eq!(prefs.editor_width, 696.0);
        prefs.font_size = 15.0;
        prefs.editor_width = 860.0;
        let saved = serde_json::to_string(&prefs).unwrap();
        assert_eq!(
            serde_json::from_str::<Preferences>(&saved)
                .unwrap()
                .normalized(),
            prefs
        );
        prefs.reset_typography();
        assert_eq!(
            (prefs.font_size, prefs.line_height, prefs.editor_width),
            (14.0, 1.6, 696.0)
        );
        assert_eq!(prefs.theme_id, "rune:nord");
        assert_eq!(prefs.color_scheme, ColorScheme::System);
        assert!(prefs.increase_contrast);
        let old: Preferences =
            serde_json::from_str(r#"{"font_size":15,"editor_width":880}"#).unwrap();
        let upgraded = old.normalized();
        assert_eq!((upgraded.font_size, upgraded.editor_width), (14.0, 880.0));
    }

    #[test]
    fn theme_identity_scheme_and_contrast_round_trip() {
        for entry in themes::CATALOG.iter() {
            let prefs = Preferences {
                theme_id: entry.id.clone(),
                color_scheme: ColorScheme::Light,
                increase_contrast: true,
                ..Preferences::default()
            };
            prefs.validate().unwrap();
            let saved = serde_json::to_string(&prefs).unwrap();
            assert_eq!(
                serde_json::from_str::<Preferences>(&saved)
                    .unwrap()
                    .normalized(),
                prefs
            );
        }
    }

    #[test]
    fn typography_preferences_validate_and_normalize() {
        let mut preferences = Preferences {
            line_height: 1.85,
            editor_width: 1040.0,
            ..Preferences::default()
        };
        assert!(preferences.validate().is_ok());
        preferences.line_height = 3.0;
        assert!(preferences.validate().is_err());
        assert_eq!(
            preferences.clone().normalized().line_height,
            DEFAULT_LINE_HEIGHT
        );
        preferences.line_height = f32::NAN;
        preferences.editor_width = -1.0;
        let normalized = preferences.normalized();
        assert_eq!(normalized.line_height, DEFAULT_LINE_HEIGHT);
        assert_eq!(normalized.editor_width, DEFAULT_EDITOR_WIDTH);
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
