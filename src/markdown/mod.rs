//! Markdown support: WikiLink extraction, syntax highlighting, and the
//! reading-mode document model.

pub mod highlight;
pub mod wikilink;

pub use highlight::{Role, Span, Style, HighlightedLine, highlight_document, highlight_line};
pub use wikilink::{WikiLink, extract_wikilinks, parse_wikilink_inner};
