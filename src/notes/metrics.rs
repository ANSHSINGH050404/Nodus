//! Exact text counts updated from the replaced span and its two neighbours.

use std::ops::Range;

#[derive(Clone, Debug)]
pub(super) struct TextMetrics {
    pub words: usize,
    pub characters: usize,
    pub lines: usize,
}

impl TextMetrics {
    pub fn new(text: &str) -> Self {
        Self {
            words: text.split_whitespace().count(),
            characters: text.chars().count(),
            lines: text.bytes().filter(|byte| *byte == b'\n').count() + 1,
        }
    }

    /// Ranges must already be normalized to valid character boundaries.
    pub fn replace(&mut self, source: &str, range: Range<usize>, inserted: &str) {
        let left = source[..range.start].chars().next_back();
        let right = source[range.end..].chars().next();
        let old = local_counts(left, &source[range], right);
        let new = local_counts(left, inserted, right);
        self.words = self.words - old.0 + new.0;
        self.characters = self.characters - old.1 + new.1;
        self.lines = self.lines - old.2 + new.2;
    }
}

fn local_counts(left: Option<char>, middle: &str, right: Option<char>) -> (usize, usize, usize) {
    let mut in_word = left.is_some_and(|ch| !ch.is_whitespace());
    let mut words = usize::from(in_word);
    let mut characters = 0;
    let mut newlines = 0;
    for ch in middle.chars() {
        let word = !ch.is_whitespace();
        if word && !in_word {
            words += 1;
        }
        in_word = word;
        characters += 1;
        newlines += usize::from(ch == '\n');
    }
    if right.is_some_and(|ch| !ch.is_whitespace()) && !in_word {
        words += 1;
    }
    (words, characters, newlines)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_counts(metrics: &TextMetrics, source: &str) {
        assert_eq!(
            metrics.words,
            source.split_whitespace().count(),
            "{source:?}"
        );
        assert_eq!(metrics.characters, source.chars().count(), "{source:?}");
        assert_eq!(
            metrics.lines,
            source.bytes().filter(|byte| *byte == b'\n').count() + 1
        );
    }

    #[test]
    fn edits_merge_and_split_words_using_unicode_whitespace() {
        for source in [
            "",
            "word",
            "one two",
            "one\r\ntwo\n",
            "🙂 café\u{a0}end",
            "a\u{200b}b",
            "e\u{301} x",
        ] {
            let boundaries: Vec<_> = source
                .char_indices()
                .map(|(i, _)| i)
                .chain(std::iter::once(source.len()))
                .collect();
            for &start in &boundaries {
                for &end in boundaries.iter().filter(|&&end| end >= start) {
                    for inserted in ["", "x", " ", "\r\n", "é\u{a0}🙂", "**"] {
                        let mut metrics = TextMetrics::new(source);
                        let mut edited = source.to_string();
                        metrics.replace(source, start..end, inserted);
                        edited.replace_range(start..end, inserted);
                        assert_counts(&metrics, &edited);
                    }
                }
            }
        }
    }

    #[test]
    fn consecutive_changes_and_reversals_keep_exact_counts() {
        let mut source = "hello 🙂\n\ncafé notes".to_string();
        let mut metrics = TextMetrics::new(&source);
        for step in 0..150 {
            let positions: Vec<_> = source
                .char_indices()
                .map(|(i, _)| i)
                .chain(std::iter::once(source.len()))
                .collect();
            let a = positions[(step * 17) % positions.len()];
            let b = positions[(step * 31) % positions.len()];
            let range = a.min(b)..a.max(b);
            let removed = source[range.clone()].to_string();
            let inserted = ["", "one two", "\n", "\u{2003}", "👩‍💻"][step % 5];
            metrics.replace(&source, range.clone(), inserted);
            source.replace_range(range.clone(), inserted);
            assert_counts(&metrics, &source);
            let inverse = range.start..range.start + inserted.len();
            metrics.replace(&source, inverse.clone(), &removed);
            source.replace_range(inverse, &removed);
            assert_counts(&metrics, &source);
        }
    }
}
