//! Built-in theme identities and the offline Rune color catalog.
//! The two JSON assets are unmodified from anomalyco/opencode-rune
//! ff194298891b4ece852afba504eb5726ad48d4bc, apps/desktop/assets.

use serde::{Deserialize, Serialize};
use std::{collections::HashMap, sync::LazyLock};

pub const DEFAULT_THEME: &str = "rune:oc-2";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColorScheme {
    Light,
    #[default]
    Dark,
    #[serde(other)]
    System,
}

impl ColorScheme {
    pub fn is_light(self, system_is_light: bool) -> bool {
        match self {
            Self::System => system_is_light,
            Self::Light => true,
            Self::Dark => false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Classic {
    Nodus,
    Dark,
    Light,
    Nord,
    Dracula,
    CatppuccinMocha,
    OneDark,
}

type Tokens = HashMap<String, String>;

#[derive(Deserialize)]
struct Base {
    palette: Tokens,
    light: Tokens,
    dark: Tokens,
}

#[derive(Deserialize)]
struct Rune {
    id: String,
    name: String,
    light: Tokens,
    dark: Tokens,
}

#[derive(Debug)]
pub struct ThemeEntry {
    pub id: String,
    pub name: String,
    pub source: Source,
}

#[derive(Debug)]
pub enum Source {
    Rune { light: Tokens, dark: Tokens },
    Classic(Classic),
}

static BASE: LazyLock<Base> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../resources/opencode/theme.json"))
        .expect("valid bundled Rune base")
});

pub static CATALOG: LazyLock<Vec<ThemeEntry>> = LazyLock::new(|| {
    let rune: Vec<Rune> = serde_json::from_str(include_str!("../resources/opencode/themes.json"))
        .expect("valid bundled Rune themes");
    let classic = [
        ("nodus", "Nodus", Classic::Nodus),
        ("dark", "Dark", Classic::Dark),
        ("light", "Light", Classic::Light),
        ("nord", "Nord", Classic::Nord),
        ("dracula", "Dracula", Classic::Dracula),
        (
            "catppuccin-mocha",
            "Catppuccin Mocha",
            Classic::CatppuccinMocha,
        ),
        ("one-dark", "One Dark", Classic::OneDark),
    ];
    rune.into_iter()
        .map(|r| ThemeEntry {
            id: format!("rune:{}", r.id),
            name: r.name,
            source: Source::Rune {
                light: r.light,
                dark: r.dark,
            },
        })
        .chain(classic.into_iter().map(|(id, name, palette)| ThemeEntry {
            id: format!("classic:{id}"),
            name: name.into(),
            source: Source::Classic(palette),
        }))
        .collect()
});

impl ThemeEntry {
    pub fn fixed_scheme(&self) -> Option<ColorScheme> {
        match self.source {
            Source::Rune { .. } => None,
            Source::Classic(Classic::Light) => Some(ColorScheme::Light),
            Source::Classic(_) => Some(ColorScheme::Dark),
        }
    }

    pub fn collection(&self) -> &'static str {
        match self.source {
            Source::Rune { .. } => "Rune",
            Source::Classic(_) => "Classic",
        }
    }
}

/// Resolve literal RGBA values and named palette references after applying overrides.
pub fn rune_color(overrides: &Tokens, light: bool, key: &str) -> u32 {
    let base = if light { &BASE.light } else { &BASE.dark };
    let value = overrides.get(key).unwrap_or_else(|| &base[key]);
    let hex = if value.starts_with('#') {
        value
    } else {
        overrides.get(value).unwrap_or_else(|| &BASE.palette[value])
    };
    u32::from_str_radix(&hex[1..], 16).expect("valid bundled RGBA color")
}

pub fn find(id: &str) -> Option<&'static ThemeEntry> {
    CATALOG.iter().find(|entry| entry.id == id)
}

pub fn matching(query: &str) -> Vec<&'static ThemeEntry> {
    let query = query.trim().to_lowercase();
    CATALOG
        .iter()
        .filter(|entry| {
            let label = format!("{} {}", entry.collection(), entry.name).to_lowercase();
            query.split_whitespace().all(|word| label.contains(word))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_and_search_distinguish_classic_themes() {
        let ids: std::collections::HashSet<_> = CATALOG.iter().map(|t| &t.id).collect();
        assert_eq!(ids.len(), 54);
        assert_eq!(matching("rune").len(), 47);
        assert_eq!(matching("classic").len(), 7);
        assert_eq!(matching("Nord").len(), 2);
        assert_eq!(matching("classic NORD")[0].id, "classic:nord");
        assert_eq!(matching("rune one dark")[0].id, "rune:one-dark");
        assert!(matching("no such theme").is_empty());
    }
}
