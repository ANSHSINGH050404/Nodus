//! Ad-hoc benchmark for the knowledge index at scale.
//!
//! Run with: cargo test --test search_bench -- --ignored --nocapture
//! (or cargo bench if configured)

use nodus::index::{NoteIndex, SharedNoteIndex};
use nodus::notes::NoteId;
use std::time::Instant;

#[test]
#[ignore]
fn bench_index_10k_notes() {
    let note_count = 10_000;
    let notes: Vec<(NoteId, String)> = (0..note_count)
        .map(|i| {
            let path = format!("notes/Note{i:05}.md");
            let note = NoteId::parse(&path).unwrap();
            let tag = i % 50;
            let text = format!(
                "# Note {i}\n\nThis is note number {i} about knowledge management.\n\
                 It mentions [[Note{i:05}]] and [[Missing]] and #tag{tag}.\n\
                 {}",
                "Lorem ipsum dolor sit amet, consectetur adipiscing elit. ".repeat(12)
            );
            (note, text)
        })
        .collect();

    let total_bytes: usize = notes.iter().map(|(_, t)| t.len()).sum();
    println!("Vault: {note_count} notes, {} KB", total_bytes / 1024);

    let t0 = Instant::now();
    let mut index = SharedNoteIndex::from(NoteIndex::build(notes.clone()));
    println!("Build: {:?}", t0.elapsed());
    assert_eq!(index.note_count(), note_count);

    let cloned_at = Instant::now();
    let snapshot = index.clone();
    println!("Snapshot clone: {:?}", cloned_at.elapsed());
    assert_eq!(snapshot.note_count(), note_count);
    drop(snapshot);

    // Full-text search for a common term (first call builds the lazy index)
    let t1 = Instant::now();
    let hits = index.search("knowledge", 50);
    let first_search = t1.elapsed();
    assert_eq!(hits.len(), 50);
    println!(
        "Search 'knowledge' (limit 50, first, builds index): {:?}, {} results",
        first_search,
        hits.len()
    );

    // Second call reuses the built index
    let t1b = Instant::now();
    let hits_b = index.search("knowledge", 50);
    assert_eq!(hits_b.len(), 50);
    println!(
        "Search 'knowledge' (limit 50, cached): {:?}, {} results",
        t1b.elapsed(),
        hits_b.len()
    );

    // Search for a rare term
    let t2 = Instant::now();
    let hits2 = index.search("Note05000", 10);
    assert_eq!(hits2.len(), 1);
    assert_eq!(hits2[0].note, NoteId::parse("notes/Note05000.md").unwrap());
    println!(
        "Search 'Note05000' (limit 10): {:?}, {} results",
        t2.elapsed(),
        hits2.len()
    );

    // Title-only filtering (quick switcher style)
    let t3 = Instant::now();
    let filter = "note05";
    let matching: usize = notes
        .iter()
        .filter(|(n, _)| n.title().to_lowercase().contains(filter))
        .count();
    println!(
        "Title filter '{filter}': {:?}, {} matches",
        t3.elapsed(),
        matching
    );

    // Update a note (save path)
    let t4 = Instant::now();
    index.update(
        NoteId::parse("notes/Note00000.md").unwrap(),
        "# Updated\n\nNew content about search performance.",
    );
    println!("Update one note: {:?}", t4.elapsed());
    let updated = index.search("title:Note00000 performance", 10);
    assert_eq!(updated.len(), 1);
    assert_eq!(
        updated[0].note,
        NoteId::parse("notes/Note00000.md").unwrap()
    );
}

#[test]
#[ignore]
fn bench_index_50k_notes() {
    let note_count = 50_000;
    let notes: Vec<(NoteId, String)> = (0..note_count)
        .map(|i| {
            let path = format!("notes/Note{i:05}.md");
            let note = NoteId::parse(&path).unwrap();
            let text = format!("# Note {i}\n\nContent about topic {i}.\n#tag{}", i % 100);
            (note, text)
        })
        .collect();

    let total_bytes: usize = notes.iter().map(|(_, t)| t.len()).sum();
    println!("Vault: {note_count} notes, {} KB", total_bytes / 1024);

    let t0 = Instant::now();
    let mut index = SharedNoteIndex::from(NoteIndex::build(notes));
    println!("Build: {:?}", t0.elapsed());
    assert_eq!(index.note_count(), note_count);
    let search_at = Instant::now();
    let hits = index.search("title:Note49999", 10);
    println!("50k title search: {:?}", search_at.elapsed());
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].note, NoteId::parse("notes/Note49999.md").unwrap());
    drop(index);
}
