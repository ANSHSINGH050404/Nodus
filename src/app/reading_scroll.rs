//! Variable-height reading viewport with a legacy pixel-scroll bridge.
use crate::{index::IndexRevision, persistence::ReadingAnchor};
use gpui::{ListAlignment, ListOffset, ListState, Pixels, Point, point, px};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    rc::Rc,
};

#[derive(Clone, PartialEq)]
pub(super) struct LayoutKey {
    pub revision: u64,
    pub width: u32,
    pub font: u32,
    pub line_height: u32,
    pub index: IndexRevision,
    pub folds: u64,
}

enum Pending {
    Anchor(ReadingAnchor),
    Pixels(f32),
}

#[derive(Clone)]
pub struct ReadingScroll(Rc<Inner>);
struct Inner {
    list: ListState,
    key: RefCell<Option<LayoutKey>>,
    block_count: Cell<usize>,
    pending: RefCell<Option<Pending>>,
    heights: RefCell<BTreeMap<usize, f32>>,
    math_starts: RefCell<Rc<Vec<usize>>>,
    rendered: Cell<usize>,
}

impl Default for ReadingScroll {
    fn default() -> Self {
        Self(Rc::new(Inner {
            list: ListState::new(0, ListAlignment::Top, px(super::theme::READING_OVERDRAW)),
            key: RefCell::new(None),
            block_count: Cell::new(0),
            pending: RefCell::new(None),
            heights: RefCell::new(BTreeMap::new()),
            math_starts: Default::default(),
            rendered: Cell::new(0),
        }))
    }
}

impl ReadingScroll {
    pub(super) fn synchronize(
        &self,
        key: LayoutKey,
        count: usize,
        truncated: bool,
        math_starts: impl FnOnce() -> Vec<usize>,
    ) -> Rc<Vec<usize>> {
        let changed = self.0.key.borrow().as_ref() != Some(&key);
        let content_changed = self.0.key.borrow().as_ref().is_none_or(|previous| {
            previous.revision != key.revision || previous.index != key.index
        });
        let old_blocks = self.0.block_count.get();
        let item_count = count + usize::from(truncated);
        if changed {
            let top = self.0.list.logical_scroll_top();
            self.0.list.reset(item_count);
            self.0.list.scroll_to(ListOffset {
                item_ix: top.item_ix.min(item_count.saturating_sub(1)),
                offset_in_item: top.offset_in_item,
            });
            self.0.heights.borrow_mut().clear();
        } else if self.0.list.item_count() != item_count || old_blocks != count {
            self.0.list.splice(
                old_blocks.min(count)..self.0.list.item_count(),
                item_count.saturating_sub(old_blocks.min(count)),
            );
        }
        if content_changed || old_blocks != count {
            *self.0.math_starts.borrow_mut() = Rc::new(math_starts());
        }
        *self.0.key.borrow_mut() = Some(key);
        self.0.block_count.set(count);
        if let Some(pending) = self.0.pending.borrow_mut().take() {
            match pending {
                Pending::Anchor(anchor) => self.0.list.scroll_to(ListOffset {
                    item_ix: anchor.block.min(item_count.saturating_sub(1)),
                    offset_in_item: px(anchor.offset),
                }),
                Pending::Pixels(y) => self.0.list.scroll_to(ListOffset {
                    item_ix: 0,
                    offset_in_item: px(y),
                }),
            }
        }
        self.0.rendered.set(0);
        self.0.math_starts.borrow().clone()
    }

    pub fn anchor(&self) -> Option<ReadingAnchor> {
        if let Some(Pending::Anchor(anchor)) = &*self.0.pending.borrow() {
            return Some(*anchor);
        }
        if self.0.key.borrow().is_none() {
            return None;
        }
        let offset = self.0.list.logical_scroll_top();
        Some(ReadingAnchor {
            block: offset
                .item_ix
                .min(self.0.block_count.get().saturating_sub(1)),
            offset: f32::from(offset.offset_in_item).max(0.0),
        })
    }

    pub fn restore(&self, anchor: Option<ReadingAnchor>, legacy_y: f32) {
        *self.0.pending.borrow_mut() = Some(
            anchor
                .filter(|anchor| anchor.offset.is_finite() && anchor.offset >= 0.0)
                .map(Pending::Anchor)
                .unwrap_or(Pending::Pixels(if legacy_y.is_finite() {
                    legacy_y.max(0.0)
                } else {
                    0.0
                })),
        );
    }

    pub fn top_item(&self) -> usize {
        self.anchor().map_or(0, |anchor| anchor.block)
    }
    pub fn scroll_to_top_of_item(&self, index: usize) {
        let anchor = ReadingAnchor {
            block: index,
            offset: 0.0,
        };
        *self.0.pending.borrow_mut() = Some(Pending::Anchor(anchor));
        if self.0.list.item_count() > 0 {
            self.0.list.scroll_to(ListOffset {
                item_ix: index.min(self.0.list.item_count() - 1),
                offset_in_item: px(0.0),
            });
        }
    }
    pub fn set_offset(&self, offset: Point<Pixels>) {
        self.restore(None, -f32::from(offset.y));
    }
    /// Estimated pixel position for legacy consumers. Logical block anchors
    /// remain exact even when preceding rows have never been measured.
    pub fn offset(&self) -> Point<Pixels> {
        if let Some(Pending::Pixels(y)) = &*self.0.pending.borrow() {
            return point(px(0.0), px(-*y));
        }
        let anchor = self.anchor().unwrap_or_default();
        let heights = self.0.heights.borrow();
        let (known, sum) = heights
            .range(..anchor.block)
            .fold((0, 0.0), |(count, sum), (_, height)| {
                (count + 1, sum + height)
            });
        point(
            px(0.0),
            px(-(sum
                + anchor.block.saturating_sub(known) as f32
                    * super::theme::READING_ESTIMATED_ROW_HEIGHT
                + anchor.offset)),
        )
    }
    pub(super) fn list(&self) -> ListState {
        self.0.list.clone()
    }
    pub(super) fn measured(&self, index: usize, height: f32) {
        self.0.heights.borrow_mut().insert(index, height);
    }
    pub(super) fn built_row(&self) {
        self.0.rendered.set(self.0.rendered.get() + 1);
    }
    pub fn rendered_rows(&self) -> usize {
        self.0.rendered.get()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn key() -> LayoutKey {
        LayoutKey {
            revision: 1,
            width: 696.0_f32.to_bits(),
            font: 14.0_f32.to_bits(),
            line_height: 1.6_f32.to_bits(),
            index: Default::default(),
            folds: 0,
        }
    }
    #[test]
    fn jumps_before_layout_survive_append_resize_and_height_invalidation() {
        let scroll = ReadingScroll::default();
        let key = key();
        scroll.scroll_to_top_of_item(900);
        scroll.synchronize(key.clone(), 1_000, true, || vec![0; 1_000]);
        assert_eq!(scroll.top_item(), 900);
        scroll.list().scroll_to(ListOffset {
            item_ix: 900,
            offset_in_item: px(7.0),
        });
        scroll.synchronize(key.clone(), 2_000, false, || vec![0; 2_000]);
        assert_eq!(
            scroll.anchor(),
            Some(ReadingAnchor {
                block: 900,
                offset: 7.0
            })
        );
        let mut resized = key;
        resized.width = 480.0_f32.to_bits();
        scroll.synchronize(resized, 2_000, false, || {
            panic!("resize must not rescan Markdown math")
        });
        assert_eq!(
            scroll.anchor(),
            Some(ReadingAnchor {
                block: 900,
                offset: 7.0
            })
        );
        let restored = ReadingScroll::default();
        restored.restore(scroll.anchor(), 99_999.0);
        restored.synchronize(super::tests::key(), 2_000, false, || vec![0; 2_000]);
        assert_eq!(restored.anchor(), scroll.anchor());
    }
    #[test]
    fn legacy_pixels_remain_readable_and_invalid_anchors_use_the_fallback() {
        let scroll = ReadingScroll::default();
        scroll.restore(None, 512.0);
        assert_eq!(f32::from(scroll.offset().y), -512.0);
        scroll.synchronize(key(), 100, false, || vec![0; 100]);
        assert_eq!(scroll.list().logical_scroll_top().offset_in_item, px(512.0));
        scroll.restore(
            Some(ReadingAnchor {
                block: usize::MAX,
                offset: f32::NAN,
            }),
            7.0,
        );
        scroll.synchronize(key(), 100, false, || vec![0; 100]);
        assert_eq!(scroll.list().logical_scroll_top().offset_in_item, px(7.0));
    }
}
