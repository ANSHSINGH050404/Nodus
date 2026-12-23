//! Reuse unchanged lines and stop parsing when the Markdown state stabilizes.

use std::{ops::Range, sync::Arc};

use super::{HighlightedLine, State};
use crate::notes::lines::LineOffsets;

struct CachedLine {
    source: Arc<String>,
    highlighted: HighlightedLine,
    after: State,
}

impl CachedLine {
    fn parse(source: &str, index: usize, state: &mut State) -> Self {
        let highlighted = state.line(source.strip_suffix('\r').unwrap_or(source), index);
        Self {
            source: Arc::new(source.into()),
            highlighted,
            after: state.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineChange {
    pub old: Range<usize>,
    pub new: Range<usize>,
}

pub struct HighlightCache {
    lines: Vec<CachedLine>,
    offsets: LineOffsets,
    reparsed: usize,
}

impl std::ops::Index<usize> for HighlightCache {
    type Output = HighlightedLine;
    fn index(&self, index: usize) -> &Self::Output {
        &self.lines[index].highlighted
    }
}

impl HighlightCache {
    pub fn new(source: &str) -> Self {
        let mut cache = Self {
            lines: Vec::new(),
            offsets: LineOffsets::new(""),
            reparsed: 0,
        };
        cache.update(source);
        cache
    }

    pub fn len(&self) -> usize {
        self.lines.len()
    }
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }
    pub fn get(&self, index: usize) -> Option<&HighlightedLine> {
        self.lines.get(index).map(|line| &line.highlighted)
    }
    pub fn offsets(&self) -> &Arc<Vec<usize>> {
        self.offsets.shared()
    }
    pub fn last_reparsed_lines(&self) -> usize {
        self.reparsed
    }

    /// Share immutable source lines with background readers. A later edit
    /// copies only the changed line while a reader still holds it.
    pub fn source_snapshot(&self) -> Vec<Arc<String>> {
        self.lines.iter().map(|line| line.source.clone()).collect()
    }

    /// Source comparison scans borrowed line slices. Only changed or
    /// state-dependent lines allocate source strings and highlighted spans.
    pub fn update(&mut self, source: &str) -> LineChange {
        let incoming: Vec<_> = source.split('\n').collect();
        let prefix = self
            .lines
            .iter()
            .zip(&incoming)
            .take_while(|(old, new)| old.source.as_str() == **new)
            .count();
        self.reparsed = 0;
        if prefix == self.lines.len() && prefix == incoming.len() {
            return LineChange {
                old: prefix..prefix,
                new: prefix..prefix,
            };
        }
        let suffix = self.lines[prefix..]
            .iter()
            .rev()
            .zip(incoming[prefix..].iter().rev())
            .take_while(|(old, new)| old.source.as_str() == **new)
            .count();
        let old_tail = self.lines.len() - suffix;
        let new_tail = incoming.len() - suffix;
        let mut old_before = self
            .lines
            .get(old_tail.wrapping_sub(1))
            .map(|line| line.after.clone())
            .unwrap_or_default();
        let mut state = self
            .lines
            .get(prefix.wrapping_sub(1))
            .map(|line| line.after.clone())
            .unwrap_or_default();
        let tail = self.lines.split_off(old_tail);
        self.lines.truncate(prefix);
        for (index, line) in incoming.iter().enumerate().take(new_tail).skip(prefix) {
            self.lines.push(CachedLine::parse(line, index, &mut state));
            self.reparsed += 1;
        }
        let mut tail = tail.into_iter().enumerate();
        let mut propagated = 0;
        while let Some((relative, line)) = tail.next() {
            let new_index = new_tail + relative;
            let old_index = old_tail + relative;
            if state == old_before && (new_index == 0) == (old_index == 0) {
                self.lines.push(line);
                self.lines.extend(tail.map(|(_, line)| line));
                break;
            }
            self.lines
                .push(CachedLine::parse(&line.source, new_index, &mut state));
            old_before = line.after;
            propagated += 1;
            self.reparsed += 1;
        }
        self.offsets = LineOffsets::new(source);
        LineChange {
            old: prefix..old_tail + propagated,
            new: prefix..new_tail + propagated,
        }
    }

    /// Replay an exact buffer edit without comparing the rest of the source.
    /// Ordinary same-line typing mutates its cached string in place.
    pub fn apply_edit(&mut self, range: Range<usize>, inserted: &str) -> LineChange {
        debug_assert!(range.start <= range.end && range.end <= self.offsets.source_len());
        let first = self.offsets.line_index(range.start);
        if range.is_empty() && inserted.is_empty() {
            self.reparsed = 0;
            return LineChange {
                old: first..first,
                new: first..first,
            };
        }
        let last = self.offsets.line_index(range.end);
        let local_start = range.start - self.offsets.as_slice()[first];
        let local_end = range.end - self.offsets.as_slice()[last];
        let mut state = self
            .lines
            .get(first.wrapping_sub(1))
            .map(|line| line.after.clone())
            .unwrap_or_default();
        let mut old_before = self.lines[last].after.clone();
        let new_tail;
        if first == last && !inserted.contains('\n') {
            let line = &mut self.lines[first];
            Arc::make_mut(&mut line.source).replace_range(local_start..local_end, inserted);
            line.highlighted = state.line(
                line.source.strip_suffix('\r').unwrap_or(&line.source),
                first,
            );
            line.after = state.clone();
            new_tail = first + 1;
        } else {
            let mut changed = String::new();
            changed.push_str(&self.lines[first].source[..local_start]);
            changed.push_str(inserted);
            changed.push_str(&self.lines[last].source[local_end..]);
            let replacement: Vec<_> = changed
                .split('\n')
                .enumerate()
                .map(|(relative, source)| CachedLine::parse(source, first + relative, &mut state))
                .collect();
            new_tail = first + replacement.len();
            drop(self.lines.splice(first..last + 1, replacement));
        }
        self.offsets.replace(range, inserted);
        let mut propagated = 0;
        for index in new_tail..self.lines.len() {
            if state == old_before {
                break;
            }
            let line = &mut self.lines[index];
            old_before = line.after.clone();
            line.highlighted = state.line(
                line.source.strip_suffix('\r').unwrap_or(&line.source),
                index,
            );
            line.after = state.clone();
            propagated += 1;
        }
        self.reparsed = new_tail - first + propagated;
        LineChange {
            old: first..last + 1 + propagated,
            new: first..new_tail + propagated,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markdown::highlight::highlight_document;

    #[test]
    fn background_readers_keep_their_source_after_subsequent_edits() {
        let source = "# Heading\r\nA café 🙂\r\n\r\nLast line";
        let mut cache = HighlightCache::new(source);
        let snapshot = cache.source_snapshot();
        let at = source.find("café").unwrap();
        cache.apply_edit(at..at + "café".len(), "new text");
        assert_eq!(
            snapshot
                .iter()
                .map(|line| line.as_str())
                .collect::<Vec<_>>()
                .join("\n"),
            source
        );
        let updated = cache.source_snapshot();
        assert_eq!(
            updated
                .iter()
                .map(|line| line.as_str())
                .collect::<Vec<_>>()
                .join("\n"),
            "# Heading\r\nA new text 🙂\r\n\r\nLast line"
        );
    }

    fn same_as_full(cache: &HighlightCache, source: &str) {
        let full = highlight_document(source);
        assert_eq!(cache.len(), full.len());
        for (index, line) in full.iter().enumerate() {
            assert_eq!(cache.get(index), Some(line), "line {index}");
        }
        assert_eq!(
            cache.offsets().as_slice(),
            std::iter::once(0)
                .chain(source.match_indices('\n').map(|(index, _)| index + 1))
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn middle_edit_reuses_all_other_lines() {
        let source = "A **bold** line\n".repeat(10_000);
        let mut cache = HighlightCache::new(&source);
        let mut edited = source.clone();
        let position = source.len() / 2;
        edited.insert_str(position, "new ");
        let change = cache.update(&edited);
        assert_eq!(
            change,
            LineChange {
                old: 5000..5001,
                new: 5000..5001
            }
        );
        assert_eq!(cache.last_reparsed_lines(), 1);
        same_as_full(&cache, &edited);
        let offsets = cache.offsets().clone();
        assert!(cache.update(&edited).old.is_empty());
        assert_eq!(cache.last_reparsed_lines(), 0);
        assert!(Arc::ptr_eq(&offsets, cache.offsets()));
    }

    #[test]
    fn state_changes_and_moving_first_line_match_a_full_parse() {
        for (before, after) in [
            ("# heading\nplain\nnext", "---\nplain\nnext"),
            ("x\n---\ncontent\n---", "---\ncontent\n---"),
            ("---\nx\n---\nnext", "prefix\n---\nx\n---\nnext"),
            (
                "```rs\n/* comment\nstill comment */\nlet x = 1;\n```\nafter",
                "```rs\ncomment\nstill comment */\nlet x = 1;\n```\nafter",
            ),
            (
                "```rs\ntext\n```\n**after**",
                "````rs\ntext\n```\n**after**",
            ),
            ("first\r\n- [ ] task\r\nlast", "first\n- [x] task\nlast\n"),
            ("", "\n"),
            ("first\nsecond", "first"),
            ("first", "first\nsecond"),
        ] {
            let mut cache = HighlightCache::new(before);
            cache.update(after);
            same_as_full(&cache, after);
            cache.update(before);
            same_as_full(&cache, before);
        }
    }

    #[test]
    fn unicode_edits_and_undo_shaped_sequences_keep_state_and_offsets() {
        let mut source = "---\ntitle: café\n---\n# heading\n```rs\n/* hi */\nlet x = 3;\n```\n- [ ] task\n🙂 final".to_string();
        let mut cache = HighlightCache::new(&source);
        for step in 0..120 {
            let boundaries: Vec<_> = source
                .char_indices()
                .map(|(i, _)| i)
                .chain(std::iter::once(source.len()))
                .collect();
            let start = boundaries[(step * 37) % boundaries.len()];
            let previous = source.clone();
            if step % 3 == 0 && start < source.len() {
                let end = start + source[start..].chars().next().unwrap().len_utf8();
                source.replace_range(start..end, "");
            } else {
                source.insert_str(start, ["é", "\n", "---", "```", "🙂", "*/"][step % 6]);
            }
            cache.update(&source);
            same_as_full(&cache, &source);
            cache.update(&previous);
            same_as_full(&cache, &previous);
            cache.update(&source);
        }
    }

    #[test]
    fn exact_edit_replay_matches_full_highlighting_through_unicode_and_state_changes() {
        let mut source =
            "---\ntitle: café\n---\n# Heading\n```rs\n/* comment */\nlet x = 2;\n```\n🙂 final"
                .to_string();
        let mut cache = HighlightCache::new(&source);
        for step in 0..150 {
            let points: Vec<_> = source
                .char_indices()
                .map(|(i, _)| i)
                .chain(std::iter::once(source.len()))
                .collect();
            let a = points[(step * 17) % points.len()];
            let b = points[(step * 31) % points.len()];
            let range = a.min(b)..a.max(b);
            let removed = source[range.clone()].to_string();
            let inserted = ["", "\n", "é\n🙂", "---", "*/", "````", "\r\n"][step % 7];
            cache.apply_edit(range.clone(), inserted);
            source.replace_range(range.clone(), inserted);
            same_as_full(&cache, &source);
            let inverse = range.start..range.start + inserted.len();
            cache.apply_edit(inverse.clone(), &removed);
            source.replace_range(inverse, &removed);
            same_as_full(&cache, &source);
        }
        let source = "plain line\n".repeat(10_000);
        let mut cache = HighlightCache::new(&source);
        let position = source.len() / 2;
        let mut edited = source;
        cache.apply_edit(position..position, "x");
        edited.insert(position, 'x');
        assert_eq!(cache.last_reparsed_lines(), 1);
        same_as_full(&cache, &edited);
    }
}
