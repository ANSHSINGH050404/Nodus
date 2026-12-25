//! Embedded SVG icons and asset source for GPUI.

use std::borrow::Cow;

use anyhow::Result;
use gpui::{AssetSource, Hsla, SharedString, Styled, Svg, px, svg};

pub struct NodusAssets;

impl AssetSource for NodusAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(icon_svg(path).map(|s| Cow::Borrowed(s.as_bytes())))
    }

    fn list(&self, _path: &str) -> Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}

/// Build an embedded SVG icon sized in pixels and tinted with `color`.
pub fn icon(name: &str, size_px: f32, color: Hsla) -> Svg {
    svg()
        .path(format!("icons/{name}.svg"))
        .size(px(size_px))
        .text_color(color)
        .flex_shrink_0()
}

fn icon_svg(path: &str) -> Option<&'static str> {
    let name = path.strip_prefix("icons/")?.strip_suffix(".svg")?;
    static_svg_for(name)
}

fn static_svg_for(name: &str) -> Option<&'static str> {
    Some(match name {
        "nodus" => include_str!("../../assets/nodus-mark.svg"),
        "plugins" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><rect x="1.75" y="1.75" width="5" height="5" rx="1"/><rect x="1.75" y="9.25" width="5" height="5" rx="1"/><rect x="9.25" y="9.25" width="5" height="5" rx="1"/><path d="M11.75 1v6m-3-3h6"/></svg>"#
        }
        "more" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="currentColor"><circle cx="3" cy="8" r="1.2"/><circle cx="8" cy="8" r="1.2"/><circle cx="13" cy="8" r="1.2"/></svg>"#
        }
        "settings" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><path d="M6 2.5H10L10.5 4L12 4.5L13.5 6L13 8L13.5 10L12 11.5L10.5 12L10 13.5H6L5.5 12L4 11.5L2.5 10L3 8L2.5 6L4 4.5L5.5 4L6 2.5Z"/><circle cx="8" cy="8" r="2.1"/></svg>"#
        }
        "bookmark" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><path d="M4 13.5V3A1 1 0 0 1 5 2H11A1 1 0 0 1 12 3V13.5L8 10.5L4 13.5Z"/></svg>"#
        }
        "code" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><path d="M5 4L1.5 8L5 12M11 4L14.5 8L11 12M9 2.5L7 13.5"/></svg>"#
        }
        "folder" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><path d="M2 4.5C2 3.67 2.67 3 3.5 3H6.4L7.8 4.6H12.5C13.33 4.6 14 5.27 14 6.1V11.5C14 12.33 13.33 13 12.5 13H3.5C2.67 13 2 12.33 2 11.5V4.5Z"/></svg>"#
        }
        "folder-open" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><path d="M2 5C2 4.17 2.67 3.5 3.5 3.5H6.3L7.6 5H12.5C13.33 5 14 5.67 14 6.5V7.5M2.6 13H12.4L14 7.5H4.2L2.6 13Z"/></svg>"#
        }
        "file-text" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><path d="M4 2.5H9.5L12.5 5.5V13.5H4V2.5Z"/><path d="M9.5 2.5V5.5H12.5"/><path d="M6 8H10.5M6 10.5H10.5"/></svg>"#
        }
        "image" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><rect x="2.5" y="3" width="11" height="10" rx="1.5"/><circle cx="5.8" cy="6.2" r="1"/><path d="M13.5 10.5L10.3 7.5L4.5 13"/></svg>"#
        }
        "file" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><path d="M4 2.5H9.5L12.5 5.5V13.5H4V2.5Z"/><path d="M9.5 2.5V5.5H12.5"/></svg>"#
        }
        "plus" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M8 3V13M3 8H13"/></svg>"#
        }
        "folder-plus" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><path d="M2 4.5C2 3.67 2.67 3 3.5 3H6.4L7.8 4.6H12.5C13.33 4.6 14 5.27 14 6.1V11.5C14 12.33 13.33 13 12.5 13H3.5C2.67 13 2 12.33 2 11.5V4.5Z"/><path d="M8 7V10.5M6.25 8.75H9.75"/></svg>"#
        }
        "search" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><circle cx="7" cy="7" r="4.2"/><path d="M10.2 10.2L13.5 13.5"/></svg>"#
        }
        "network" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><circle cx="8" cy="3.5" r="1.6"/><circle cx="3.5" cy="12" r="1.6"/><circle cx="12.5" cy="12" r="1.6"/><path d="M7.1 4.9L4.3 10.5M8.9 4.9L11.7 10.5M5.1 12H10.9"/></svg>"#
        }
        "link" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><path d="M6.8 9.2L9.2 6.8M5.6 11.4L4.4 10.2C3.5 9.3 3.5 7.9 4.4 7L6 5.4C6.9 4.5 8.3 4.5 9.2 5.4"/><path d="M10.4 4.6L11.6 5.8C12.5 6.7 12.5 8.1 11.6 9L10 10.6C9.1 11.5 7.7 11.5 6.8 10.6"/></svg>"#
        }
        "info" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><circle cx="8" cy="8" r="5.5"/><path d="M8 7.5V11M8 5.2V5.3"/></svg>"#
        }
        "chevron-right" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M6 4L10 8L6 12"/></svg>"#
        }
        "chevron-down" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M4 6L8 10L12 6"/></svg>"#
        }
        "arrow-left" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M12.5 8H3.5M7 4.5L3.5 8L7 11.5"/></svg>"#
        }
        "arrow-right" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M3.5 8H12.5M9 4.5L12.5 8L9 11.5"/></svg>"#
        }
        "edit" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><path d="M10.8 2.8L13.2 5.2L5.8 12.6H3.4V10.2L10.8 2.8Z"/></svg>"#
        }
        "book-open" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><path d="M8 4.2C6.8 3.3 4.8 3 2.5 3.3V12.5C4.8 12.2 6.8 12.5 8 13.4C9.2 12.5 11.2 12.2 13.5 12.5V3.3C11.2 3 9.2 3.3 8 4.2Z"/><path d="M8 4.2V13.4"/></svg>"#
        }
        "x" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M4 4L12 12M12 4L4 12"/></svg>"#
        }
        "check" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M3.5 8.2L6.5 11.2L12.5 4.8"/></svg>"#
        }
        "trash" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><path d="M3 4.5H13M6 4.5V3H10V4.5M4.5 4.5L5.2 13H10.8L11.5 4.5"/></svg>"#
        }
        "refresh" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><path d="M13 8A5 5 0 1 1 11.5 4.5M13 2.5V5.5H10"/></svg>"#
        }
        "update" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><path d="M8 2.5V10M5 7L8 10L11 7"/><path d="M3 12.5H13"/></svg>"#
        }
        "external-link" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><path d="M9.5 3H13V6.5M13 3L7.5 8.5M11 9.5V12.5H3.5V5H6.5"/></svg>"#
        }
        "tag" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><path d="M2.5 8.2V3.5H7.2L13 9.3L8.3 14L2.5 8.2Z"/><circle cx="5.4" cy="6.4" r="0.8"/></svg>"#
        }
        "calendar" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><rect x="2.5" y="3.5" width="11" height="10" rx="1.2"/><path d="M5.5 2V4.5M10.5 2V4.5M2.5 6.5H13.5"/></svg>"#
        }
        "help" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><circle cx="8" cy="8" r="5.5"/><path d="M6.4 6.2A1.7 1.7 0 1 1 8.5 7.9C8 8.2 8 8.7 8 9.2M8 11.2V11.3"/></svg>"#
        }
        "alert-triangle" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><path d="M8 2.6L13.8 12.8H2.2L8 2.6Z"/><path d="M8 6.5V9.5M8 11.2V11.3"/></svg>"#
        }
        "sidebar" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><rect x="2.2" y="3" width="11.6" height="10" rx="1.2"/><path d="M6 3V13"/></svg>"#
        }
        "panel-right" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><rect x="2.2" y="3" width="11.6" height="10" rx="1.2"/><path d="M10 3V13"/></svg>"#
        }
        "list" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><path d="M5.5 4.5H13M5.5 8H13M5.5 11.5H13M2.8 4.5H3M2.8 8H3M2.8 11.5H3"/></svg>"#
        }
        "copy" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><rect x="5.5" y="5.5" width="7.5" height="8" rx="1"/><path d="M10.5 5.5V3.5H3.5V11H5.5"/></svg>"#
        }
        "replace" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><path d="M3 5.5H10M8 3.5L10 5.5L8 7.5M13 10.5H6M8 8.5L6 10.5L8 12.5"/></svg>"#
        }
        "workspace" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><rect x="2.5" y="3" width="11" height="10" rx="1.5"/><path d="M2.5 6.2H13.5M6.5 6.2V13"/></svg>"#
        }
        "terminal" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="3" width="12" height="10" rx="1.5"/><path d="M4.5 6.5L6.5 8L4.5 9.5M8.5 10.5H11.5"/></svg>"#
        }
        "palette" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><path d="M8 2.8C4.9 2.8 2.8 5 2.8 8C2.8 11.1 4.9 13.2 8 13.2C8.7 13.2 9.1 12.6 8.8 11.9C8.6 11.4 9 10.8 9.6 10.8H10.6C12.2 10.8 13.2 9.7 13.2 8C13.2 5 11.1 2.8 8 2.8Z"/><circle cx="5.4" cy="6.2" r="0.7" fill="currentColor" stroke="none"/><circle cx="8" cy="4.8" r="0.7" fill="currentColor" stroke="none"/><circle cx="10.6" cy="6.2" r="0.7" fill="currentColor" stroke="none"/></svg>"#
        }
        "clipboard-copy" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><rect x="4" y="3" width="9" height="11" rx="1.2"/><path d="M11 3V2.2C11 1.6 10.5 1.2 9.9 1.2H6.1C5.5 1.2 5 1.6 5 2.2V3M4 6.2H2.8V12.8C2.8 13.4 3.3 13.8 3.9 13.8H4"/></svg>"#
        }
        "git-branch" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><circle cx="5" cy="3.5" r="1.6"/><circle cx="5" cy="12.5" r="1.6"/><circle cx="11" cy="5" r="1.6"/><path d="M5 5.1V10.9M11 6.6C11 9.5 8.2 10.2 6.2 10.8"/></svg>"#
        }
        "minus" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M3 8H13"/></svg>"#
        }
        "clock" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><circle cx="8" cy="8" r="5.5"/><path d="M8 5V8.2L10.2 9.5"/></svg>"#
        }
        "split-vertical" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><rect x="2.2" y="3" width="11.6" height="10" rx="1.2"/><path d="M8 3V13"/></svg>"#
        }
        "split-horizontal" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><rect x="2.2" y="3" width="11.6" height="10" rx="1.2"/><path d="M2.2 8H13.8"/></svg>"#
        }
        "command" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><path d="M5.5 5.5H3.2C2.5 5.5 2 6.1 2 6.8V9.2C2 9.9 2.5 10.5 3.2 10.5H5.5V13.2C5.5 13.7 5.9 14 6.4 14H9.6C10.1 14 10.5 13.7 10.5 13.2V10.5H12.8C13.5 10.5 14 9.9 14 9.2V6.8C14 6.1 13.5 5.5 12.8 5.5H10.5V2.8C10.5 2.3 10.1 2 9.6 2H6.4C5.9 2 5.5 2.3 5.5 2.8V5.5Z"/></svg>"#
        }
        "nodus-mark" => include_str!("../../assets/nodus-mark.svg"),
        _ => return None,
    })
}
