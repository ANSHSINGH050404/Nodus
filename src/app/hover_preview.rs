use super::theme::Theme;
use gpui::{Context, Render, Window, div, prelude::*, px};

pub(super) struct NotePreview {
    pub title: String,
    pub body: String,
    pub theme: Theme,
}
impl Render for NotePreview {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .w(px(360.0))
            .p(px(14.0))
            .rounded(px(8.0))
            .bg(self.theme.overlay)
            .border_1()
            .border_color(self.theme.border_strong)
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .text_sm()
                    .text_color(self.theme.accent)
                    .child(self.title.clone()),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(self.theme.fg)
                    .child(self.body.clone()),
            )
    }
}
pub(super) fn preview_excerpt(source: &str) -> String {
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let mut body = source;
    if source
        .lines()
        .next()
        .is_some_and(|line| line.trim() == "---")
    {
        let mut offset = source
            .split_inclusive('\n')
            .next()
            .map_or(source.len(), str::len);
        for line in source[offset..].split_inclusive('\n') {
            offset += line.len();
            if line.trim() == "---" {
                body = &source[offset..];
                break;
            }
        }
    }
    let mut chars = body.trim().chars();
    let excerpt: String = chars.by_ref().take(600).collect();
    if excerpt.is_empty() {
        "This note is empty.".into()
    } else if chars.next().is_some() {
        format!("{excerpt}...")
    } else {
        excerpt
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preview_omits_metadata_and_limits_unicode_safely() {
        assert_eq!(
            preview_excerpt("---\nsecret: hidden\n---\n# Read this"),
            "# Read this"
        );
        assert_eq!(preview_excerpt(""), "This note is empty.");
        assert_eq!(
            preview_excerpt("\u{feff}---\nkey: hidden\n---\nVisible"),
            "Visible"
        );
        let text = preview_excerpt(&"é".repeat(700));
        assert_eq!(text.chars().count(), 603);
    }
}
