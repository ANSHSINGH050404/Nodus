//! Design tokens. Dark-only v1, muted amber accent.

use gpui::Hsla;

pub const fn hsla(h: f32, s: f32, l: f32, a: f32) -> Hsla {
    Hsla { h, s, l, a }
}

// Surfaces
pub const BG: Hsla = hsla(220.0 / 360.0, 0.12, 0.07, 1.0);
pub const SURFACE: Hsla = hsla(220.0 / 360.0, 0.10, 0.10, 1.0);
pub const SURFACE_2: Hsla = hsla(220.0 / 360.0, 0.10, 0.13, 1.0);
pub const SURFACE_HOVER: Hsla = hsla(220.0 / 360.0, 0.10, 0.16, 1.0);
pub const OVERLAY: Hsla = hsla(220.0 / 360.0, 0.12, 0.15, 1.0);
pub const BACKDROP: Hsla = hsla(220.0 / 360.0, 0.20, 0.03, 0.72);

// Text
pub const FG: Hsla = hsla(220.0 / 360.0, 0.10, 0.92, 1.0);
pub const MUTED: Hsla = hsla(220.0 / 360.0, 0.08, 0.62, 1.0);
pub const DIM: Hsla = hsla(220.0 / 360.0, 0.08, 0.44, 1.0);

// Lines
pub const BORDER: Hsla = hsla(220.0 / 360.0, 0.10, 0.18, 1.0);
pub const BORDER_STRONG: Hsla = hsla(220.0 / 360.0, 0.10, 0.27, 1.0);

// Accent (muted amber)
pub const ACCENT: Hsla = hsla(38.0 / 360.0, 0.78, 0.62, 1.0);
pub const ACCENT_SOFT: Hsla = hsla(38.0 / 360.0, 0.78, 0.62, 0.14);
pub const ACCENT_DIM: Hsla = hsla(38.0 / 360.0, 0.40, 0.32, 1.0);
pub const ACCENT_FG: Hsla = hsla(38.0 / 360.0, 0.30, 0.10, 1.0);

// Status
pub const DANGER: Hsla = hsla(0.0, 0.70, 0.62, 1.0);
pub const DANGER_SOFT: Hsla = hsla(0.0, 0.70, 0.62, 0.14);
pub const SUCCESS: Hsla = hsla(140.0 / 360.0, 0.55, 0.55, 1.0);
pub const SUCCESS_SOFT: Hsla = hsla(140.0 / 360.0, 0.55, 0.55, 0.14);
pub const WARNING: Hsla = hsla(42.0 / 360.0, 0.82, 0.60, 1.0);

// Syntax & Semantic Highlights
pub const LINK: Hsla = hsla(205.0 / 360.0, 0.72, 0.66, 1.0);
pub const WIKILINK: Hsla = hsla(38.0 / 360.0, 0.80, 0.66, 1.0);
pub const CODE_FG: Hsla = hsla(165.0 / 360.0, 0.48, 0.68, 1.0);
pub const CODE_BG: Hsla = hsla(220.0 / 360.0, 0.12, 0.12, 1.0);
pub const QUOTE_BG: Hsla = hsla(220.0 / 360.0, 0.10, 0.10, 0.6);
pub const SELECTION: Hsla = hsla(38.0 / 360.0, 0.75, 0.58, 0.22);
pub const ACTIVE_LINE: Hsla = hsla(220.0 / 360.0, 0.12, 0.11, 0.75);
pub const MATCH_BG: Hsla = hsla(46.0 / 360.0, 0.85, 0.55, 0.28);
pub const MATCH_ACTIVE_BG: Hsla = hsla(32.0 / 360.0, 0.90, 0.55, 0.52);

// Layout dimensions
pub const HEADER_HEIGHT: f32 = 38.0;
pub const TAB_BAR_HEIGHT: f32 = 34.0;
pub const STATUS_BAR_HEIGHT: f32 = 24.0;
pub const INSPECTOR_WIDTH: f32 = 296.0;

// Typography
pub const MONO_FONT: &str = "Consolas";
pub const UI_FONT: &str = ".SystemUIFont";
