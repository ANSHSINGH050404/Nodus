# Issue 64 implementation record

The goal is to complete the desktop audit in GitHub issue 64, including its
defects, performance work, native checks and proposed features. This record
tracks remaining work across implementation sessions. An unchecked item is
still part of the goal.

## Defects

- [x] Reject destinations excluded from scans and backups across creation,
  rename, moves and daily preferences. Verified by audit regression tests.
- [x] Prevent formatting panics beside multibyte characters. Verified by audit regression tests.
- [x] Preserve third-note destinations during note rename. Verified by audit regression tests.
- [x] Preserve YAML list and delimiter boundaries during property edits.
  Verified by audit regression tests.
- [x] Preserve table structure across reading chunks. Tests cover boundary
  positions, alignment, 1,100 body rows and absolute task offsets.
- [x] Resolve headings beyond the first reading chunk, including note embeds.
  Verified through line 1,201.
- [x] Prevent Reading Find from joining separate list items or table cells.
  Verified with list, table, quote and inline-formatting controls.
- [x] Make empty-list exit one undo operation. Verified by audit regression tests.
- [x] Use consistent Greek sigma folding across search surfaces. Verified by audit regression tests.
- [x] Correct Workspace Health image decoding and image embed classification.
  Verified using the shared Reading mode decoder.

## Performance

- [x] Share lazy search caches across snapshots and isolate caches on edits.
  Verified for cache reuse, blank queries and snapshot isolation.
- [x] Use local grapheme lookup for cursor motion. Verified for combining marks, emoji sequences and CRLF.
- [x] Reuse highlighting, wrapping and word counts after edits. Source-range
  replay updates affected lines until parser state stabilizes. Cached line
  starts and text counts handle undo/redo/reload; unchanged wrapping and Find
  results are shared. Recovery mirrors replay edits, freeze at save barriers
  and copy full snapshots on the worker. Core and native checks pass.
- [ ] Move note open, save, creation refresh and session I/O off the UI thread.
- [x] Construct Replace All text in one pass. Verified for growing, shrinking, unchanged and Unicode replacements with undo/redo.
- [ ] Scale reading chunks and workspace panels without repeated full copies.

## Native checks

- [x] Preserve loaded reading content and position after task edit, undo, redo
  and restart.
  Implemented with a revision-aware reading cache and persisted loaded extent.
  Core regression checks and both native smoke phases pass.
- [x] Restore each note's own reading or editing mode.
  Per-note mode persistence and active-note mode controls are implemented.
  Legacy sessions keep their existing fallback. Core and native round-trip checks pass.
- [x] Retry stale searches and distinguish full index generations.
  Implemented retained corpus identities and retries for modal and sidebar
  searches. Identity regressions and native autosave/refresh checks pass.

## Features

- [x] Jump to the matched text from workspace search. Implemented for modal
  and sidebar results using current editor text and Unicode source offsets.
  Native Enter checks pass for late matches, Unicode folding, unsaved edits
  and title-only results.
- [x] Add a searchable heading outline and Copy link to heading. Implemented
  with background parsing, current-section marking, unique fragments, mode
  preservation and position-aware Back/Forward. Native verification passes
  in Source, Live Preview and Reading mode, including a duplicate heading
  beyond line 1,200 and copying its distinct local fragment link.
- [x] Restore complete split pane state. Implemented with a UI-independent
  pane model, validated note/image paths and missing-entry reconciliation.
  Six session regressions and both native desktop processes pass, including
  image tabs, orientation, ratio, active tabs and shared buffers.
- [ ] Refresh incrementally after external changes.
- [ ] Highlight conflict differences and offer Save both.
- [x] Page beyond the first search results. Core and native checks pass for
  237 ranked matches, modal/sidebar paging, repeated requests and corpus changes.
- [ ] Complete WikiLinks while typing and offer confirmed note creation.
- [ ] Review tasks across workspace folders.
- [ ] Show verified backup coverage and configurable local reminders.
- [ ] List potentially unused attachments with references and uncertainty.
- [ ] Save Project Board grouping, filters and sorting.
- [ ] Save graph filters and depth.
- [ ] Add weekly notes and previewed task carry-forward.
- [ ] Flag stale code references and preview repairs.

## Verification

The full-target suite passed 406 tests with six ignored, including 349 library
tests, 23 audit regression tests and six pane-session tests. The audit test file is
`tests/audit_regressions.rs`. Both reading/search native smoke phases passed. Concurrent
indexing edits were present at the start and continued during this session.
Duplicate helper definitions encountered during integration were reconciled.

This full-target run includes the reading cache, corpus identities, split
sessions, search navigation/paging, heading outline and navigation history.
The native outline check initially failed because its synthetic typing event
reset selection after the harness chose a row. The separated input sequence
passes for all three modes, copying and position history. Search navigation
and pagination also pass again. Both reading/search restart phases and both
split-pane restart phases pass. The desktop build and both release benchmark
files pass. Updated measurements are recorded in `docs/performance.md`.
Incremental highlighting, counts, line lookup and recovery deltas are now
integrated. The latest targeted pass has 369 library tests, 23 audit
regressions and six pane-session tests, with two library tests ignored.
The new save-barrier and cloned-buffer regressions failed before their fixes
and pass now. Strict Clippy also passes. Local iteration uses
`--config 'profile.dev.package.nodus.opt-level=0'` for Nodus only;
final default-profile verification remains required.

The 30-second native 1 MiB typing probe passed in both Source and Live Preview,
274 inputs each. Dispatch p95 was 0.718 ms and 0.704 ms, respectively. Both
modes remeasured one line per edit at p95. These are dispatch/layout-reuse
measurements in the debug iteration profile. Presentation-frame timing is
unmeasured. All existing native smoke phases also pass after these changes.

`tests/audit_performance.rs` retains synthetic search and 1 MiB note benchmarks.
Run explicitly with `cargo test --locked --release --test audit_performance --
--ignored --nocapture --test-threads=1`. The measured comparisons are recorded
in `docs/performance.md`, including remaining slow paths.

`examples/reading_state_smoke.rs` exercises task editing, native Undo/Redo,
independent note modes, reading scroll restoration and unchanged queries after
an external refresh. Run its `prepare` and `restore` phases in separate desktop
processes. Both phases passed, including autosaves while search stayed open
and reading-position restoration near the late task.

Formatting and Clippy with warnings denied passed after the split-session changes.
Search navigation and pagination also pass strict Clippy and native checks.
The full goal still
requires current-worktree verification, the remaining implementations and native
interaction checks. Cross-platform completion is still unverified.

Reading Find now shares cached results between rendering and navigation,
keyed by retained parsed-document identity and query. Strict Clippy passes;
all 40 Reading-filtered library tests pass in the debug iteration profile.
Shared reading-block storage is prepared but not integrated. Reading
virtualization and workspace-panel snapshot work remain pending.

## Release 0.4.6 verification

Final default-profile verification passed formatting, strict all-target Clippy,
all-target tests (427 passed, six ignored) and the desktop build. The first
local full-suite attempt ran out of disk while linking; Cargo's package cache
cleanup freed 43 GiB, and the repeat passed. Remote tests passed on Windows,
macOS and Ubuntu. Package workflows and release checks are tracked separately
from the still-open roadmap above.
