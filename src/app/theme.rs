//! Render the Rune catalog and original Classic palettes using shared GPUI tokens.

use crate::markdown::code::Token;
use crate::themes::{Classic, Source, ThemeEntry, rune_color};
use gpui::Hsla;
use std::{collections::HashMap, sync::LazyLock};

// Resolve once so that browsing the picker never recalculates contrast during paint.
static PALETTES: LazyLock<HashMap<&str, [[Theme; 2]; 2]>> = LazyLock::new(|| {
    crate::themes::CATALOG
        .iter()
        .map(|entry| {
            let variants = [false, true].map(|light| {
                let original = palette(entry, light);
                [original, original.increased_contrast()]
            });
            (entry.id.as_str(), variants)
        })
        .collect()
});

pub fn resolve(
    id: &str,
    preferences: &crate::preferences::Preferences,
    system_is_light: bool,
) -> Theme {
    let light = preferences.color_scheme.is_light(system_is_light);
    let variants = PALETTES
        .get(id)
        .unwrap_or_else(|| &PALETTES[crate::themes::DEFAULT_THEME]);
    variants[light as usize][preferences.increase_contrast as usize]
}

pub const fn hsla(h: f32, s: f32, l: f32, a: f32) -> Hsla {
    Hsla { h, s, l, a }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Syntax {
    keyword: Hsla,
    number: Hsla,
    type_name: Hsla,
    variable: Hsla,
    comment: Hsla,
    punctuation: Hsla,
}

/// All design tokens for one theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Theme {
    // Surfaces
    pub bg: Hsla,
    pub surface: Hsla,
    pub surface_2: Hsla,
    pub surface_hover: Hsla,
    pub overlay: Hsla,
    pub backdrop: Hsla,

    // Text
    pub fg: Hsla,
    pub muted: Hsla,
    pub dim: Hsla,

    // Lines
    pub border: Hsla,
    pub border_strong: Hsla,

    // Accent
    pub accent: Hsla,
    pub accent_soft: Hsla,
    pub accent_dim: Hsla,
    pub accent_fg: Hsla,
    pub button_bg: Hsla,
    pub focus: Hsla,

    // Status
    pub danger: Hsla,
    pub danger_soft: Hsla,
    pub success: Hsla,
    pub success_soft: Hsla,
    pub warning: Hsla,

    // Syntax & Semantic Highlights
    pub link: Hsla,
    pub wikilink: Hsla,
    pub code_fg: Hsla,
    pub code_bg: Hsla,
    pub quote_bg: Hsla,
    pub selection: Hsla,
    pub active_line: Hsla,
    pub match_bg: Hsla,
    pub match_active_bg: Hsla,

    pub shell: Hsla,
    pub row_active: Hsla,
    pub code_block_bg: Hsla,
    syntax: Option<Syntax>,
}

impl Theme {
    /// Neutral graphite surfaces with a restrained violet accent.
    pub const fn dark() -> Self {
        Self {
            bg: hsla(0.0, 0.0, 0.105, 1.0),
            surface: hsla(0.0, 0.0, 0.13, 1.0),
            surface_2: hsla(0.0, 0.0, 0.16, 1.0),
            surface_hover: hsla(0.0, 0.0, 0.195, 1.0),
            overlay: hsla(0.0, 0.0, 0.17, 1.0),
            backdrop: hsla(0.0, 0.0, 0.025, 0.76),
            fg: hsla(0.0, 0.0, 0.88, 1.0),
            muted: hsla(0.0, 0.0, 0.61, 1.0),
            dim: hsla(0.0, 0.0, 0.54, 1.0),
            border: hsla(0.0, 0.0, 0.205, 1.0),
            border_strong: hsla(0.0, 0.0, 0.28, 1.0),
            accent: hsla(263.0 / 360.0, 0.60, 0.70, 1.0),
            accent_soft: hsla(263.0 / 360.0, 0.60, 0.70, 0.14),
            accent_dim: hsla(263.0 / 360.0, 0.42, 0.43, 1.0),
            accent_fg: hsla(263.0 / 360.0, 0.30, 0.12, 1.0),
            button_bg: hsla(263.0 / 360.0, 0.60, 0.70, 1.0),
            focus: hsla(263.0 / 360.0, 0.60, 0.70, 1.0),
            danger: hsla(0.0, 0.70, 0.62, 1.0),
            danger_soft: hsla(0.0, 0.70, 0.62, 0.14),
            success: hsla(140.0 / 360.0, 0.55, 0.55, 1.0),
            success_soft: hsla(140.0 / 360.0, 0.55, 0.55, 0.14),
            warning: hsla(42.0 / 360.0, 0.82, 0.60, 1.0),
            link: hsla(205.0 / 360.0, 0.72, 0.70, 1.0),
            wikilink: hsla(263.0 / 360.0, 0.68, 0.75, 1.0),
            code_fg: hsla(165.0 / 360.0, 0.48, 0.68, 1.0),
            code_bg: hsla(0.0, 0.0, 0.14, 1.0),
            quote_bg: hsla(0.0, 0.0, 0.13, 0.6),
            selection: hsla(263.0 / 360.0, 0.62, 0.60, 0.24),
            active_line: hsla(0.0, 0.0, 0.13, 0.75),
            match_bg: hsla(46.0 / 360.0, 0.85, 0.55, 0.28),
            match_active_bg: hsla(32.0 / 360.0, 0.90, 0.55, 0.52),
            shell: hsla(0.0, 0.0, 0.13, 1.0),
            row_active: hsla(263.0 / 360.0, 0.60, 0.70, 0.14),
            code_block_bg: hsla(0.0, 0.0, 0.14, 1.0),
            syntax: None,
        }
    }

    /// Nord — arctic north, cool blue-grey.
    pub const fn nord() -> Self {
        Self {
            bg: hsla(229.0 / 360.0, 0.24, 0.07, 1.0),
            surface: hsla(229.0 / 360.0, 0.24, 0.10, 1.0),
            surface_2: hsla(229.0 / 360.0, 0.24, 0.13, 1.0),
            surface_hover: hsla(229.0 / 360.0, 0.24, 0.16, 1.0),
            overlay: hsla(229.0 / 360.0, 0.24, 0.15, 1.0),
            backdrop: hsla(229.0 / 360.0, 0.20, 0.03, 0.72),
            fg: hsla(211.0 / 360.0, 0.16, 0.92, 1.0),
            muted: hsla(211.0 / 360.0, 0.14, 0.62, 1.0),
            dim: hsla(211.0 / 360.0, 0.12, 0.54, 1.0),
            border: hsla(229.0 / 360.0, 0.24, 0.18, 1.0),
            border_strong: hsla(229.0 / 360.0, 0.24, 0.27, 1.0),
            accent: hsla(206.0 / 360.0, 0.78, 0.62, 1.0),
            accent_soft: hsla(206.0 / 360.0, 0.78, 0.62, 0.14),
            accent_dim: hsla(206.0 / 360.0, 0.40, 0.32, 1.0),
            accent_fg: hsla(206.0 / 360.0, 0.30, 0.10, 1.0),
            button_bg: hsla(206.0 / 360.0, 0.78, 0.62, 1.0),
            focus: hsla(206.0 / 360.0, 0.78, 0.62, 1.0),
            danger: hsla(0.0, 0.70, 0.62, 1.0),
            danger_soft: hsla(0.0, 0.70, 0.62, 0.14),
            success: hsla(160.0 / 360.0, 0.55, 0.55, 1.0),
            success_soft: hsla(160.0 / 360.0, 0.55, 0.55, 0.14),
            warning: hsla(42.0 / 360.0, 0.82, 0.60, 1.0),
            link: hsla(206.0 / 360.0, 0.72, 0.66, 1.0),
            wikilink: hsla(206.0 / 360.0, 0.80, 0.66, 1.0),
            code_fg: hsla(190.0 / 360.0, 0.48, 0.68, 1.0),
            code_bg: hsla(229.0 / 360.0, 0.12, 0.12, 1.0),
            quote_bg: hsla(229.0 / 360.0, 0.10, 0.10, 0.6),
            selection: hsla(206.0 / 360.0, 0.75, 0.58, 0.22),
            active_line: hsla(229.0 / 360.0, 0.12, 0.11, 0.75),
            match_bg: hsla(46.0 / 360.0, 0.85, 0.55, 0.28),
            match_active_bg: hsla(32.0 / 360.0, 0.90, 0.55, 0.52),
            shell: hsla(229.0 / 360.0, 0.24, 0.10, 1.0),
            row_active: hsla(206.0 / 360.0, 0.78, 0.62, 0.14),
            code_block_bg: hsla(229.0 / 360.0, 0.12, 0.12, 1.0),
            syntax: None,
        }
    }

    /// Dracula — dark purple/pink.
    pub const fn dracula() -> Self {
        Self {
            bg: hsla(280.0 / 360.0, 0.17, 0.08, 1.0),
            surface: hsla(280.0 / 360.0, 0.17, 0.11, 1.0),
            surface_2: hsla(280.0 / 360.0, 0.17, 0.14, 1.0),
            surface_hover: hsla(280.0 / 360.0, 0.17, 0.18, 1.0),
            overlay: hsla(280.0 / 360.0, 0.17, 0.16, 1.0),
            backdrop: hsla(280.0 / 360.0, 0.20, 0.03, 0.72),
            fg: hsla(280.0 / 360.0, 0.08, 0.92, 1.0),
            muted: hsla(280.0 / 360.0, 0.08, 0.62, 1.0),
            dim: hsla(280.0 / 360.0, 0.08, 0.55, 1.0),
            border: hsla(280.0 / 360.0, 0.17, 0.18, 1.0),
            border_strong: hsla(280.0 / 360.0, 0.17, 0.27, 1.0),
            accent: hsla(300.0 / 360.0, 0.78, 0.62, 1.0),
            accent_soft: hsla(300.0 / 360.0, 0.78, 0.62, 0.14),
            accent_dim: hsla(300.0 / 360.0, 0.40, 0.32, 1.0),
            accent_fg: hsla(300.0 / 360.0, 0.30, 0.10, 1.0),
            button_bg: hsla(300.0 / 360.0, 0.78, 0.62, 1.0),
            focus: hsla(300.0 / 360.0, 0.78, 0.62, 1.0),
            danger: hsla(340.0 / 360.0, 0.70, 0.62, 1.0),
            danger_soft: hsla(340.0 / 360.0, 0.70, 0.62, 0.14),
            success: hsla(140.0 / 360.0, 0.55, 0.55, 1.0),
            success_soft: hsla(140.0 / 360.0, 0.55, 0.55, 0.14),
            warning: hsla(42.0 / 360.0, 0.82, 0.60, 1.0),
            link: hsla(240.0 / 360.0, 0.72, 0.66, 1.0),
            wikilink: hsla(300.0 / 360.0, 0.80, 0.66, 1.0),
            code_fg: hsla(100.0 / 360.0, 0.48, 0.68, 1.0),
            code_bg: hsla(280.0 / 360.0, 0.12, 0.12, 1.0),
            quote_bg: hsla(280.0 / 360.0, 0.10, 0.10, 0.6),
            selection: hsla(300.0 / 360.0, 0.75, 0.58, 0.22),
            active_line: hsla(280.0 / 360.0, 0.12, 0.11, 0.75),
            match_bg: hsla(46.0 / 360.0, 0.85, 0.55, 0.28),
            match_active_bg: hsla(32.0 / 360.0, 0.90, 0.55, 0.52),
            shell: hsla(280.0 / 360.0, 0.17, 0.11, 1.0),
            row_active: hsla(300.0 / 360.0, 0.78, 0.62, 0.14),
            code_block_bg: hsla(280.0 / 360.0, 0.12, 0.12, 1.0),
            syntax: None,
        }
    }

    /// Catppuccin Mocha — warm brown/mauve.
    pub const fn catppuccin_mocha() -> Self {
        Self {
            bg: hsla(325.0 / 360.0, 0.21, 0.07, 1.0),
            surface: hsla(325.0 / 360.0, 0.21, 0.10, 1.0),
            surface_2: hsla(325.0 / 360.0, 0.21, 0.13, 1.0),
            surface_hover: hsla(325.0 / 360.0, 0.21, 0.16, 1.0),
            overlay: hsla(325.0 / 360.0, 0.21, 0.15, 1.0),
            backdrop: hsla(325.0 / 360.0, 0.20, 0.03, 0.72),
            fg: hsla(325.0 / 360.0, 0.12, 0.92, 1.0),
            muted: hsla(325.0 / 360.0, 0.12, 0.62, 1.0),
            dim: hsla(325.0 / 360.0, 0.12, 0.55, 1.0),
            border: hsla(325.0 / 360.0, 0.21, 0.18, 1.0),
            border_strong: hsla(325.0 / 360.0, 0.21, 0.27, 1.0),
            accent: hsla(310.0 / 360.0, 0.78, 0.62, 1.0),
            accent_soft: hsla(310.0 / 360.0, 0.78, 0.62, 0.14),
            accent_dim: hsla(310.0 / 360.0, 0.40, 0.32, 1.0),
            accent_fg: hsla(310.0 / 360.0, 0.30, 0.10, 1.0),
            button_bg: hsla(310.0 / 360.0, 0.78, 0.62, 1.0),
            focus: hsla(310.0 / 360.0, 0.78, 0.62, 1.0),
            danger: hsla(0.0, 0.70, 0.62, 1.0),
            danger_soft: hsla(0.0, 0.70, 0.62, 0.14),
            success: hsla(100.0 / 360.0, 0.55, 0.55, 1.0),
            success_soft: hsla(100.0 / 360.0, 0.55, 0.55, 0.14),
            warning: hsla(42.0 / 360.0, 0.82, 0.60, 1.0),
            link: hsla(210.0 / 360.0, 0.72, 0.66, 1.0),
            wikilink: hsla(310.0 / 360.0, 0.80, 0.66, 1.0),
            code_fg: hsla(160.0 / 360.0, 0.48, 0.68, 1.0),
            code_bg: hsla(325.0 / 360.0, 0.12, 0.12, 1.0),
            quote_bg: hsla(325.0 / 360.0, 0.10, 0.10, 0.6),
            selection: hsla(310.0 / 360.0, 0.75, 0.58, 0.22),
            active_line: hsla(325.0 / 360.0, 0.12, 0.11, 0.75),
            match_bg: hsla(46.0 / 360.0, 0.85, 0.55, 0.28),
            match_active_bg: hsla(32.0 / 360.0, 0.90, 0.55, 0.52),
            shell: hsla(325.0 / 360.0, 0.21, 0.10, 1.0),
            row_active: hsla(310.0 / 360.0, 0.78, 0.62, 0.14),
            code_block_bg: hsla(325.0 / 360.0, 0.12, 0.12, 1.0),
            syntax: None,
        }
    }

    /// One Dark — Atom's dark theme.
    pub const fn one_dark() -> Self {
        Self {
            bg: hsla(210.0 / 360.0, 0.11, 0.08, 1.0),
            surface: hsla(210.0 / 360.0, 0.11, 0.11, 1.0),
            surface_2: hsla(210.0 / 360.0, 0.11, 0.14, 1.0),
            surface_hover: hsla(210.0 / 360.0, 0.11, 0.17, 1.0),
            overlay: hsla(210.0 / 360.0, 0.11, 0.15, 1.0),
            backdrop: hsla(210.0 / 360.0, 0.20, 0.03, 0.72),
            fg: hsla(210.0 / 360.0, 0.08, 0.92, 1.0),
            muted: hsla(210.0 / 360.0, 0.08, 0.62, 1.0),
            dim: hsla(210.0 / 360.0, 0.08, 0.54, 1.0),
            border: hsla(210.0 / 360.0, 0.11, 0.18, 1.0),
            border_strong: hsla(210.0 / 360.0, 0.11, 0.27, 1.0),
            accent: hsla(255.0 / 360.0, 0.78, 0.70, 1.0),
            accent_soft: hsla(255.0 / 360.0, 0.78, 0.70, 0.14),
            accent_dim: hsla(255.0 / 360.0, 0.40, 0.32, 1.0),
            accent_fg: hsla(255.0 / 360.0, 0.30, 0.06, 1.0),
            button_bg: hsla(255.0 / 360.0, 0.78, 0.70, 1.0),
            focus: hsla(255.0 / 360.0, 0.78, 0.70, 1.0),
            danger: hsla(350.0 / 360.0, 0.70, 0.62, 1.0),
            danger_soft: hsla(350.0 / 360.0, 0.70, 0.62, 0.14),
            success: hsla(130.0 / 360.0, 0.55, 0.55, 1.0),
            success_soft: hsla(130.0 / 360.0, 0.55, 0.55, 0.14),
            warning: hsla(42.0 / 360.0, 0.82, 0.60, 1.0),
            link: hsla(220.0 / 360.0, 0.72, 0.66, 1.0),
            wikilink: hsla(255.0 / 360.0, 0.80, 0.66, 1.0),
            code_fg: hsla(100.0 / 360.0, 0.48, 0.68, 1.0),
            code_bg: hsla(210.0 / 360.0, 0.12, 0.12, 1.0),
            quote_bg: hsla(210.0 / 360.0, 0.10, 0.10, 0.6),
            selection: hsla(255.0 / 360.0, 0.75, 0.58, 0.22),
            active_line: hsla(210.0 / 360.0, 0.12, 0.11, 0.75),
            match_bg: hsla(46.0 / 360.0, 0.85, 0.55, 0.28),
            match_active_bg: hsla(32.0 / 360.0, 0.90, 0.55, 0.52),
            shell: hsla(210.0 / 360.0, 0.11, 0.11, 1.0),
            row_active: hsla(255.0 / 360.0, 0.78, 0.70, 0.14),
            code_block_bg: hsla(210.0 / 360.0, 0.12, 0.12, 1.0),
            syntax: None,
        }
    }

    /// Classic Nodus — the original charcoal and amber palette, preserved for
    /// profiles that selected it. The current brand theme is `rune:nodus`.
    pub const fn nodus() -> Self {
        Self {
            bg: hsla(210.0 / 360.0, 1.0 / 24.0, 8.0 / 85.0, 1.0),
            surface: hsla(210.0 / 360.0, 0.05, 0.125, 1.0),
            surface_2: hsla(210.0 / 360.0, 0.06, 0.16, 1.0),
            surface_hover: hsla(210.0 / 360.0, 0.07, 0.20, 1.0),
            overlay: hsla(210.0 / 360.0, 0.05, 0.14, 1.0),
            backdrop: hsla(210.0 / 360.0, 0.08, 0.02, 0.78),
            fg: hsla(42.0 / 360.0, 0.15, 0.91, 1.0),
            muted: hsla(42.0 / 360.0, 0.08, 0.64, 1.0),
            dim: hsla(42.0 / 360.0, 0.06, 0.57, 1.0),
            border: hsla(210.0 / 360.0, 0.08, 0.20, 1.0),
            border_strong: hsla(210.0 / 360.0, 0.08, 0.29, 1.0),
            // HSLA equivalent of brand Amber #F5B64C.
            accent: hsla(37.633136 / 360.0, 0.894180, 0.629412, 1.0),
            accent_soft: hsla(37.6 / 360.0, 0.90, 0.63, 0.16),
            accent_dim: hsla(38.0 / 360.0, 0.55, 0.40, 1.0),
            accent_fg: hsla(210.0 / 360.0, 0.06, 0.10, 1.0),
            button_bg: hsla(37.633136 / 360.0, 0.894180, 0.629412, 1.0),
            focus: hsla(37.633136 / 360.0, 0.894180, 0.629412, 1.0),
            danger: hsla(2.0 / 360.0, 0.68, 0.63, 1.0),
            danger_soft: hsla(2.0 / 360.0, 0.68, 0.63, 0.16),
            success: hsla(145.0 / 360.0, 0.52, 0.56, 1.0),
            success_soft: hsla(145.0 / 360.0, 0.52, 0.56, 0.16),
            warning: hsla(42.0 / 360.0, 0.82, 0.60, 1.0),
            link: hsla(205.0 / 360.0, 0.72, 0.70, 1.0),
            wikilink: hsla(37.6 / 360.0, 0.90, 0.68, 1.0),
            code_fg: hsla(165.0 / 360.0, 0.48, 0.68, 1.0),
            code_bg: hsla(210.0 / 360.0, 0.06, 0.115, 1.0),
            quote_bg: hsla(210.0 / 360.0, 0.05, 0.115, 0.7),
            selection: hsla(37.6 / 360.0, 0.90, 0.63, 0.24),
            active_line: hsla(210.0 / 360.0, 0.05, 0.115, 0.8),
            match_bg: hsla(37.6 / 360.0, 0.90, 0.63, 0.30),
            match_active_bg: hsla(37.6 / 360.0, 0.92, 0.58, 0.56),
            shell: hsla(210.0 / 360.0, 0.05, 0.125, 1.0),
            row_active: hsla(37.6 / 360.0, 0.90, 0.63, 0.16),
            code_block_bg: hsla(210.0 / 360.0, 0.06, 0.115, 1.0),
            syntax: None,
        }
    }

    /// Light — warm paper surfaces with a darker amber accent for contrast.
    pub const fn light() -> Self {
        Self {
            bg: hsla(40.0 / 360.0, 0.33, 0.975, 1.0),
            surface: hsla(40.0 / 360.0, 0.28, 0.947, 1.0),
            surface_2: hsla(40.0 / 360.0, 0.24, 0.914, 1.0),
            surface_hover: hsla(40.0 / 360.0, 0.22, 0.876, 1.0),
            overlay: hsla(40.0 / 360.0, 0.38, 0.988, 1.0),
            backdrop: hsla(210.0 / 360.0, 0.08, 0.09, 0.34),
            fg: hsla(210.0 / 360.0, 0.04, 0.14, 1.0),
            muted: hsla(40.0 / 360.0, 0.06, 0.40, 1.0),
            dim: hsla(40.0 / 360.0, 0.06, 0.40, 1.0),
            border: hsla(40.0 / 360.0, 0.16, 0.84, 1.0),
            border_strong: hsla(40.0 / 360.0, 0.14, 0.72, 1.0),
            accent: hsla(37.6 / 360.0, 0.80, 0.31, 1.0),
            accent_soft: hsla(37.6 / 360.0, 0.72, 0.46, 0.16),
            accent_dim: hsla(37.6 / 360.0, 0.60, 0.66, 1.0),
            accent_fg: hsla(40.0 / 360.0, 0.25, 0.98, 1.0),
            button_bg: hsla(37.6 / 360.0, 0.80, 0.31, 1.0),
            focus: hsla(37.6 / 360.0, 0.80, 0.31, 1.0),
            danger: hsla(2.0 / 360.0, 0.62, 0.42, 1.0),
            danger_soft: hsla(2.0 / 360.0, 0.62, 0.42, 0.14),
            success: hsla(150.0 / 360.0, 0.48, 0.32, 1.0),
            success_soft: hsla(150.0 / 360.0, 0.48, 0.32, 0.14),
            warning: hsla(35.0 / 360.0, 0.80, 0.38, 1.0),
            link: hsla(208.0 / 360.0, 0.68, 0.38, 1.0),
            wikilink: hsla(37.6 / 360.0, 0.72, 0.40, 1.0),
            code_fg: hsla(174.0 / 360.0, 0.60, 0.28, 1.0),
            code_bg: hsla(40.0 / 360.0, 0.20, 0.92, 1.0),
            quote_bg: hsla(40.0 / 360.0, 0.20, 0.93, 0.8),
            selection: hsla(37.6 / 360.0, 0.75, 0.50, 0.22),
            active_line: hsla(40.0 / 360.0, 0.20, 0.94, 0.9),
            match_bg: hsla(37.6 / 360.0, 0.80, 0.55, 0.34),
            match_active_bg: hsla(37.6 / 360.0, 0.82, 0.48, 0.55),
            shell: hsla(40.0 / 360.0, 0.28, 0.947, 1.0),
            row_active: hsla(37.6 / 360.0, 0.72, 0.46, 0.16),
            code_block_bg: hsla(40.0 / 360.0, 0.20, 0.92, 1.0),
            syntax: None,
        }
    }
}

/// Classic palettes ignore the requested appearance.
pub fn palette(entry: &ThemeEntry, is_light: bool) -> Theme {
    let overrides = match &entry.source {
        Source::Classic(classic) => {
            return match classic {
                Classic::Nodus => Theme::nodus(),
                Classic::Dark => Theme::dark(),
                Classic::Light => Theme::light(),
                Classic::Nord => Theme::nord(),
                Classic::Dracula => Theme::dracula(),
                Classic::CatppuccinMocha => Theme::catppuccin_mocha(),
                Classic::OneDark => Theme::one_dark(),
            };
        }
        Source::Rune { light, dark } => {
            if is_light {
                light
            } else {
                dark
            }
        }
    };
    let color = |key| Hsla::from(gpui::rgba(rune_color(overrides, is_light, key)));
    let accent = color("text-text-accent");
    let surface = color("background-bg-layer-01");
    let warning = color("state-fg-warning");
    let shell = color("background-bg-deep");
    let wikilink = if overrides.contains_key("text-text-wikilink") {
        color("text-text-wikilink")
    } else {
        color("syntax-type")
    };
    Theme {
        bg: color("background-bg-base"),
        surface,
        surface_2: color("background-bg-layer-02"),
        surface_hover: color("background-bg-layer-03"),
        overlay: surface,
        backdrop: color("overlay-simple-overlay-scrim"),
        fg: color("text-text-base"),
        muted: color("text-text-muted"),
        dim: color("text-text-faint"),
        border: color("border-border-base"),
        border_strong: color("border-border-strong"),
        focus: color("border-border-focus"),
        accent,
        accent_soft: color("state-bg-info"),
        accent_dim: color("state-border-info"),
        button_bg: color("background-bg-accent"),
        accent_fg: color("text-text-contrast"),
        danger: color("state-fg-danger"),
        danger_soft: color("state-bg-danger"),
        success: color("state-fg-success"),
        success_soft: color("state-bg-success"),
        warning,
        link: color("text-text-code-accent"),
        wikilink,
        code_fg: color("syntax-string"),
        code_bg: color("surface-raised-base-hover"),
        quote_bg: surface,
        selection: accent.opacity(0.24),
        active_line: surface.opacity(0.8),
        match_bg: warning.opacity(0.28),
        match_active_bg: warning.opacity(0.52),
        shell,
        row_active: if entry.id == "rune:nodus" {
            color("state-bg-info")
        } else {
            shell.blend(color("overlay-simple-overlay-pressed"))
        },
        code_block_bg: color("background-stronger"),
        syntax: Some(Syntax {
            keyword: color("syntax-keyword"),
            number: color("syntax-constant"),
            type_name: color("syntax-type"),
            variable: color("syntax-variable"),
            comment: color("syntax-comment"),
            punctuation: color("syntax-punctuation"),
        }),
    }
}

fn luminance(color: Hsla) -> f32 {
    let rgb = color.to_rgb();
    let linear = |channel: f32| {
        if channel <= 0.04045 {
            channel / 12.92
        } else {
            ((channel + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(rgb.r) + 0.7152 * linear(rgb.g) + 0.0722 * linear(rgb.b)
}

fn contrast(a: Hsla, b: Hsla) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

fn readable(color: Hsla, backgrounds: &[Hsla]) -> Hsla {
    let ratio = |c| {
        backgrounds
            .iter()
            .map(|&bg| contrast(c, bg))
            .fold(f32::MAX, f32::min)
    };
    if ratio(color) >= 4.5 {
        return color;
    }
    let black = hsla(0.0, 0.0, 0.0, 1.0);
    let white = hsla(0.0, 0.0, 1.0, 1.0);
    let target = if ratio(black) > ratio(white) {
        black
    } else {
        white
    };
    // Keep as much of the source hue as possible.
    for step in 1..=32 {
        let candidate = color.blend(target.opacity(step as f32 / 32.0));
        if ratio(candidate) >= 4.5 {
            return candidate;
        }
    }
    target
}

impl Theme {
    pub fn inline_code_fg(self) -> Hsla {
        if self.syntax.is_some() {
            self.fg
        } else {
            self.code_fg
        }
    }

    pub fn token_color(&self, token: Token) -> Hsla {
        let Some(syntax) = self.syntax else {
            return self.code_fg;
        };
        match token {
            Token::Plain => self.muted,
            Token::Keyword => syntax.keyword,
            Token::Number => syntax.number,
            Token::Type => syntax.type_name,
            Token::Identifier => syntax.variable,
            Token::String => self.code_fg,
            Token::Comment => syntax.comment,
            Token::Punctuation => syntax.punctuation,
        }
    }

    pub fn increased_contrast(mut self) -> Self {
        let surfaces = [
            self.bg,
            self.surface,
            self.surface_2,
            self.surface_hover,
            self.overlay,
            self.bg.blend(self.accent_soft),
            self.surface.blend(self.accent_soft),
            self.bg.blend(self.selection),
            self.code_bg,
            self.code_block_bg,
            self.shell,
            self.shell.blend(self.row_active),
        ];
        for color in [
            &mut self.fg,
            &mut self.muted,
            &mut self.dim,
            &mut self.accent,
            &mut self.link,
            &mut self.wikilink,
            &mut self.code_fg,
            &mut self.focus,
            &mut self.danger,
            &mut self.success,
            &mut self.warning,
        ] {
            *color = readable(*color, &surfaces);
        }
        if let Some(syntax) = &mut self.syntax {
            for color in [
                &mut syntax.keyword,
                &mut syntax.number,
                &mut syntax.type_name,
                &mut syntax.variable,
                &mut syntax.comment,
                &mut syntax.punctuation,
            ] {
                *color = readable(*color, &[self.code_block_bg, self.bg.blend(self.selection)]);
            }
        }
        self.accent_fg = readable(self.accent_fg, &[self.button_bg]);
        self
    }
}

// Backward-compatible module-level constants pointing to the Dark theme.
pub const BG: Hsla = Theme::dark().bg;
pub const SURFACE: Hsla = Theme::dark().surface;
pub const SURFACE_2: Hsla = Theme::dark().surface_2;
pub const SURFACE_HOVER: Hsla = Theme::dark().surface_hover;
pub const OVERLAY: Hsla = Theme::dark().overlay;
pub const BACKDROP: Hsla = Theme::dark().backdrop;
pub const FG: Hsla = Theme::dark().fg;
pub const MUTED: Hsla = Theme::dark().muted;
pub const DIM: Hsla = Theme::dark().dim;
pub const BORDER: Hsla = Theme::dark().border;
pub const BORDER_STRONG: Hsla = Theme::dark().border_strong;
pub const ACCENT: Hsla = Theme::dark().accent;
pub const ACCENT_SOFT: Hsla = Theme::dark().accent_soft;
pub const ACCENT_DIM: Hsla = Theme::dark().accent_dim;
pub const ACCENT_FG: Hsla = Theme::dark().accent_fg;
pub const DANGER: Hsla = Theme::dark().danger;
pub const DANGER_SOFT: Hsla = Theme::dark().danger_soft;
pub const SUCCESS: Hsla = Theme::dark().success;
pub const SUCCESS_SOFT: Hsla = Theme::dark().success_soft;
pub const WARNING: Hsla = Theme::dark().warning;
pub const LINK: Hsla = Theme::dark().link;
pub const WIKILINK: Hsla = Theme::dark().wikilink;
pub const CODE_FG: Hsla = Theme::dark().code_fg;
pub const CODE_BG: Hsla = Theme::dark().code_bg;
pub const QUOTE_BG: Hsla = Theme::dark().quote_bg;
pub const SELECTION: Hsla = Theme::dark().selection;
pub const ACTIVE_LINE: Hsla = Theme::dark().active_line;
pub const MATCH_BG: Hsla = Theme::dark().match_bg;
pub const MATCH_ACTIVE_BG: Hsla = Theme::dark().match_active_bg;

// Shared geometry: compact native controls on a consistent four-pixel rhythm.
pub const CONTROL_HEIGHT: f32 = 32.0;
pub const CONTROL_RADIUS: f32 = 6.0;
pub const PANEL_RADIUS: f32 = 10.0;
pub const ROW_HEIGHT: f32 = 28.0;
pub const SPACE_1: f32 = 4.0;
pub const SPACE_2: f32 = 8.0;
pub const SPACE_3: f32 = 12.0;
pub const SPACE_4: f32 = 16.0;
pub const SPACE_5: f32 = 20.0;
pub const SPACE_6: f32 = 24.0;
pub const PANEL_PADDING: f32 = 16.0;
pub const PICKER_WIDTH: f32 = 520.0;
pub const HEADER_HEIGHT: f32 = 44.0;
pub const TAB_BAR_HEIGHT: f32 = 36.0;
pub const STATUS_BAR_HEIGHT: f32 = 24.0;
pub const INSPECTOR_WIDTH: f32 = 240.0;
pub const CONTEXT_MIN_WIDTH: f32 = 860.0;
pub const CONTEXT_OUTLINE_MAX_HEIGHT: f32 = 320.0;
pub const SETTINGS_WIDTH: f32 = 920.0;
pub const SETTINGS_HEIGHT: f32 = 720.0;
pub const SETTINGS_NAV_WIDTH: f32 = 200.0;
pub const MIN_CONTENT_WIDTH: f32 = 480.0;
pub const SIDEBAR_MIN_WIDTH: f32 = 180.0;
pub const SIDEBAR_MAX_WIDTH: f32 = 480.0;
pub const MODAL_RADIUS: f32 = 10.0;
pub const PANEL_GAP: f32 = 8.0;
pub const SPLIT_MIN_PANE_WIDTH: f32 = 380.0;
pub const SPLIT_MIN_PANE_HEIGHT: f32 = 180.0;

std::thread_local! {
    static ACTIVE_THEME: std::cell::Cell<Theme> = std::cell::Cell::new(
        PALETTES[crate::themes::DEFAULT_THEME][0][0]
    );
}

/// Current palette on GPUI's UI thread, including legacy renderers.
pub fn active() -> Theme {
    ACTIVE_THEME.with(std::cell::Cell::get)
}

pub fn set_active(theme: Theme) {
    ACTIVE_THEME.with(|active| active.set(theme));
}

/// Estimated height used only by legacy reading-position consumers.
pub const READING_ESTIMATED_ROW_HEIGHT: f32 = 36.0;
pub const READING_OVERDRAW: f32 = 240.0;

/// Bounds for the transient editor suggestion menu.
pub const WRITING_SUGGESTIONS_WIDTH: f32 = 360.0;
pub const WRITING_SUGGESTIONS_HEIGHT: f32 = 280.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classic_nodus_keeps_original_amber_and_charcoal() {
        let theme = Theme::nodus();
        let accent = theme.accent.to_rgb();
        let expected_accent = [245.0 / 255.0, 182.0 / 255.0, 76.0 / 255.0];
        let actual_accent = [accent.r, accent.g, accent.b];
        for (actual, expected) in actual_accent.iter().zip(expected_accent) {
            assert!((actual - expected).abs() < 0.002, "accent: {accent:?}");
        }
        let bg = theme.bg.to_rgb();
        let expected_bg = [
            0x17 as f32 / 255.0,
            0x18 as f32 / 255.0,
            0x19 as f32 / 255.0,
        ];
        let actual_bg = [bg.r, bg.g, bg.b];
        for (actual, expected) in actual_bg.iter().zip(expected_bg) {
            assert!(
                (actual - expected).abs() < 0.001,
                "background: {bg:?}, actual: {actual_bg:?}, expected: {expected_bg:?}"
            );
        }
    }

    #[test]
    fn default_palettes_keep_small_text_and_primary_actions_readable() {
        for theme in [Theme::nodus(), Theme::light()] {
            for (foreground, background) in [
                (theme.fg, theme.bg),
                (theme.muted, theme.surface),
                (theme.dim, theme.surface),
                (theme.accent_fg, theme.accent),
            ] {
                let a = luminance(foreground);
                let b = luminance(background);
                let ratio = (a.max(b) + 0.05) / (a.min(b) + 0.05);
                assert!(
                    ratio >= 4.5,
                    "small text contrast {ratio:.2} is below 4.5:1"
                );
            }
        }
    }

    #[test]
    fn primary_and_secondary_text_meet_wcag_aa_on_classic_palettes() {
        for entry in crate::themes::matching("Classic") {
            let name = &entry.name;
            let theme = palette(entry, false);
            assert_eq!(theme, palette(entry, true));
            assert!(
                contrast(theme.fg, theme.bg) >= 7.0,
                "{name} foreground contrast"
            );
            assert!(
                contrast(theme.muted, theme.bg) >= 4.5,
                "{name} muted contrast {}",
                contrast(theme.muted, theme.bg)
            );
            assert!(
                contrast(theme.dim, theme.bg) >= 3.0,
                "{name} dim (icons/line numbers) contrast {}",
                contrast(theme.dim, theme.bg)
            );
            assert!(
                contrast(theme.accent_fg, theme.accent) >= 4.5,
                "{name} primary-button contrast {}",
                contrast(theme.accent_fg, theme.accent)
            );
        }
        assert!(contrast(Theme::light().muted, Theme::light().surface) >= 4.5);
        assert!(contrast(Theme::nodus().muted, Theme::nodus().surface) >= 4.5);
    }

    #[test]
    fn opencode_inherits_base_and_overrides_syntax() {
        let entry = crate::themes::find("rune:oc-2").unwrap();
        let light = palette(entry, true);
        let dark = palette(entry, false);
        assert_eq!(light.bg, Hsla::from(gpui::rgb(0xffffff)));
        assert_eq!(dark.bg, Hsla::from(gpui::rgb(0x161616)));
        assert_eq!(light.code_fg, Hsla::from(gpui::rgb(0x198b43)));
        assert_eq!(dark.code_fg, Hsla::from(gpui::rgb(0x96e3a6)));
        assert_eq!(dark.border, Hsla::from(gpui::rgba(0xffffff1a)));
    }

    #[test]
    fn default_is_branded_nodus_with_mint_in_dark() {
        use crate::themes::ColorScheme;

        let mut prefs = crate::preferences::Preferences::default();
        assert_eq!(prefs.theme_id, "rune:nodus");
        let dark = resolve(&prefs.theme_id, &prefs, true);
        assert_eq!(dark, resolve(&prefs.theme_id, &prefs, false));
        assert_eq!(dark.shell, Hsla::from(gpui::rgb(0x172023)));
        assert_eq!(dark.bg, Hsla::from(gpui::rgb(0x191f22)));
        assert_eq!(dark.surface, Hsla::from(gpui::rgb(0x232f33)));
        assert_eq!(dark.accent, Hsla::from(gpui::rgb(0xa8d5c2)));
        assert_eq!(dark.accent_fg, Hsla::from(gpui::rgb(0x162a24)));

        prefs.color_scheme = ColorScheme::Light;
        let light = resolve(&prefs.theme_id, &prefs, false);
        assert_eq!(light.bg, Hsla::from(gpui::rgb(0xf7f7f0)));
        assert_eq!(light.accent, Hsla::from(gpui::rgb(0x285d52)));
    }

    #[test]
    fn branded_nodus_preserves_status_colors() {
        let entry = crate::themes::find("rune:nodus").unwrap();
        let base = crate::themes::find("rune:oc-2").unwrap();
        let brand = palette(entry, false);
        let reference = palette(base, false);
        assert_eq!(brand.danger, reference.danger);
        assert_eq!(brand.danger_soft, reference.danger_soft);
        assert_eq!(brand.success, reference.success);
        assert_eq!(brand.success_soft, reference.success_soft);
        assert_eq!(brand.warning, reference.warning);
    }

    #[test]
    fn branded_nodus_keeps_chrome_accents_botanical() {
        let entry = crate::themes::find("rune:nodus").unwrap();
        for light in [true, false] {
            let theme = palette(entry, light);
            for (name, color) in [
                ("accent", theme.accent),
                ("focus", theme.focus),
                ("link", theme.link),
                ("wikilink", theme.wikilink),
            ] {
                let hue = color.h * 360.0;
                assert!(
                    !(190.0..=260.0).contains(&hue),
                    "{name} hue {hue} is blue in light={light}"
                );
            }
        }
    }

    #[test]
    fn branded_nodus_pairs_meet_contrast_targets() {
        let entry = crate::themes::find("rune:nodus").unwrap();
        for light in [true, false] {
            let theme = palette(entry, light);
            for (name, fg, bg) in [
                ("fg on bg", theme.fg, theme.bg),
                ("muted on surface", theme.muted, theme.surface),
                ("accent on bg", theme.accent, theme.bg),
                ("accent on surface", theme.accent, theme.surface_2),
                ("on-accent", theme.accent_fg, theme.accent),
            ] {
                assert!(
                    contrast(fg, bg) >= 4.5,
                    "{name} is {} in light={light}",
                    contrast(fg, bg)
                );
            }
            for (name, surface) in [("surface", theme.surface), ("surface_2", theme.surface_2)] {
                assert!(
                    contrast(theme.dim, surface) >= 4.5,
                    "faint text on {name} is {} in light={light}",
                    contrast(theme.dim, surface)
                );
            }
        }
    }

    #[test]
    fn system_changes_variant_and_classic_preserves_the_rune_scheme() {
        use crate::themes::ColorScheme;
        let mut prefs = crate::preferences::Preferences {
            color_scheme: ColorScheme::System,
            ..Default::default()
        };
        let nord = crate::themes::find("rune:nord").unwrap();
        for light in [true, false] {
            assert_eq!(resolve(&nord.id, &prefs, light), palette(nord, light));
        }
        prefs.color_scheme = ColorScheme::Light;
        assert_eq!(resolve("classic:nord", &prefs, true), Theme::nord());
        assert_eq!(resolve(&nord.id, &prefs, false), palette(nord, true));
        prefs.color_scheme = ColorScheme::Dark;
        assert_eq!(resolve(&nord.id, &prefs, true), palette(nord, false));
        assert_ne!(palette(nord, false), Theme::nord());
        assert_ne!(palette(nord, false), palette(nord, true));
    }

    #[test]
    fn every_variant_can_increase_contrast() {
        for entry in crate::themes::CATALOG.iter() {
            for light in [true, false] {
                let theme = palette(entry, light).increased_contrast();
                for fg in [
                    theme.fg,
                    theme.muted,
                    theme.dim,
                    theme.accent,
                    theme.link,
                    theme.wikilink,
                    theme.code_fg,
                    theme.focus,
                    theme.success,
                    theme.danger,
                    theme.warning,
                ] {
                    for bg in [
                        theme.bg,
                        theme.surface,
                        theme.surface_2,
                        theme.shell,
                        theme.shell.blend(theme.row_active),
                        theme.code_bg,
                        theme.code_block_bg,
                        theme.surface.blend(theme.accent_soft),
                        theme.bg.blend(theme.selection),
                    ] {
                        assert!(
                            contrast(fg, bg) >= 4.5,
                            "{} light={light} {fg:?} on {bg:?}",
                            entry.id
                        );
                    }
                }
                for token in [
                    Token::Plain,
                    Token::Keyword,
                    Token::Number,
                    Token::Type,
                    Token::Identifier,
                    Token::String,
                    Token::Comment,
                    Token::Punctuation,
                ] {
                    assert!(
                        contrast(theme.token_color(token), theme.code_block_bg) >= 4.5,
                        "{} light={light} {token:?}",
                        entry.id
                    );
                }
                assert!(contrast(theme.accent_fg, theme.button_bg) >= 4.5);
            }
        }
    }
}
