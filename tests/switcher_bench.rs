use nodus::{NoteId, index::IndexRevision, navigation::switcher::SwitcherCache};
use std::{hint::black_box, sync::Arc, time::Instant};

#[test]
#[ignore = "Local timing sample; excludes rendering and dispatch"]
fn switcher_cold_and_cached_queries() {
    for count in [10_000, 50_000] {
        let notes: Vec<_> = (0..count)
            .map(|i| NoteId::parse(format!("notes/Note{i:05}.md")).unwrap())
            .collect();
        let mut cache = SwitcherCache::default();
        let revision = IndexRevision::default();
        let started = Instant::now();
        let ranked = cache.matches(&notes, revision.clone(), "note", &[]);
        let cold = started.elapsed();
        assert_eq!(ranked.len(), 50);
        let started = Instant::now();
        for _ in 0..200 {
            let cached = cache.matches(&notes, revision.clone(), "note", &[]);
            assert!(Arc::ptr_eq(&ranked, &cached));
            black_box(cached);
        }
        println!(
            "{count} notes: cold ranking {:?}; 200 cached reads {:?}",
            cold,
            started.elapsed()
        );
    }
}
