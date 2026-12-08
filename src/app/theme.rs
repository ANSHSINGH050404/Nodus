//! Design tokens with multiple themes.
//!
//! Defines a `Theme` struct and the available palettes (Nodus, Light, Dark,
//! Nord, Dracula, Catppuccin Mocha, One Dark). The active theme lives on
//! `NodusRoot.theme` and components read it through `root.theme()`. `System`
//! resolves to the light or brand palette from the OS appearance.

use gpui::Hsla;

pub const fn hsla(h: f32, s: f32, l: f32, a: f32) -> Hsla {
    Hsla { h, s, l, a }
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

    // Typography
    pub mono_font: &'static str,
    pub ui_font: &'static str,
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
            dim: hsla(0.0, 0.0, 0.43, 1.0),
            border: hsla(0.0, 0.0, 0.205, 1.0),
            border_strong: hsla(0.0, 0.0, 0.28, 1.0),
            accent: hsla(263.0 / 360.0, 0.60, 0.70, 1.0),
            accent_soft: hsla(263.0 / 360.0, 0.60, 0.70, 0.14),
            accent_dim: hsla(263.0 / 360.0, 0.42, 0.43, 1.0),
            accent_fg: hsla(263.0 / 360.0, 0.30, 0.12, 1.0),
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
            mono_font: "Consolas",
            ui_font: ".SystemUIFont",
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
            dim: hsla(211.0 / 360.0, 0.14, 0.44, 1.0),
            border: hsla(229.0 / 360.0, 0.24, 0.18, 1.0),
            border_strong: hsla(229.0 / 360.0, 0.24, 0.27, 1.0),
            accent: hsla(206.0 / 360.0, 0.78, 0.62, 1.0),
            accent_soft: hsla(206.0 / 360.0, 0.78, 0.62, 0.14),
            accent_dim: hsla(206.0 / 360.0, 0.40, 0.32, 1.0),
            accent_fg: hsla(206.0 / 360.0, 0.30, 0.10, 1.0),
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
            mono_font: "Consolas",
            ui_font: ".SystemUIFont",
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
            dim: hsla(280.0 / 360.0, 0.08, 0.44, 1.0),
            border: hsla(280.0 / 360.0, 0.17, 0.18, 1.0),
            border_strong: hsla(280.0 / 360.0, 0.17, 0.27, 1.0),
            accent: hsla(300.0 / 360.0, 0.78, 0.62, 1.0),
            accent_soft: hsla(300.0 / 360.0, 0.78, 0.62, 0.14),
            accent_dim: hsla(300.0 / 360.0, 0.40, 0.32, 1.0),
            accent_fg: hsla(300.0 / 360.0, 0.30, 0.10, 1.0),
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
            mono_font: "Consolas",
            ui_font: ".SystemUIFont",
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
            dim: hsla(325.0 / 360.0, 0.12, 0.44, 1.0),
            border: hsla(325.0 / 360.0, 0.21, 0.18, 1.0),
            border_strong: hsla(325.0 / 360.0, 0.21, 0.27, 1.0),
            accent: hsla(310.0 / 360.0, 0.78, 0.62, 1.0),
            accent_soft: hsla(310.0 / 360.0, 0.78, 0.62, 0.14),
            accent_dim: hsla(310.0 / 360.0, 0.40, 0.32, 1.0),
            accent_fg: hsla(310.0 / 360.0, 0.30, 0.10, 1.0),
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
            mono_font: "Consolas",
            ui_font: ".SystemUIFont",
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
            dim: hsla(210.0 / 360.0, 0.08, 0.44, 1.0),
            border: hsla(210.0 / 360.0, 0.11, 0.18, 1.0),
            border_strong: hsla(210.0 / 360.0, 0.11, 0.27, 1.0),
            accent: hsla(255.0 / 360.0, 0.78, 0.62, 1.0),
            accent_soft: hsla(255.0 / 360.0, 0.78, 0.62, 0.14),
            accent_dim: hsla(255.0 / 360.0, 0.40, 0.32, 1.0),
            accent_fg: hsla(255.0 / 360.0, 0.30, 0.10, 1.0),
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
            mono_font: "Consolas",
            ui_font: ".SystemUIFont",
        }
    }

    /// Nodus — charcoal surfaces with the amber brand accent.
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
            dim: hsla(42.0 / 360.0, 0.06, 0.45, 1.0),
            border: hsla(210.0 / 360.0, 0.08, 0.20, 1.0),
            border_strong: hsla(210.0 / 360.0, 0.08, 0.29, 1.0),
            // HSLA equivalent of brand Amber #F5B64C.
            accent: hsla(37.633136 / 360.0, 0.894180, 0.629412, 1.0),
            accent_soft: hsla(37.6 / 360.0, 0.90, 0.63, 0.16),
            accent_dim: hsla(38.0 / 360.0, 0.55, 0.40, 1.0),
            accent_fg: hsla(210.0 / 360.0, 0.06, 0.10, 1.0),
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
            mono_font: "Consolas",
            ui_font: ".SystemUIFont",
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
            dim: hsla(40.0 / 360.0, 0.05, 0.56, 1.0),
            border: hsla(40.0 / 360.0, 0.16, 0.84, 1.0),
            border_strong: hsla(40.0 / 360.0, 0.14, 0.72, 1.0),
            accent: hsla(37.6 / 360.0, 0.72, 0.46, 1.0),
            accent_soft: hsla(37.6 / 360.0, 0.72, 0.46, 0.16),
            accent_dim: hsla(37.6 / 360.0, 0.60, 0.66, 1.0),
            accent_fg: hsla(40.0 / 360.0, 0.25, 0.98, 1.0),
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
            mono_font: "Consolas",
            ui_font: ".SystemUIFont",
        }
    }
}

/// The theme name that follows the operating system's light/dark appearance.
pub const SYSTEM_THEME: &str = "System";

/// All concrete palettes available to the renderer.
pub const ALL_THEMES: [(&str, Theme); 7] = [
    ("Nodus", Theme::nodus()),
    ("Dark", Theme::dark()),
    ("Light", Theme::light()),
    ("Nord", Theme::nord()),
    ("Dracula", Theme::dracula()),
    ("Catppuccin Mocha", Theme::catppuccin_mocha()),
    ("One Dark", Theme::one_dark()),
];

/// Resolve a saved preference name to a concrete palette.
///
/// `System` maps to [`Theme::light`] on light appearances and [`Theme::nodus`]
/// on dark appearances. Unknown names fall back to the brand palette.
pub fn resolve(name: &str, system_is_light: bool) -> Theme {
    if name == SYSTEM_THEME {
        return if system_is_light {
            Theme::light()
        } else {
            Theme::nodus()
        };
    }
    ALL_THEMES
        .iter()
        .find(|(theme_name, _)| *theme_name == name)
        .map(|(_, theme)| *theme)
        .unwrap_or_else(Theme::nodus)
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

pub const HEADER_HEIGHT: f32 = 38.0;
pub const TAB_BAR_HEIGHT: f32 = 34.0;
pub const STATUS_BAR_HEIGHT: f32 = 24.0;
pub const INSPECTOR_WIDTH: f32 = 296.0;
pub const MONO_FONT: &str = "Consolas";
pub const UI_FONT: &str = ".SystemUIFont";

std::thread_local! {
    #[allow(clippy::missing_const_for_thread_local)] // Initializer already uses a const block.
    static ACTIVE_THEME: std::cell::Cell<Theme> = const { std::cell::Cell::new(Theme::nodus()) };
}

/// Current palette on GPUI's UI thread, including legacy renderers.
pub fn active() -> Theme {
    ACTIVE_THEME.with(std::cell::Cell::get)
}

pub fn set_active(theme: Theme) {
    ACTIVE_THEME.with(|active| active.set(theme));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nodus_brand_colors_match_amber_and_charcoal() {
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
    fn every_saved_theme_name_resolves_to_a_palette() {
        assert!(crate::preferences::THEME_NAMES.contains(&SYSTEM_THEME));
        for name in crate::preferences::THEME_NAMES {
            if name == SYSTEM_THEME {
                continue;
            }
            let theme = resolve(name, false);
            assert_eq!(
                theme,
                ALL_THEMES
                    .iter()
                    .find(|(candidate, _)| *candidate == name)
                    .map(|(_, theme)| *theme)
                    .expect("preference theme must exist in ALL_THEMES")
            );
        }
    }

    #[test]
    fn system_follows_appearance_and_unknown_names_fall_back_to_brand() {
        assert_eq!(resolve(SYSTEM_THEME, true), Theme::light());
        assert_eq!(resolve(SYSTEM_THEME, false), Theme::nodus());
        assert_eq!(resolve("missing", false), Theme::nodus());
    }
}
