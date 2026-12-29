//! Immutable top-level blocks shared by reading snapshots and embeds.

use std::{ops::{Index, Range}, sync::Arc};

use super::Block;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReadingBlocks(Vec<Arc<Block>>);

impl ReadingBlocks {
    pub fn len(&self) -> usize { self.0.len() }
    pub fn is_empty(&self) -> bool { self.0.is_empty() }
    pub fn get(&self, index: usize) -> Option<&Block> { self.0.get(index).map(Arc::as_ref) }
    pub fn first(&self) -> Option<&Block> { self.0.first().map(Arc::as_ref) }
    pub fn last(&self) -> Option<&Block> { self.0.last().map(Arc::as_ref) }
    pub fn last_mut(&mut self) -> Option<&mut Block> { self.0.last_mut().map(Arc::make_mut) }
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &Block> + ExactSizeIterator {
        self.0.iter().map(Arc::as_ref)
    }
    pub fn append(&mut self, other: &mut Self) { self.0.append(&mut other.0); }
    pub fn push(&mut self, block: Block) { self.0.push(Arc::new(block)); }
    pub fn remove(&mut self, index: usize) -> Block { Arc::unwrap_or_clone(self.0.remove(index)) }
    pub fn shared_range(&self, range: Range<usize>) -> Self { Self(self.0[range].to_vec()) }
}

impl Index<usize> for ReadingBlocks {
    type Output = Block;
    fn index(&self, index: usize) -> &Block { &self.0[index] }
}

impl From<Vec<Block>> for ReadingBlocks {
    fn from(blocks: Vec<Block>) -> Self { blocks.into_iter().collect() }
}

impl FromIterator<Block> for ReadingBlocks {
    fn from_iter<T: IntoIterator<Item = Block>>(iter: T) -> Self {
        Self(iter.into_iter().map(Arc::new).collect())
    }
}

impl Extend<Block> for ReadingBlocks {
    fn extend<T: IntoIterator<Item = Block>>(&mut self, iter: T) {
        self.0.extend(iter.into_iter().map(Arc::new));
    }
}

impl IntoIterator for ReadingBlocks {
    type Item = Block;
    type IntoIter = std::iter::Map<std::vec::IntoIter<Arc<Block>>, fn(Arc<Block>) -> Block>;
    fn into_iter(self) -> Self::IntoIter { self.0.into_iter().map(Arc::unwrap_or_clone) }
}

impl<'a> IntoIterator for &'a ReadingBlocks {
    type Item = &'a Block;
    type IntoIter = std::iter::Map<std::slice::Iter<'a, Arc<Block>>, fn(&'a Arc<Block>) -> &'a Block>;
    fn into_iter(self) -> Self::IntoIter { self.0.iter().map(Arc::as_ref) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshots_and_sections_share_existing_blocks_until_they_change() {
        let mut blocks: ReadingBlocks = vec![Block::Rule, Block::Paragraph(Vec::new())].into();
        let snapshot = blocks.clone();
        let section = blocks.shared_range(0..1);
        assert!(std::ptr::eq(&blocks[0], &snapshot[0]));
        assert!(std::ptr::eq(&blocks[0], &section[0]));
        *blocks.last_mut().unwrap() = Block::Rule;
        assert!(matches!(snapshot[1], Block::Paragraph(_)));
        assert_eq!(blocks[1], Block::Rule);
        assert!(std::ptr::eq(&blocks[0], &snapshot[0]));
        assert!(!std::ptr::eq(&blocks[1], &snapshot[1]));
    }
}
