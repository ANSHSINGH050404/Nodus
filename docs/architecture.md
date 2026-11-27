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
- Reading mode parses Markdown into a block AST and renders it with native
  GPUI elements. WikiLinks and checkboxes are interactive.
- The graph is a snapshot of resolved links; layout runs off the UI thread and
  is painted by a custom canvas element.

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
- **macOS**: GPUI uses Metal and its build script requires Xcode command line
  tools.

## Non-goals for v1

Live-preview/WYSIWYG editing, plugins, sync, mobile, and a persistent database
index. See `docs/adr/` for the decisions behind those boundaries.
