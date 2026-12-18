use nodus::{
    NoteBuffer, NoteId, NoteIndex,
    index::SharedNoteIndex,
    markdown::highlight::highlight_document,
    notes::EditKind,
    search::find::{FindCache, find_all},
};
use std::{hint::black_box, time::Instant};
fn ms<F: FnMut()>(name: &str, n: usize, mut f: F) {
    let mut v = vec![];
    for _ in 0..n {
        let t = Instant::now();
        f();
        v.push(t.elapsed().as_secs_f64() * 1000.);
    }
    v.sort_by(f64::total_cmp);
    println!(
        "{} min {:.3} ms median {:.3} ms max {:.3} ms n={n}",
        name,
        v[0],
        v[n / 2],
        v[n - 1]
    );
}
#[test]
#[ignore = "Local performance measurements, run explicitly in release mode"]
fn interactive_paths() {
    let notes:Vec<_>=(0..10_000).map(|i| {
        let note=NoteId::parse(format!("notes/Note{i:05}.md")).unwrap();
        let tag=i%50;
        let text=format!("# Note {i}\n\nThis is note number {i} about knowledge management.\nIt mentions [[Note{i:05}]] and [[Missing]] and #tag{tag}.\n{}", "Lorem ipsum dolor sit amet, consectetur adipiscing elit. ".repeat(12));
        (note,text)
    }).collect();
    println!(
        "bytes {}",
        notes.iter().map(|(_, s)| s.len()).sum::<usize>()
    );
    let mut owner = SharedNoteIndex::from(NoteIndex::build(notes));
    let query = "knowledge";
    let reused = owner.clone();
    ms("snapshot first, builds shared cache", 1, || {
        assert_eq!(reused.search(query, 50).len(), 50)
    });
    ms("reused warm", 7, || {
        assert_eq!(reused.search(query, 50).len(), 50)
    });
    drop(reused);
    ms("separate snapshot incl drop", 7, || {
        let snapshot = owner.clone();
        assert_eq!(snapshot.search(query, 50).len(), 50);
    });
    assert!(owner.search_index().is_some());
    let first = NoteId::parse("notes/Note00000.md").unwrap();
    let mut i = 0;
    ms("update alone", 7, || {
        i += 1;
        owner.update(
            first.clone(),
            &format!("update {i} #tag0 [[Note00000]] [[Missing]]"),
        );
    });
    let mut changes = Vec::new();
    for _ in 0..7 {
        i += 1;
        let held = owner.clone();
        let t = Instant::now();
        owner.update(
            first.clone(),
            &format!("update {i} #tag0 [[Note00000]] [[Missing]]"),
        );
        changes.push(t.elapsed().as_secs_f64() * 1000.);
        assert_ne!(owner.links_revision(), held.links_revision());
        drop(held);
    }
    changes.sort_by(f64::total_cmp);
    println!("update held excl reader drop {:?}", changes);
}
#[test]
#[ignore = "Local performance measurements, run explicitly in release mode"]
fn long_note() {
    let line = format!(
        "{:63}\n",
        "- [ ] review **draft** with [[Team]] on #work and coffee"
    );
    let text = line.repeat(16384);
    println!("line={:?} bytes={}", line, text.len());
    let mut b = NoteBuffer::new(text.clone());
    let mid = b.len() / 2;
    ms("right at middle", 11, || {
        b.set_cursor(mid);
        b.move_right();
        assert_eq!(b.cursor(), mid + 1);
    });
    ms("left at middle", 11, || {
        b.set_cursor(mid);
        b.move_left();
        assert_eq!(b.cursor(), mid - 1);
    });
    ms("right at start", 11, || {
        b.set_cursor(0);
        b.move_right();
        assert_eq!(b.cursor(), 1);
    });
    ms("highlight incl drop", 11, || {
        black_box(highlight_document(&text));
    });
    let mut highlighted = nodus::markdown::highlight::HighlightCache::new(&text);
    ms("incremental highlight insert plus undo", 11, || {
        highlighted.apply_edit(mid..mid, "changed ");
        assert_eq!(highlighted.last_reparsed_lines(), 1);
        highlighted.apply_edit(mid..mid + "changed ".len(), "");
        assert_eq!(highlighted.last_reparsed_lines(), 1);
    });
    ms("word_count initial", 1, || {
        black_box(b.word_count());
    });
    ms("word_count cached", 11, || {
        black_box(b.word_count());
    });
    ms("find_all review", 11, || {
        assert_eq!(find_all(&text, "review").len(), 16384)
    });
    let mut find = FindCache::default();
    assert_eq!(find.matches(&text, b.revision(), "review").len(), 16384);
    ms("find cached result snapshot", 11, || {
        assert_eq!(
            black_box(find.matches(&text, b.revision(), "review")).len(),
            16384
        );
    });
    let matches = find_all(&text, "review");
    ms("replace_ranges plus create", 5, || {
        let mut b = NoteBuffer::new(text.clone());
        assert_eq!(
            b.replace_ranges(&matches, "reviewed", EditKind::Replace),
            16384
        );
        assert_eq!(b.len(), text.len() + 32768);
    });
}
