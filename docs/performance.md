# Performance

Speed is a product feature. This page defines the budgets, how to reproduce
each measurement, and what the app records about itself. Budgets are release
checks, not CI gates; a change that exceeds one needs recorded evidence and a
written reason, not a silent regression.

## Reference machine

- Four-core x86-64 laptop, 16 GB RAM, SSD, integrated graphics.
- 1280x820 window, release build, no debugger attached.
- A disposable workspace with 10,000 Markdown notes.
- A single long note of roughly 1 MB for typing and scrolling checks.

Results from other hardware are useful, but a release decision uses this
configuration or an explicitly recorded equivalent.

## Budgets

| Measure | Budget | Instrumentation |
| --- | ---: | --- |
| First frame | < 500 ms | `first_frame` event |
| 10,000-note workspace scan | < 2 s | `workspace_scan` event |
| Read a note from disk | < 20 ms | `note_read` event |
| Open a note to a usable caret | < 100 ms | platform profiler |
| First search results | < 150 ms | `search_bench` output |
| Typing frame time, 95th percentile | < 16 ms | platform profiler |

If a metric has no automated event, say so when reporting it. Do not present a
proxy as the measured value.

## Startup events

`src/diagnostics.rs` writes allowlisted JSONL to the OS local-data directory:

- Windows: `%LOCALAPPDATA%\Nodus\diagnostics\app.jsonl`
- macOS: `~/Library/Application Support/Nodus/diagnostics/app.jsonl`
- Linux: `$XDG_DATA_HOME/Nodus/diagnostics/app.jsonl` (or
  `~/.local/share/Nodus/diagnostics/app.jsonl`)

Events:

| Event | Fields | Meaning |
| --- | --- | --- |
| `startup` | version, OS, architecture | Binary started |
| `state_load` | `duration_ms` | Persisted session state loaded |
| `first_frame` | `duration_ms` | First registered frame callback |
| `workspace_scan` | `duration_ms`, `note_count` | Workspace opened and indexed in the background |
| `note_read` | `duration_ms` | A note file was read (view creation is measured separately) |
| `panic` | version, OS, architecture | Panic hook ran |

Timing events contain only durations, versions, platform facts and optional
counts. They never contain note text, note titles, search queries or workspace
paths. Interaction timings are queued to a background writer, so recording one
never performs disk work on the UI thread. The log is capped at 256 KB and
rotated to `app.previous.jsonl`.

To measure a cold start, close Nodus, note the current time, launch the release
build, and read the newest events:

```powershell
Get-Content "$env:LOCALAPPDATA\Nodus\diagnostics\app.jsonl" -Tail 8
```

```bash
tail -n 8 "$HOME/Library/Application Support/Nodus/diagnostics/app.jsonl"   # macOS
tail -n 8 "${XDG_DATA_HOME:-$HOME/.local/share}/Nodus/diagnostics/app.jsonl" # Linux
```

The first frame callback is the earliest frame the app can observe. Visible
presentation may land one compositor frame later; report that distinction when
a result is close to the budget.

## Workspace and index benchmark

The ignored benchmark builds 10,000 and 50,000 note indexes in memory, then
measures index build, snapshot clone, first and cached search, title filtering
and a single-note update:

```powershell
cargo test --locked --release --test search_bench -- --ignored --nocapture --test-threads=1
```

`search_bench` prints timings and asserts only result counts. Treat the printed
first-search time as the measurement; do not turn it into a flaky CI threshold.

### Recorded run

2026-12-14, Nodus 0.4.1, Windows 11 (10.0.26300), Intel Core i5-12500H
(12 cores, 16 threads), 16 GB RAM, release build. This is recorded development
evidence, not the reference machine above.

| Measure | Result |
| --- | ---: |
| Build a 10,000-note index in memory | 476 ms |
| First search, 10,000 notes (index build included) | 110 ms |
| Cached search, 10,000 notes | 11 ms |
| Rare-term search, 10,000 notes | 9 ms |
| Title filter, 10,000 notes | 2 ms |
| Update one note, 10,000 notes | 1.4 ms |
| Build a 50,000-note index in memory | 739 ms |
| Exact 50,000-note title search | 370 ms |

The 10,000-note first-search budget is met. The index build is not a workspace
scan: the application's `workspace_scan` event includes filesystem traversal and
is the number to compare with that budget. Typing and scrolling still require
the profiler procedure below; no automated number is claimed for them.

### Recorded run (2026-12-18)

Nodus 0.4.5 on the same machine and configuration, release build:

| Measure | Result |
| --- | ---: |
| Build a 10,000-note index in memory | 359 ms |
| First search, 10,000 notes (index build included) | 24 ms |
| Cached search, 10,000 notes | 11.8 ms |
| Rare-term search, 10,000 notes | 6 ms |
| Title filter, 10,000 notes | 3.0 ms |
| Update one note, 10,000 notes | 0.18 ms |
| Build a 50,000-note index in memory | 679 ms |
| Exact 50,000-note title search | 35 ms |

The first search now shares source text and extracted tags with the workspace
index, and the 50,000-note title search sorts references instead of cloning
titles per comparison. Cached search and title filtering stayed in the same
range as the earlier run.

### Audit workflow measurements (2026-12-18)

`cargo test --locked --release --test audit_performance -- --ignored --nocapture
--test-threads=1` measures the snapshot pattern used by workspace search and
editing operations on a synthetic 1 MiB note. The 10,000-note fixture contains
8,035,780 source bytes. The issue 64 baseline used the same fixtures and release
profile on this machine. The updated run had a debug test build running
concurrently, so these are development comparisons.

| Core operation | Issue 64 baseline | Updated |
| --- | ---: | ---: |
| Fresh search snapshot, including disposal, median of 7 | 355–367 ms | 13.24 ms |
| Reused warm search, median of 7 | 16.2–16.4 ms | 13.96 ms |
| First query building the shared cache, one sample | 320–335 ms | 28.47 ms |
| Update with sole ownership, median of 7 | 2.3–2.4 ms | 0.065 ms |
| Update while a reader holds a snapshot, median of 7 | 55.5–56.3 ms | 59.42 ms |
| Move right at the middle of 1 MiB, worst of 11 | 24.3–25.4 ms | 0.026 ms |
| Move left at the middle, worst of 11 | 21.6–22.0 ms | 0.015 ms |
| Highlight the full note, median of 11 | 46.0–46.5 ms | 43.99 ms |
| Create buffer and replace 16,384 matches, median of 5 | 724–732 ms | 5.03 ms |

Search timings exclude debounce, scheduling and painting. Cursor timing excludes
text shaping and frame presentation. Replace All includes buffer creation and
disposal, with match ranges supplied. The current results leave highlighting
and updates with concurrent readers above a 16 ms interaction budget. Typing
frame times still require the profiler procedure below.

The repeat after lazy body folding and the four navigation features measured
12.36 ms for fresh warm-cache snapshots, 12.40 ms for repeated warm queries,
39.00 ms for the first shared-cache body query, 0.065 ms for a sole-owner
update and 60.19 ms for an update with a reader retained. The first body query
now includes folding the bodies; title/path-only queries leave those caches
uninitialized, as checked by a regression test. Full highlighting remained
45.61 ms and uncached word counting 4.72 ms. Replace All measured 4.51 ms;
middle-caret worst samples were 0.028 ms right and 0.014 ms left. Both audit
benchmarks and the 10,000/50,000-note search benchmarks passed. The separate
search run measured 37.67 ms for its first body query and 45.46 ms for its
first 50,000-note title filter. These measurements precede integration of the
incremental editor caches and recovery patches.

## Typing and scrolling

### Background storage smoke probe

`cargo run --locked --example background_io_probe` opens a native GPUI window
against disposable notes and a separate session file. It checks that the latest
of two overlapping note opens wins, switches repeatedly between loaded notes,
edits through the native input handler, waits for autosave and index publication,
and verifies durable note close and session flush on quit. It does not measure
presented frame times. Recovery and history still use the normal local-data
directory, keyed to the disposable workspace.

Ordinary autosave performs guarded storage writes and aggregate index updates
on the background executor. Completion acknowledges only the editor revision
that was saved; newer edits retain their recovery draft. Refresh waits for an
in-flight save and discards scans that overlap a save. Session writes share a
serialized worker with synchronous settings writes and coalesce waiting state
snapshots. Explicit close, quit, backup, update, and workspace-switch operations
remain durability barriers and can wait for storage. Session restoration still
constructs its reopened editors synchronously after the workspace scan.

There is no automated UI timing harness yet. A release check uses the reference
machine and the 1 MB note:

1. Build with `cargo build --release --bin nodus` and launch the binary.
2. Open the long note, place the caret mid-document and type continuously for
   30 seconds while recording with the platform profiler (Windows Performance
   Recorder, Instruments, or `perf`).
3. Scroll from the top to the bottom and back at a steady rate.
4. Report the 95th-percentile frame time, the worst frame, and the note size.

The code-review invariants are checked alongside the numbers: no filesystem or
network work on the UI thread, the first window before the workspace scan,
keystrokes that do not clone the whole note, and virtualised long lists.

### Incremental editor repeat

The subsequent release run measured 0.016 ms median for a local highlight
insertion plus undo in the 1 MiB fixture. Initial word counting took 5.701 ms;
cached word and Find snapshot reads rounded below 0.001 ms. Replace All took
5.882 ms. Fresh shared search snapshots took 12.714 ms and the cold body query
36.460 ms. Updates retaining a reader remained 57.073 ms.

The release native typing probe ran 30 seconds per mode, with 271 Source inputs
and 272 Live Preview inputs. Dispatch p95 was 0.297 ms and 0.328 ms. Both modes
remeasured one line per edit at p95. This covers dispatch and layout reuse;
frame presentation timing remains unmeasured.

### Reading viewport and quick switcher sample

Reading mode constructs variable-height rows for the viewport and overscan,
rather than eagerly constructing every loaded top-level block. A local Windows
GNU debug build (the development profile uses optimization level 1) constructed
14 rows for a loaded 4,005-block note in `reading_navigation_smoke`. A previous
run constructed 21 rows; the count depends on viewport/layout state. The old
renderer eagerly mapped all 4,005 blocks. These are element-construction counts,
not presented frame times or an overall app speedup. A single enormous code
block, paragraph, or table can still be expensive.

New sessions persist a block anchor and in-block offset, so restoring a distant
position does not require measuring its entire prefix. Legacy pixel-only
positions may measure the prefix once during migration. The command palette's
`Load more reading content` action keeps incremental loading keyboard-accessible
before the footer is mounted.

The switcher caches its bounded results by query and index revision; render,
hover, arrow navigation, and submit share them. Empty queries also include the
recent-note order in the cache key. One in-memory timing sample measured:

| Notes | Cold ranking | 200 cached reads (total) |
| --- | --- | --- |
| 10,000 | 14.474 ms | 14.7 microseconds |
| 50,000 | 68.717 ms | 13.8 microseconds |

These debug-profile samples exclude painting and input dispatch and do not
establish the release budget. Reproduce with:

```text
cargo test --locked --test switcher_bench -- --ignored --nocapture
cargo run --locked --example reading_navigation_smoke
cargo run --locked --example reading_state_smoke -- prepare
cargo run --locked --example reading_state_smoke -- restore
```

The native probes use disposable notes and separate session files. The new
probe checks keyboard incremental loading, bounded row construction, distant
jumps, width changes, recent-note Enter navigation, and persisted anchors.
Set `NODUS_CAPTURE=1` to hold the first frame for 30 seconds, open Tools, and
choose Browse tags using Home then Enter. Screenshots in
`docs/assets/reading-quiet.png` and `docs/assets/reading-tools.png` show the
synthetic fixture. They establish layout and access, not measured human task time.
