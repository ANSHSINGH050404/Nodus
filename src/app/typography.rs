//! Shared text metrics in logical pixels. GPUI applies the display scale.
use crate::preferences::{DEFAULT_FONT_SIZE, DEFAULT_LINE_HEIGHT};
use gpui::{
    App, Bounds, Font, FontWeight, Pixels, Point, Window, WrappedLineLayout, font, point, px,
};
use std::{borrow::Cow, ops::Range};

pub const UI_FONT: &str = "Inter";
pub const MONO_FONT: &str = "OpenMono";
pub const DISPLAY_FONT: &str = "Lora";
pub const UI_SIZE: f32 = 13.0;
pub const UI_LINE_HEIGHT: f32 = 16.0;
pub const REGULAR: FontWeight = FontWeight(440.0);
pub const MEDIUM: FontWeight = FontWeight(530.0);
pub const STRONG: FontWeight = FontWeight(670.0);

pub fn install(window: &mut Window, cx: &App) {
    // GPUI's text_sm is 0.875 rem. Keep compact UI labels at 13 logical pixels.
    window.set_rem_size(px(UI_SIZE / 0.875));
    let faces: Vec<Cow<'static, [u8]>> = vec![
        Cow::Borrowed(include_bytes!("../../assets/fonts/InterVariable.ttf")),
        Cow::Borrowed(include_bytes!("../../assets/fonts/LoraVariable.ttf")),
        Cow::Borrowed(include_bytes!("../../assets/fonts/OpenMono-Regular.ttf")),
        Cow::Borrowed(include_bytes!("../../assets/fonts/OpenMono-Bold.ttf")),
        Cow::Borrowed(include_bytes!("../../assets/fonts/OpenMono-Italic.ttf")),
    ];
    if let Err(error) = cx.text_system().add_fonts(faces) {
        eprintln!("Could not register bundled fonts, using system fallback: {error}");
    }
}

pub fn face(mono: bool, weight: FontWeight) -> Font {
    Font {
        weight,
        ..font(if mono { MONO_FONT } else { UI_FONT })
    }
}

// GPUI locates a wrap boundary at the end of the previous row. A caret or
// the start of a highlight at that byte belongs at the next row's origin.
pub fn caret_position(line: &WrappedLineLayout, byte: usize, height: Pixels) -> Point<Pixels> {
    let row = line
        .wrap_boundaries()
        .binary_search_by_key(&byte, |boundary| {
            line.runs()[boundary.run_ix].glyphs[boundary.glyph_ix].index
        });
    if let Ok(row) = row {
        return point(px(0.0), height * (row + 1));
    }
    line.position_for_index(byte, height).unwrap_or_default()
}

/// Split a byte range into one rectangle per visual row, using the same
/// layout that paints the glyphs. Shared by selections, matches and code.
pub fn range_bounds(
    line: &WrappedLineLayout,
    origin: Point<Pixels>,
    height: Pixels,
    range: Range<usize>,
) -> impl Iterator<Item = Bounds<Pixels>> {
    let mut start = caret_position(line, range.start, height);
    line.wrap_boundaries()
        .iter()
        .map(|boundary| line.runs()[boundary.run_ix].glyphs[boundary.glyph_ix].index)
        .filter(move |&byte| byte > range.start && byte < range.end)
        .chain([range.end])
        .filter_map(move |end| {
            let stop = line.position_for_index(end, height)?;
            let rect = (end > range.start && stop.x > start.x).then(|| {
                Bounds::from_corners(origin + start, origin + stop + point(px(0.0), height))
            });
            start = point(px(0.0), stop.y + height);
            rect
        })
}

pub fn inline_code_background(mut bounds: Bounds<Pixels>, color: gpui::Hsla) -> gpui::PaintQuad {
    let inset = bounds.size.height * 0.11;
    bounds.origin.y += inset;
    bounds.size.height -= inset * 2.0;
    gpui::fill(bounds, color).corner_radii(px(3.0))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    pub size: f32,
    pub height: f32,
    pub weight: FontWeight,
    pub serif: bool,
}

impl Metrics {
    pub fn prose(size: f32, spacing: f32) -> Self {
        Self {
            size,
            height: size * spacing,
            weight: REGULAR,
            serif: false,
        }
    }

    fn scaled(self, size: f32, height: f32, weight: FontWeight) -> Self {
        Self {
            size: size * (self.size / DEFAULT_FONT_SIZE),
            height: height * (self.height / (DEFAULT_FONT_SIZE * DEFAULT_LINE_HEIGHT)),
            weight,
            serif: false,
        }
    }

    pub fn code(self) -> Self {
        self.scaled(13.0, 20.0, REGULAR)
    }

    pub fn heading(self, level: u8) -> Self {
        match level {
            1 => Self {
                serif: true,
                ..self.scaled(54.0, 65.0, FontWeight::NORMAL)
            },
            2 => self.scaled(20.0, 30.0, FontWeight::SEMIBOLD),
            3 => self.scaled(14.0, 21.0, STRONG),
            _ => self.scaled(14.0, 21.0, MEDIUM),
        }
    }

    pub fn face(self, mono: bool, weight: FontWeight) -> Font {
        if self.serif && !mono {
            Font {
                weight,
                ..font(DISPLAY_FONT)
            }
        } else {
            face(mono, weight)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prose_code_and_headings_share_the_user_scale() {
        let defaults = Metrics::prose(DEFAULT_FONT_SIZE, DEFAULT_LINE_HEIGHT);
        assert!((defaults.height - 22.4).abs() < 0.001);
        assert_eq!(defaults.code().size, 13.0);
        assert_eq!(defaults.code().height, 20.0);
        assert_eq!(defaults.heading(1).size, 54.0);
        assert_eq!(defaults.heading(2).height, 30.0);
        assert_eq!(defaults.heading(4), defaults.heading(6));
        let large = Metrics::prose(28.0, 1.6);
        assert_eq!(large.heading(1).size, 108.0);
        assert_eq!(large.code().height, 40.0);
        assert_eq!(Metrics::prose(14.0, 2.0).code().height, 25.0);
    }
}
