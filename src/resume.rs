//! Source-backed context for returning to a workspace. No generated claims.

use crate::backlinks::LinkIndex;
use crate::persistence::SessionState;
use crate::{NoteId, NoteIndex};
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResumeKind {
    Decision,
    Question,
    Task,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResumeItem {
    pub note: NoteId,
    pub line: usize,
    pub text: String,
    pub kind: ResumeKind,
}

#[derive(Clone, Debug, Default)]
pub struct ResumeBrief {
    pub focus: Option<NoteId>,
    pub context: Vec<NoteId>,
    pub related: Vec<NoteId>,
    pub items: Vec<ResumeItem>,
}

/// Project saved working context over indexed notes, preferring open editor text.
pub fn build_brief(
    index: &NoteIndex,
    session: &SessionState,
    overrides: &[(NoteId, String)],
) -> ResumeBrief {
    let mut sources: BTreeMap<_, _> = index.note_texts().iter().cloned().collect();
    for (note, text) in overrides {
        sources.insert(note.clone(), Arc::from(text.as_str()));
    }
    build_from_sources(sources, session)
}

/// Immutable, shared source snapshots can be projected on a background executor.
/// Rebuild relationships from the same text as the evidence, including unsaved edits.
pub fn build_from_sources(
    sources: BTreeMap<NoteId, Arc<str>>,
    session: &SessionState,
) -> ResumeBrief {
    let links = LinkIndex::build(
        sources
            .iter()
            .map(|(note, text)| (note.clone(), text.to_string())),
    );
    let exists = |note: &NoteId| sources.contains_key(note);
    let focus = session
        .active
        .as_ref()
        .filter(|n| exists(n))
        .cloned()
        .or_else(|| session.tabs.iter().rev().find(|n| exists(n)).cloned());
    let mut context = Vec::new();
    for note in focus.iter().chain(session.tabs.iter()) {
        if exists(note) && !context.contains(note) {
            context.push(note.clone());
        }
        if context.len() == 12 {
            break;
        }
    }
    let mut related = BTreeSet::new();
    for note in &context {
        related.extend(
            links
                .outgoing(note)
                .iter()
                .filter_map(|link| link.resolution.note().cloned()),
        );
        related.extend(links.backlinks(note).iter().map(|link| link.source.clone()));
    }
    let related: Vec<_> = related
        .into_iter()
        .filter(|n| exists(n) && !context.contains(n))
        .take(6)
        .collect();
    let mut items = Vec::new();
    let mut counts = [0; 3];
    for note in context.iter().chain(related.iter()) {
        if let Some(text) = sources.get(note) {
            items.extend(extract_limited(note, text, &mut counts, 8));
        }
        if counts.iter().all(|count| *count == 8) {
            break;
        }
    }
    ResumeBrief {
        focus,
        context,
        related,
        items,
    }
}

pub fn extract_items(note: &NoteId, markdown: &str) -> Vec<ResumeItem> {
    extract_limited(note, markdown, &mut [0; 3], usize::MAX)
}

fn extract_limited(
    note: &NoteId,
    markdown: &str,
    counts: &mut [usize; 3],
    limit: usize,
) -> Vec<ResumeItem> {
    let mut excluded = Vec::new();
    let mut item_ranges = Vec::new();
    for (event, range) in Parser::new_ext(markdown, Options::ENABLE_TASKLISTS).into_offset_iter() {
        match event {
            Event::Start(Tag::CodeBlock(_) | Tag::HtmlBlock | Tag::BlockQuote(_)) => {
                excluded.push(range)
            }
            Event::Start(Tag::Item) => item_ranges.push(range),
            Event::End(TagEnd::Item) => {
                item_ranges.pop();
            }
            Event::TaskListMarker(true) => {
                if let Some(range) = item_ranges.last() {
                    excluded.push(range.clone());
                }
            }
            _ => {}
        }
    }
    // Collapse nested exclusions once, then advance a cursor while scanning lines.
    excluded.sort_by_key(|range| range.start);
    let mut merged: Vec<std::ops::Range<usize>> = Vec::new();
    for range in excluded {
        if let Some(last) = merged.last_mut().filter(|last| last.end >= range.start) {
            last.end = last.end.max(range.end);
        } else {
            merged.push(range);
        }
    }
    let mut exclusion = 0;
    let chunks: Vec<_> = markdown.split_inclusive('\n').collect();
    let lines: Vec<_> = chunks
        .iter()
        .map(|chunk| chunk.trim_end_matches(['\r', '\n']))
        .collect();
    let frontmatter_end = if lines
        .first()
        .is_some_and(|line| line.trim_start_matches('\u{feff}').trim() == "---")
    {
        Some(
            lines
                .iter()
                .skip(1)
                .position(|line| line.trim() == "---")
                .map(|n| n + 1)
                .unwrap_or(lines.len()),
        )
    } else {
        None
    };
    let mut offset = 0;
    let mut section = None;
    let mut items = Vec::new();
    for (line, raw) in lines.iter().enumerate() {
        let start = offset;
        offset += chunks[line].len();
        while exclusion < merged.len() && merged[exclusion].end <= start {
            exclusion += 1;
        }
        if frontmatter_end.is_some_and(|end| line <= end)
            || merged
                .get(exclusion)
                .is_some_and(|range| range.start < offset)
        {
            continue;
        }
        let trimmed = raw.trim();
        if trimmed.starts_with('#') && trimmed.trim_start_matches('#').starts_with(' ') {
            let heading = trimmed
                .trim_start_matches('#')
                .trim()
                .trim_end_matches('#')
                .trim()
                .to_ascii_lowercase();
            section = match heading.as_str() {
                "decision" | "decisions" => Some(ResumeKind::Decision),
                "questions" | "open questions" | "unresolved" => Some(ResumeKind::Question),
                "next steps" => Some(ResumeKind::Task),
                _ => None,
            };
            continue;
        }
        let text = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
            .or_else(|| trimmed.strip_prefix("+ "))
            .or_else(|| {
                let marker_end = trimmed.find(|ch: char| !ch.is_ascii_digit())?;
                if marker_end == 0 {
                    return None;
                }
                let suffix = &trimmed[marker_end..];
                suffix
                    .strip_prefix(". ")
                    .or_else(|| suffix.strip_prefix(") "))
            })
            .unwrap_or(trimmed);
        if text.is_empty()
            || text.starts_with("[x]")
            || text.starts_with("[X]")
            || trimmed.starts_with('>')
        {
            continue;
        }
        let lower = text.to_ascii_lowercase();
        let kind = if text.starts_with("[ ] ") {
            Some(ResumeKind::Task)
        } else if lower.starts_with("decision: ") || lower.starts_with("decided: ") {
            Some(ResumeKind::Decision)
        } else if lower.starts_with("question: ") || lower.starts_with("open question: ") {
            Some(ResumeKind::Question)
        } else if lower.starts_with("next: ") || lower.starts_with("next step: ") {
            Some(ResumeKind::Task)
        } else {
            section
        };
        if let Some(kind) = kind {
            let slot = match kind {
                ResumeKind::Decision => 0,
                ResumeKind::Question => 1,
                ResumeKind::Task => 2,
            };
            if counts[slot] >= limit {
                continue;
            }
            counts[slot] += 1;
            items.push(ResumeItem {
                note: note.clone(),
                line,
                text: text.strip_prefix("[ ] ").unwrap_or(text).to_string(),
                kind,
            });
            if counts.iter().all(|count| *count >= limit) {
                break;
            }
        }
    }
    items
}
