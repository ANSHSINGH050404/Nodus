//! Built-in theme identities and the offline Rune color catalog.
//! The two JSON assets are unmodified from anomalyco/opencode-rune
//! ff194298891b4ece852afba504eb5726ad48d4bc, apps/desktop/assets.

use serde::{Deserialize, Serialize};
use std::{collections::HashMap, sync::LazyLock};

pub const DEFAULT_THEME: &str = "rune:nodus";

/// Brand accent for the default dark theme.
pub const NODUS_ACCENT_DARK: &str = "#A8D5C2ff";
/// Darker brand accent used on light surfaces to keep text contrast.
pub const NODUS_ACCENT_LIGHT: &str = "#285D52ff";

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
        .chain(std::iter::once(nodus_brand()))
        .chain(classic.into_iter().map(|(id, name, palette)| ThemeEntry {
            id: format!("classic:{id}"),
            name: name.into(),
            source: Source::Classic(palette),
        }))
        .collect()
});

/// The app's own Rune entry. Imported themes keep their exact source colours;
/// this one carries the current Nodus brand palette in both appearances.
fn nodus_brand() -> ThemeEntry {
    ThemeEntry {
        id: "rune:nodus".into(),
        name: "Nodus".into(),
        source: Source::Rune {
            light: nodus_tokens(true),
            dark: nodus_tokens(false),
        },
    }
}

fn nodus_tokens(light: bool) -> Tokens {
    let entries: &[(&str, &str)] = if light {
        &[
            ("background-bg-base", "#F7F7F0ff"),
            ("background-bg-layer-01", "#EDF1E9ff"),
            ("background-bg-layer-02", "#E2EAE1ff"),
            ("background-bg-layer-03", "#D5E0D7ff"),
            ("background-bg-deep", "#EEF2EBff"),
            ("background-stronger", "#E8EDE5ff"),
            ("surface-raised-base-hover", "#DCE6DDff"),
            ("border-border-base", "#D2DDD4ff"),
            ("border-border-strong", "#B5C8BCff"),
            ("border-border-focus", NODUS_ACCENT_LIGHT),
            ("text-text-base", "#1C2926ff"),
            ("text-text-muted", "#4F6259ff"),
            ("text-text-faint", "#53665Cff"),
            ("text-text-contrast", "#F7F7F0ff"),
            ("text-text-inverse", "#F7F7F0ff"),
            ("text-text-accent", NODUS_ACCENT_LIGHT),
            ("text-text-accent-hover", "#204C43ff"),
            ("text-text-code-accent", NODUS_ACCENT_LIGHT),
            ("background-bg-accent", NODUS_ACCENT_LIGHT),
            ("state-bg-info", "#DEEAE2ff"),
            ("state-border-info", "#709F8Aff"),
            ("state-fg-info", NODUS_ACCENT_LIGHT),
            ("text-text-wikilink", "#285D52ff"),
            ("syntax-comment", "#5C5C5Cff"),
            ("syntax-string", "#198B43ff"),
            ("syntax-keyword", "#C83D8Bff"),
            ("syntax-constant", "#007B80ff"),
            ("syntax-type", "#5230C2ff"),
            ("syntax-variable", "#171717ff"),
            ("syntax-punctuation", "#6F6F6Fff"),
            ("icon-icon-accent", NODUS_ACCENT_LIGHT),
            ("icon-icon-accent-hover", "#204C43ff"),
        ]
    } else {
        &[
            ("background-bg-base", "#191F22ff"),
            ("background-bg-layer-01", "#232F33ff"),
            ("background-bg-layer-02", "#29383Bff"),
            ("background-bg-layer-03", "#324347ff"),
            ("background-bg-deep", "#172023ff"),
            ("background-stronger", "#151D20ff"),
            ("surface-raised-base-hover", "#293A3Cff"),
            ("border-border-base", "#303D40ff"),
            ("border-border-strong", "#4B6160ff"),
            ("border-border-focus", NODUS_ACCENT_DARK),
            ("text-text-base", "#F2EDE2ff"),
            ("text-text-muted", "#BAC6C1ff"),
            ("text-text-faint", "#A3B5ACff"),
            ("text-text-contrast", "#162A24ff"),
            ("text-text-inverse", "#191F22ff"),
            ("text-text-accent", NODUS_ACCENT_DARK),
            ("text-text-accent-hover", "#C3E3D5ff"),
            ("text-text-code-accent", NODUS_ACCENT_DARK),
            ("background-bg-accent", NODUS_ACCENT_DARK),
            ("state-bg-info", "#243B37ff"),
            ("state-border-info", "#6E9C8Aff"),
            ("state-fg-info", NODUS_ACCENT_DARK),
            ("text-text-wikilink", "#A8D5C2ff"),
            ("syntax-comment", "#AEAEAEff"),
            ("syntax-string", "#96E3A6ff"),
            ("syntax-keyword", "#F799C6ff"),
            ("syntax-constant", "#93E9F6ff"),
            ("syntax-type", "#9E99F7ff"),
            ("syntax-variable", "#EDEDEDff"),
            ("syntax-punctuation", "#707070ff"),
            ("icon-icon-accent", NODUS_ACCENT_DARK),
            ("icon-icon-accent-hover", "#C3E3D5ff"),
        ]
    };
    entries
        .iter()
        .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
        .collect()
}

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
        assert_eq!(ids.len(), 55);
        assert_eq!(matching("rune").len(), 48);
        assert_eq!(matching("classic").len(), 7);
        assert_eq!(matching("Nord").len(), 2);
        assert_eq!(matching("Nodus").len(), 2);
        assert_eq!(matching("classic NODUS")[0].id, "classic:nodus");
        assert_eq!(matching("rune nodus")[0].id, "rune:nodus");
        assert_eq!(matching("classic NORD")[0].id, "classic:nord");
        assert_eq!(matching("rune one dark")[0].id, "rune:one-dark");
        assert!(matching("no such theme").is_empty());
    }
}
