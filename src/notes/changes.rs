//! Bounded edits for replay into an in-memory recovery mirror.

use std::{ops::Range, sync::Arc};

const MAX_PATCHES: usize = 128;
const MAX_INSERTED_BYTES: usize = 64 * 1024;

#[derive(Clone, Debug, Default)]
pub struct BufferEpoch(Arc<()>);

impl PartialEq for BufferEpoch {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}
impl Eq for BufferEpoch {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextPatch {
    pub range: Range<usize>,
    pub inserted: String,
}

#[derive(Debug)]
pub struct TextChanges {
    epoch: BufferEpoch,
    before: u64,
    after: u64,
    patches: Option<Vec<TextPatch>>,
}

impl TextChanges {
    pub fn epoch(&self) -> &BufferEpoch {
        &self.epoch
    }
    pub fn before_revision(&self) -> u64 {
        self.before
    }
    pub fn after_revision(&self) -> u64 {
        self.after
    }
    /// `None` requires one fresh snapshot, for example after reload or a large
    /// unconsumed batch. Subsequent edits can resume bounded replay.
    pub fn patches(&self) -> Option<&[TextPatch]> {
        self.patches.as_deref()
    }

    pub(crate) fn append(&mut self, next: Self) {
        let contiguous = self.epoch == next.epoch && self.after == next.before;
        self.after = next.after;
        if !contiguous {
            self.epoch = next.epoch;
            self.before = next.before;
            self.patches = None;
            return;
        }
        match (&mut self.patches, next.patches) {
            (Some(current), Some(mut added))
                if current.len() + added.len() <= MAX_PATCHES
                    && current
                        .iter()
                        .chain(&added)
                        .map(|patch| patch.inserted.len())
                        .sum::<usize>()
                        <= MAX_INSERTED_BYTES =>
            {
                current.append(&mut added);
            }
            _ => self.patches = None,
        }
    }
}

#[derive(Debug)]
pub(super) struct PendingChanges {
    epoch: BufferEpoch,
    before: u64,
    patches: Option<Vec<TextPatch>>,
    inserted_bytes: usize,
}

impl Clone for PendingChanges {
    fn clone(&self) -> Self {
        Self {
            epoch: BufferEpoch::default(),
            before: self.before,
            patches: None,
            inserted_bytes: 0,
        }
    }
}

impl PendingChanges {
    pub fn new(revision: u64) -> Self {
        Self {
            epoch: BufferEpoch::default(),
            before: revision,
            patches: Some(Vec::new()),
            inserted_bytes: 0,
        }
    }

    pub fn reset(&mut self, revision: u64) {
        *self = Self::new(revision);
        self.patches = None;
    }

    pub fn record(&mut self, range: Range<usize>, inserted: &str) {
        let Some(patches) = &mut self.patches else {
            return;
        };
        if patches.len() == MAX_PATCHES || inserted.len() > MAX_INSERTED_BYTES - self.inserted_bytes
        {
            self.patches = None;
            self.inserted_bytes = 0;
            return;
        }
        patches.push(TextPatch {
            range,
            inserted: inserted.to_owned(),
        });
        self.inserted_bytes += inserted.len();
    }

    pub fn take(&mut self, revision: u64) -> TextChanges {
        let changes = TextChanges {
            epoch: self.epoch.clone(),
            before: self.before,
            after: revision,
            patches: self.patches.take(),
        };
        self.before = revision;
        self.inserted_bytes = 0;
        self.patches = Some(Vec::new());
        changes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contiguous_batches_merge_and_discontinuous_sources_require_a_snapshot() {
        let mut pending = PendingChanges::new(1);
        pending.record(0..0, "a");
        let mut first = pending.take(2);
        pending.record(1..1, "é");
        first.append(pending.take(3));
        assert_eq!((first.before_revision(), first.after_revision()), (1, 3));
        assert_eq!(first.patches().unwrap().len(), 2);
        pending.reset(4);
        first.append(pending.take(5));
        assert!(first.patches().is_none());
    }

    #[test]
    fn bounded_batches_resume_after_snapshot_and_reload_changes_identity() {
        let mut pending = PendingChanges::new(1);
        for i in 0..MAX_PATCHES + 1 {
            pending.record(i..i, "x");
        }
        let full = pending.take(2);
        assert!(full.patches().is_none());
        pending.record(0..1, "é");
        let next = pending.take(3);
        assert_eq!(next.epoch(), full.epoch());
        assert_eq!((next.before_revision(), next.after_revision()), (2, 3));
        assert_eq!(
            next.patches().unwrap(),
            [TextPatch {
                range: 0..1,
                inserted: "é".into()
            }]
        );
        pending.reset(4);
        let reload = pending.take(5);
        assert_ne!(next.epoch(), reload.epoch());
        assert!(reload.patches().is_none());
    }

    #[test]
    fn insertion_bytes_are_bounded_and_empty_batches_keep_revisions() {
        let mut pending = PendingChanges::new(1);
        pending.record(0..0, &"x".repeat(MAX_INSERTED_BYTES + 1));
        assert!(pending.take(2).patches().is_none());
        let empty = pending.take(2);
        assert!(empty.patches().unwrap().is_empty());
        assert_eq!((empty.before_revision(), empty.after_revision()), (2, 2));
    }
}
