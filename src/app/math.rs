//! Bounded, asynchronous native LaTeX rasterization for reading views.

use std::{
    collections::{HashMap, VecDeque},
    sync::Arc,
};

use gpui::{AnyElement, Context, Global, Image, ImageFormat, div, img, prelude::*, px};
use latex_rust::{Color, Dim, MathFont, MathStyle, ParseOptions, PngOptions};

use super::{NodusRoot, theme::Theme};

const MAX_SOURCE_BYTES: usize = 4096;
const MAX_ENTRIES: usize = 128;
const MAX_PENDING: usize = 2;
const MAX_WIDTH: u32 = 4096;
const MAX_HEIGHT: u32 = 2048;
const MAX_CACHE_PIXELS: u64 = 4_000_000;
/// Maximum distinct math occurrences rendered from a single document.
pub const MAX_DOCUMENT_EXPRESSIONS: usize = 64;
const MAX_PIXELS: u64 = MAX_CACHE_PIXELS / MAX_DOCUMENT_EXPRESSIONS as u64;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Key {
    source: String,
    display: bool,
    color: [u8; 3],
}

#[derive(Clone)]
enum Entry {
    Pending,
    Ready {
        image: Arc<Image>,
        width: u32,
        height: u32,
    },
    Error(String),
}

#[derive(Default)]
struct MathCache {
    entries: HashMap<Key, Entry>,
    order: VecDeque<Key>,
    pending: usize,
}

impl Global for MathCache {}

impl MathCache {
    fn insert_pending(&mut self, key: Key) -> bool {
        if self.pending >= MAX_PENDING {
            return false;
        }
        while self.entries.len() >= MAX_ENTRIES {
            let Some(old) = self.order.pop_front() else {
                break;
            };
            if matches!(self.entries.get(&old), Some(Entry::Pending)) {
                self.order.push_back(old);
            } else {
                self.entries.remove(&old);
            }
        }
        self.entries.insert(key.clone(), Entry::Pending);
        self.order.push_back(key);
        self.pending += 1;
        true
    }

    fn complete(&mut self, key: Key, result: Result<RenderedMath, String>) {
        self.pending = self.pending.saturating_sub(1);
        self.entries.insert(
            key,
            match result {
                Ok(rendered) => Entry::Ready {
                    image: Arc::new(Image::from_bytes(ImageFormat::Png, rendered.png)),
                    width: rendered.width,
                    height: rendered.height,
                },
                Err(error) => Entry::Error(error),
            },
        );
        while self
            .entries
            .values()
            .map(|entry| match entry {
                Entry::Ready { width, height, .. } => u64::from(*width) * u64::from(*height),
                _ => 0,
            })
            .sum::<u64>()
            > MAX_CACHE_PIXELS
        {
            let Some(old) = self.order.pop_front() else {
                break;
            };
            if matches!(self.entries.get(&old), Some(Entry::Pending)) {
                self.order.push_back(old);
            } else {
                self.entries.remove(&old);
            }
        }
    }
}

struct RenderedMath {
    png: Vec<u8>,
    width: u32,
    height: u32,
}

fn render_formula(key: &Key) -> Result<RenderedMath, String> {
    if key.source.trim().is_empty() {
        return Err("The math expression is empty".into());
    }
    if key.source.len() > MAX_SOURCE_BYTES {
        return Err("Math expressions are limited to 4096 bytes".into());
    }
    let font = MathFont::stix_two_math().map_err(|error| error.to_string())?;
    let mut parse_options = ParseOptions::new();
    parse_options.max_depth = 64;
    let (ast, _) = latex_rust::parse_with_options(&key.source, &parse_options)
        .map_err(|error| error.to_string())?;
    let mut options = PngOptions::new();
    options.font_size_pt = Dim::from_i64(if key.display { 20 } else { 16 });
    options.display = key.display;
    options.color = Color::rgb(key.color[0], key.color[1], key.color[2]);
    let style = if key.display {
        MathStyle::Display
    } else {
        MathStyle::Text
    };
    let tree = latex_rust::layout_with_em_size_pt(&ast, &font, style, &options.font_size_pt)
        .map_err(|error| error.to_string())?;
    let em_pixels = &options.font_size_pt * &Dim::from_i64(2);
    let width = (&tree.width * &em_pixels)
        .ceil_to_u32()
        .map_err(|error| error.to_string())?
        .max(1);
    let height = ((&tree.height + &tree.depth) * &em_pixels)
        .ceil_to_u32()
        .map_err(|error| error.to_string())?
        .max(1);
    if width > MAX_WIDTH || height > MAX_HEIGHT || u64::from(width) * u64::from(height) > MAX_PIXELS
    {
        return Err("This expression exceeds the math preview size limit".into());
    }
    let png = latex_rust::render_png(&tree, &font, &options).map_err(|error| error.to_string())?;
    Ok(RenderedMath { png, width, height })
}

/// Render immediately from cache or schedule work on GPUI's background executor.
pub fn render_math(
    source: &str,
    display: bool,
    theme: Theme,
    cx: &mut Context<NodusRoot>,
) -> AnyElement {
    if source.len() > MAX_SOURCE_BYTES {
        return error_view(source, "Math expressions are limited to 4096 bytes", theme);
    }
    let color = gpui::Rgba::from(theme.fg);
    let key = Key {
        source: source.to_string(),
        display,
        color: [
            (color.r * 255.0).round() as u8,
            (color.g * 255.0).round() as u8,
            (color.b * 255.0).round() as u8,
        ],
    };
    if !cx.has_global::<MathCache>() {
        cx.set_global(MathCache::default());
    }
    let entry = cx.global::<MathCache>().entries.get(&key).cloned();
    match entry {
        Some(Entry::Ready {
            image,
            width,
            height,
        }) => div()
            .child(
                img(image)
                    .w(px(width as f32 / 2.0))
                    .h(px(height as f32 / 2.0))
                    .max_w_full(),
            )
            .into_any_element(),
        Some(Entry::Error(error)) => error_view(source, &error, theme),
        Some(Entry::Pending) => loading_view(theme),
        None => {
            if cx.global_mut::<MathCache>().insert_pending(key.clone()) {
                cx.spawn(async move |weak, cx| {
                    let worker_key = key.clone();
                    let result = cx
                        .background_executor()
                        .spawn(async move {
                            std::panic::catch_unwind(|| render_formula(&worker_key)).unwrap_or_else(
                                |_| Err("The math engine could not render this expression".into()),
                            )
                        })
                        .await;
                    let _ =
                        cx.update_global::<MathCache, _>(|cache, _| cache.complete(key, result));
                    let _ = weak.update(cx, |_, cx| cx.notify());
                })
                .detach();
            }
            loading_view(theme)
        }
    }
}

fn loading_view(theme: Theme) -> AnyElement {
    div()
        .text_xs()
        .text_color(theme.muted)
        .child("Rendering math…")
        .into_any_element()
}

fn error_view(source: &str, error: &str, theme: Theme) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(3.0))
        .text_xs()
        .text_color(theme.muted)
        .child(format!("Math preview unavailable: {error}"))
        .child(
            div()
                .font_family(super::typography::MONO_FONT)
                .child(source.chars().take(240).collect::<String>()),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn key(source: &str) -> Key {
        Key {
            source: source.into(),
            display: true,
            color: [230, 230, 230],
        }
    }

    #[test]
    fn fractions_scripts_and_roots_produce_real_png_images() {
        for source in [r"\frac{1}{2}", r"x^2 + y_1", r"\sqrt{x + 1}"] {
            let result = render_formula(&key(source)).unwrap();
            assert_eq!(&result.png[..8], b"\x89PNG\r\n\x1a\n");
            assert_eq!(
                u32::from_be_bytes(result.png[16..20].try_into().unwrap()),
                result.width
            );
            assert_eq!(
                u32::from_be_bytes(result.png[20..24].try_into().unwrap()),
                result.height
            );
            assert!(result.width > 1 && result.height > 1);
        }
        let fraction = render_formula(&key(r"\frac{1}{2}")).unwrap();
        let plain = render_formula(&key("1/2")).unwrap();
        assert!(
            fraction.height > plain.height,
            "A fraction must use stacked typesetting"
        );
    }

    #[test]
    fn invalid_and_oversized_expressions_fail_explicitly() {
        assert!(render_formula(&key(r"\frac{")).is_err());
        assert!(render_formula(&key(&"x".repeat(MAX_SOURCE_BYTES + 1))).is_err());
        assert!(render_formula(&key("")).is_err());
        assert!(render_formula(&key(r"\rule{99999em}{99999em}")).is_err());
    }

    #[test]
    fn theme_color_is_part_of_the_key_and_changes_rendered_glyphs() {
        let light_glyphs = key("x^2");
        let mut dark_glyphs = light_glyphs.clone();
        dark_glyphs.color = [20, 20, 20];
        assert_ne!(light_glyphs, dark_glyphs);
        assert_ne!(
            render_formula(&light_glyphs).unwrap().png,
            render_formula(&dark_glyphs).unwrap().png
        );
    }

    #[test]
    fn cache_caps_completed_entries_and_concurrent_work() {
        let mut cache = MathCache::default();
        assert!(cache.insert_pending(key("a")));
        assert!(cache.insert_pending(key("b")));
        assert!(!cache.insert_pending(key("c")));
        cache.complete(key("a"), Err("invalid".into()));
        cache.complete(key("b"), Err("invalid".into()));
        for index in 0..MAX_ENTRIES + 20 {
            let item = key(&format!("x_{index}"));
            assert!(cache.insert_pending(item.clone()));
            cache.complete(item, Err("invalid".into()));
        }
        assert_eq!(cache.entries.len(), MAX_ENTRIES);
        assert_eq!(cache.pending, 0);
        assert!(!cache.entries.contains_key(&key("a")));
    }
}
