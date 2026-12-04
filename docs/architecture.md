# Nodus architecture

Nodus is a native Rust desktop application built on GPUI. It has two layers:

1. **A knowledge core** that knows nothing about pixels: workspace scanning,
   safe file operations, Markdown parsing and highlighting, WikiLink
   resolution, search indexing, graph construction, and persisted state. This
   layer is unit-tested with `cargo test`.
2. **A GPUI interface** that renders the core and translates input into
   commands. UI state (tabs, panel widths, overlays) is separate from domain
   state (notes, links, indexes).

## Layout

The UI currently lives under `src/app/`: `mod.rs` is the root view,
`state.rs` owns UI state, `theme.rs` and `assets.rs` provide design resources,
and sibling modules implement the editor, sidebar, search, tags, and shared
components. The diagram below describes the conceptual grouping; the UI
directories shown there have not yet been extracted.

```text
src/
├── main.rs            application bootstrap, fonts, keybindings
├── app.rs             root view, layout, commands, cross-panel wiring
├── theme.rs           design tokens
├── assets.rs          embedded fonts and icons
├── state/             UI-only state: tabs, overlays, toasts, navigation
├── ui/
│   ├── sidebar/       workspace switcher, file explorer, search panel
│   ├── editor/        tabs, source editor, reading view
│   ├── panels/        backlinks, note info, graph
│   └── components/    buttons, icons, prompts, empty states
├── workspace/         scanning, file tree, safe filesystem operations
├── notes/             note identity and the editable text buffer
├── markdown/          WikiLinks, syntax highlighting, reading-mode AST
├── backlinks/         link resolution and backlink index
├── search/            in-memory full-text and filename search
├── graph/             graph extraction and force-directed layout
└── persistence/       config, session, atomic JSON
```

## Data flow

- A workspace scan runs on a background executor and returns an immutable tree
  plus note metadata. The UI applies the result on the main thread.
- The link and search indexes are built from the scan in the background. Saving
  a note updates that note's entries incrementally.
- Each open note owns an `Editor` entity with its own buffer, undo history,
  cursor, scroll, and mode. Editors autosave atomically and emit events; the
  root view owns tabs, navigation, and panels.
- Reading mode uses the framework-independent `markdown/reading.rs` model,
  parsed with the installed pulldown-cmark version. `app/reading.rs` renders
  styled text, lists, tables, code, quotes, local images, and Markdown links.
  The editor caches the parsed document and invalidates it after mutations or
  reloads. The 500-source-line preview limit leaves the full source untouched.
- The source editor registers its GPUI input handler during painting, like the
  reusable text field. Pointer hit testing subtracts the editor's viewport
  origin before mapping a click to a line and byte offset.
- Live Preview uses pure per-line projections in `markdown/live_preview.rs`.
  Source/display byte maps keep caret, selection, pointer, and input geometry
  aligned without modifying the buffer. Active and selected lines retain source.
  Its workspace preference uses a backward-compatible session field.
- Callouts are structured reading-model blocks with original task offsets.
  Fold state lives in the root view and survives task edits within that revision.
- `app/math.rs` typesets formulas through the pinned `latex-rust` dependency on
  the background executor. Theme-aware PNG results share a bounded application
  cache, with two concurrent jobs, parser and image limits, and explicit errors.
  Reading mode caps expressions per document to prevent cache churn.
- The graph is a snapshot of resolved WikiLinks. A deterministic force layout
  positions up to 220 visible notes, and a GPUI canvas draws the link lines.
- Search and tags are derived from the same workspace scan as backlinks; note
  saves replace the affected index entries.
- Edited notes autosave after a short pause through one guarded write path.
  Before atomically replacing a changed Markdown file, Nodus stores its
  previous contents in the OS local-data directory and then updates the index.
- Workspace Health and project views are read-only projections over Markdown and
  the link index. The frontmatter reader accepts a small scalar and list
  subset and leaves source files untouched.
- Data-only Markdown templates load from the OS config directory. Nodus does
  not execute extension code.
- Developer Workspace is another derived projection. It scans
  `[[code:path#Lx-Ly]]` references into a typed, repository-relative index and
  reads a Git status snapshot in the background. Code references are excluded
  from the WikiLink index, so note health stays about note links.

## Recovery and external sync

- Recovery snapshots live under `Nodus/history/` in the OS local-data
  directory, outside the workspace. Restore checks that the note still matches
  the preview, snapshots the replaced text, and writes the selected version
  atomically.
- Template manifests live under `Nodus/extensions/` in the OS config
  directory. Their paths must resolve to Markdown files inside the extension
  folder.
- Quick Capture creates Markdown files under the workspace's `Inbox/` folder.
- Code Capture reads a validated, one-based line range inside the detected Git
  root and writes a new Markdown note under `Code Captures/`. Canonical-path
  checks reject traversal, `.git`, and symlink escapes before source is read.
- Git Workspace Sync runs `git pull --rebase` and `git push` for a Git-backed
  workspace using the user's existing Git credentials. It requires a clean,
  committed worktree and does not stage or commit user files. External changes
  reload clean editor tabs and prompt before replacing dirty text.

## Platform notes

- **Windows / MinGW**: GPUI's `windows-manifest` feature invokes `windres`,
  which fails when the user profile path contains spaces. Nodus disables GPUI's
  default features on Windows and embeds `resources/nodus.manifest.xml`
  directly in `build.rs` (providing both PerMonitorV2 DPI metadata and
  ComCtl32 v6, required for `TaskDialogIndirect` in `comctl32.dll`). Debug
  builds need no Windows SDK. Release builds require `fxc.exe` for GPUI's HLSL
  shaders (Windows SDK); this is documented rather than silently assumed.
- **Linux**: GPUI needs its `font-kit`, `x11`, and `wayland` features; they are
  enabled in `Cargo.toml` for Linux targets.
- **macOS**: GPUI uses Metal and its build script invokes `xcrun metal`, so
  Xcode or the Xcode Command Line Tools are required. `installer/macos/` builds
  a `Nodus.app` bundle with an `Info.plist` and `.icns` icon, then creates DMG
  and ZIP archives. The release workflow builds a universal `arm64`/`x86_64`
  binary, signs it with a Developer ID Application certificate, and notarizes
  it when credentials are configured. The macOS 11+ bundle identifier is
  `app.nodus.Nodus`; see `docs/macos.md`.

## Non-goals for v1

Block WYSIWYG editing, executable plugins, hosted sync, a native mobile
app, and a persistent database index. See `docs/adr/` for the decisions behind
those boundaries.

## Resume context

Resume takes an immutable snapshot of shared indexed source text and copies only
unsaved editor buffers. A background task resolves links from that same snapshot
and projects decisions, questions, and next steps from up to 12 working and six
connected notes. The extractor merges excluded Markdown ranges and walks them
with a cursor, retaining at most eight evidence entries per section. Completed
task exclusions cover the entire Markdown list item. Request identity, workspace
identity, index revision, and editor revisions guard result application; a changed
snapshot offers a refresh, while a dismissed or replaced dialog ignores results.
