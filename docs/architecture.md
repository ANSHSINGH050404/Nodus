# Nodus architecture

Nodus is a native Rust desktop application built on GPUI. It has two layers:

1. **A knowledge core** that knows nothing about pixels: workspace scanning,
   safe file operations, Markdown parsing and highlighting, WikiLink
   resolution, search indexing, graph construction, and persisted state. This
   layer is unit-tested with `cargo test`.
2. **A GPUI interface** that renders the core and translates input into
   commands. UI state (tabs, panel widths, overlays) is separate from domain
   state (notes, links, indexes).

## System map

![Nodus architecture: a GPUI shell over a UI-independent knowledge core, with a plain workspace folder as the source of truth](assets/architecture.png)

The poster is rendered from [`assets/architecture.html`](assets/architecture.html);
open it at 1200 px wide and capture at 2× to update the PNG. Solid edges are
in-process calls; dashed edges are derived or background work, and dark cards
are on disk. The workspace folder is the source of truth, and everything Nodus
remembers lives in the OS config and local-data directories, never inside the
workspace.

## Layout

The UI lives under `src/app/`: `mod.rs` is the root view, `state.rs` owns UI
state, `theme.rs` and `assets.rs` provide design resources, and sibling modules
implement the editor, sidebar, search, tags, and shared components. The tree
below lists the main modules.

```text
src/
├── main.rs            application bootstrap, fonts, keybindings
├── app/               GPUI shell
│   ├── mod.rs         root view, layout, commands, cross-panel wiring
│   ├── state.rs       UI-only state: tabs, overlays, toasts, navigation
│   ├── editor.rs      source editor, Live Preview, find highlights
│   ├── reading.rs     reading-mode renderer
│   ├── find_view.rs   in-note Find and Replace modal
│   ├── command_palette.rs  searchable keyboard command list
│   ├── quick_switcher.rs   fuzzy note switcher
│   ├── settings_view.rs    theme and typography settings
│   ├── theme.rs       design tokens, palettes, system appearance
│   ├── assets.rs      embedded fonts and icons
│   ├── sidebar.rs     workspace switcher, file explorer, search, tags
│   ├── components.rs  buttons, icons, prompts, empty states
│   └── ...            backlinks, graph, history, recovery, daily views
├── workspace/         scanning, file tree, safe filesystem operations
├── notes/             note identity and the editable text buffer
├── markdown/          WikiLinks, syntax highlighting, reading-mode AST
├── backlinks/         link resolution and backlink index
├── search/            full-text search and in-note literal find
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
- Find and Replace share the literal matcher in `search/find.rs`. The editor
  keeps sorted UTF-8-safe match ranges for highlighting and selection, so the
  matcher stays UI-free and unit-tested. Reading-view find runs the same matcher
  over flattened visible block text from `markdown/reading.rs`; the renderer
  splits `TextRun`s for match highlights, and Replace is disabled in reading.
- Session state stores per-note cursor, source scroll, and reading scroll
  offsets. Closing the window captures live positions before writing
  `state.json`; launch restores them after reopening tabs. Split panes keep
  per-pane tab lists over the shared open-note buffer pool, so moving a tab
  between panes preserves edits, selection, and undo history.
- Reading mode uses the framework-independent `markdown/reading.rs` model,
  parsed with the installed pulldown-cmark version. `app/reading.rs` renders
  styled text, lists, aligned tables, code, quotes, local images, and Markdown
  links. Parsing is chunked at 500-source-line boundaries; `parse_from` keeps
  byte offsets absolute and prepends a synthetic fence when a chunk starts
  inside fenced code, while Load more appends chunks in place. Table alignment
  from the delimiter row is carried on each table block. The editor caches the
  parsed document and invalidates it after mutations or reloads; the full source
  is never rewritten by reading or chunking.
- The source editor registers its GPUI input handler during painting, like the
  reusable text field. Pointer hit testing subtracts the editor's viewport
  origin before mapping a click to a line and byte offset.
- Live Preview uses pure per-line projections in `markdown/live_preview.rs`.
  Source/display byte maps keep caret, selection, pointer, and input geometry
  aligned without modifying the buffer. Active and selected lines retain source.
  Its workspace preference uses a backward-compatible session field.
- Reading mode uses GPUI's variable-height list to construct viewport rows.
  `app/reading_scroll.rs` retains measured geometry and block anchors across
  Load more, heading/Find jumps, font changes, and width changes. New session
  positions include an optional block/in-block anchor; older pixel positions
  remain readable. Frame closures retain weak parsed-document references so
  appending a chunk does not force a full AST copy.
- The quick switcher's bounded ranking lives in `navigation/switcher.rs`.
  Results are shared across rendering, pointer selection, arrow movement, and
  submission until the query or corpus revision changes. Empty queries prefer
  recent notes, with the previous note ahead of the active note. A workspace's
  bounded recent-note list is stored in its session outside the workspace.
- Callouts are structured reading-model blocks with original task offsets.
  Fold state lives in the root view and survives task edits within that revision.
- Reading-mode note embeds resolve through the runtime link index and a bounded
  ancestor stack (8 levels). Embedded tasks stay read-only, and links and images
  resolve relative to the embedded note. Cycles, depth limits, missing notes or
  headings, and duplicate titles return readable fallback text in the model.
- The link index resolves exact workspace paths, then paths without extensions,
  then case-insensitive titles, then simple frontmatter aliases from the
  supported property subset. Ambiguous lookups stay ambiguous for the chooser;
  unrelated property edits preserve alias source bytes verbatim.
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

### Save path

```mermaid
sequenceDiagram
    autonumber
    participant E as NoteEditor
    participant R as NodusRoot
    participant W as Workspace
    participant H as History
    participant I as NoteIndex

    E->>R: Edited
    R->>R: journal draft, debounce 600 ms
    R->>W: read current note
    alt revision differs
        R-->>E: external-conflict modal
    else revision matches
        opt disk text differs
            R->>H: capture_before_write(previous text)
            R->>W: atomic_write_if_unchanged(text, revision)
            W->>W: stage temp file, recheck revision, replace
        end
        R->>I: update(note, text)
        R->>E: mark_saved
    end
```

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
  it with credentials required for tagged releases. The macOS 11+ bundle identifier is
  `app.nodus.Nodus`; see `docs/macos.md`.

## Non-goals for v1

Block WYSIWYG editing, executable plugins, hosted sync, a native mobile
app, and a persistent database index. See `docs/adr/` for the decisions behind
those boundaries.
