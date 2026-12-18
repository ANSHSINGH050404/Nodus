//! Find results follow the retained identity of a parsed reading snapshot.

use std::{
    cell::RefCell,
    rc::{Rc, Weak},
};

use super::{ReadingDocument, ReadingMatch};

struct CachedFind {
    document: Weak<ReadingDocument>,
    query: String,
    matches: Rc<Vec<ReadingMatch>>,
}

#[derive(Default, Debug)]
pub(super) struct ReadingFindCache {
    cached: RefCell<Option<CachedFind>>,
}

impl std::fmt::Debug for CachedFind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CachedFind")
            .field("match_count", &self.matches.len())
            .finish_non_exhaustive()
    }
}

impl ReadingFindCache {
    pub fn matches(&self, document: &Rc<ReadingDocument>, query: &str) -> Rc<Vec<ReadingMatch>> {
        let identity = Rc::downgrade(document);
        let mut cached = self.cached.borrow_mut();
        if let Some(current) = cached.as_ref()
            && Weak::ptr_eq(&current.document, &identity)
            && current.query == query
        {
            return current.matches.clone();
        }
        let matches = Rc::new(super::find_matches(document, query));
        *cached = Some(CachedFind {
            document: identity,
            query: query.to_owned(),
            matches: matches.clone(),
        });
        matches
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_share_results_and_invalidate_for_queries_and_new_snapshots() {
        let cache = ReadingFindCache::default();
        let document = Rc::new(super::super::parse("cat**fish**\n\n- cat\n- fish\n"));
        let first = cache.matches(&document, "catfish");
        assert_eq!(first.len(), 1);
        assert!(Rc::ptr_eq(&first, &cache.matches(&document, "catfish")));
        let next_query = cache.matches(&document, "fish");
        assert!(!Rc::ptr_eq(&first, &next_query));
        assert_eq!(next_query.len(), 2);
        let edited = Rc::new(super::super::parse("removed"));
        assert!(cache.matches(&edited, "fish").is_empty());
    }
}
