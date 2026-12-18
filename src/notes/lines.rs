//! Shared line starts, shifted incrementally after a byte-range edit.

use std::{ops::Range, sync::Arc};

#[derive(Clone, Debug)]
pub(crate) struct LineOffsets {
    offsets: Arc<Vec<usize>>,
    source_len: usize,
}

impl LineOffsets {
    pub fn new(source: &str) -> Self {
        Self {
            offsets: Arc::new(
                std::iter::once(0)
                    .chain(source.match_indices('\n').map(|(index, _)| index + 1))
                    .collect(),
            ),
            source_len: source.len(),
        }
    }

    pub fn as_slice(&self) -> &[usize] {
        &self.offsets
    }
    pub fn shared(&self) -> &Arc<Vec<usize>> {
        &self.offsets
    }
    pub fn source_len(&self) -> usize {
        self.source_len
    }
    pub fn line_index(&self, offset: usize) -> usize {
        self.offsets
            .partition_point(|start| *start <= offset.min(self.source_len))
            .saturating_sub(1)
    }

    /// Caller guarantees an ordered range at valid source character boundaries.
    pub fn replace(&mut self, range: Range<usize>, inserted: &str) {
        debug_assert!(range.start <= range.end && range.end <= self.source_len);
        let first = self.offsets.partition_point(|start| *start <= range.start);
        let last = self.offsets.partition_point(|start| *start <= range.end);
        let added: Vec<_> = inserted
            .match_indices('\n')
            .map(|(byte, _)| range.start + byte + 1)
            .collect();
        let suffix = first + added.len();
        let offsets = Arc::make_mut(&mut self.offsets);
        drop(offsets.splice(first..last, added));
        let removed = range.end - range.start;
        if inserted.len() >= removed {
            let delta = inserted.len() - removed;
            for offset in &mut offsets[suffix..] {
                *offset += delta;
            }
            self.source_len += delta;
        } else {
            let delta = removed - inserted.len();
            for offset in &mut offsets[suffix..] {
                *offset -= delta;
            }
            self.source_len -= delta;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn full(source: &str) -> Vec<usize> {
        std::iter::once(0)
            .chain(source.match_indices('\n').map(|(i, _)| i + 1))
            .collect()
    }

    #[test]
    fn edits_at_every_boundary_keep_line_starts_and_held_snapshots() {
        for source in ["", "one", "one\ntwo\n", "\r\n\r\n", "🙂\r\né\nend"] {
            let boundaries: Vec<_> = source
                .char_indices()
                .map(|(i, _)| i)
                .chain(std::iter::once(source.len()))
                .collect();
            for &start in &boundaries {
                for &end in boundaries.iter().filter(|&&end| end >= start) {
                    for inserted in ["", "x", "\n", "\r\n", "é\n🙂\n"] {
                        let mut lines = LineOffsets::new(source);
                        let held = lines.shared().clone();
                        lines.replace(start..end, inserted);
                        let mut edited = source.to_string();
                        edited.replace_range(start..end, inserted);
                        assert_eq!(
                            lines.as_slice(),
                            full(&edited),
                            "{source:?} {start}..{end} {inserted:?}"
                        );
                        assert_eq!(lines.source_len(), edited.len());
                        assert_eq!(*held, full(source));
                        for offset in 0..=edited.len() {
                            assert_eq!(
                                lines.line_index(offset),
                                edited.as_bytes()[..offset]
                                    .iter()
                                    .filter(|&&byte| byte == b'\n')
                                    .count()
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn many_consecutive_edits_and_reversals_reuse_the_same_index() {
        let mut source = "# Heading\r\n\né 🙂\nlast".to_string();
        let mut lines = LineOffsets::new(&source);
        for step in 0..150 {
            let boundaries: Vec<_> = source
                .char_indices()
                .map(|(i, _)| i)
                .chain(std::iter::once(source.len()))
                .collect();
            let a = boundaries[(step * 17) % boundaries.len()];
            let b = boundaries[(step * 31) % boundaries.len()];
            let range = a.min(b)..a.max(b);
            let removed = source[range.clone()].to_string();
            let inserted = ["", "\n\n", "é", "\r\n", "👩‍💻"][step % 5];
            lines.replace(range.clone(), inserted);
            source.replace_range(range.clone(), inserted);
            assert_eq!(lines.as_slice(), full(&source));
            let inverse = range.start..range.start + inserted.len();
            lines.replace(inverse.clone(), &removed);
            source.replace_range(inverse, &removed);
            assert_eq!(lines.as_slice(), full(&source));
        }
    }
}
