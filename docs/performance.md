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

## Typing and scrolling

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