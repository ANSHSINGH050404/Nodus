//! Markdown support: WikiLink extraction, syntax highlighting, and the
//! reading-mode document model.

pub mod code;
pub mod highlight;
pub mod live_preview;
pub mod outline;
pub(crate) mod paths;
pub mod reading;
pub(crate) mod source;
pub mod wikilink;

pub use highlight::{HighlightedLine, Role, Span, Style, highlight_document, highlight_line};
pub use wikilink::{WikiLink, extract_wikilinks, parse_wikilink_inner};

/// Inline tags and WikiLinks gathered from one Markdown source pass.
pub(crate) struct NoteSignals {
    pub links: Vec<WikiLink>,
    pub tags: Vec<String>,
}

/// Extract both WikiLinks and inline tags while computing Markdown source
/// exclusions only once per note.
pub(crate) fn extract_note_signals(text: &str) -> NoteSignals {
    let excluded = source::excluded_ranges(text);
    NoteSignals {
        links: wikilink::extract_wikilinks_excluding(text, &excluded),
        tags: crate::tags::extract_tags_excluding(text, &excluded),
    }
}
