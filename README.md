# Nodus

**Your knowledge, interconnected.**

Nodus is a native, local-first knowledge management application for Markdown.
It is built with Rust and [GPUI](https://gpui.rs), the GPU-accelerated UI
framework that powers Zed. There is no Electron, no web view, and no database
between you and your notes: a workspace is just a folder of Markdown files.

## First launch

Choose an existing Workspace or create one. Before opening an existing folder,
Nodus shows its path and the number of Markdown notes it found. To create a
Workspace, choose a parent folder and name. Nodus shows the full path before it
creates the folder and an editable `Welcome.md` note. Opening an existing
Workspace leaves its files unchanged.

## Status

Nodus is under active development. The local-first core includes a Markdown
workspace, note editor, WikiLinks, full-text search, tags, backlinks, a local
and global link graph, quick switching, daily notes, and image previews for
Markdown embeds. Attachments remain ordinary files in the workspace and can be
opened from the file explorer. Obsidian Canvas, community plugins, and online
sync or publishing are outside this local-core phase.

## Keyboard shortcuts

- `Ctrl/Cmd+P`: quick switcher (search or create a note)
- `Ctrl/Cmd+Shift+P`: command palette
- `Ctrl/Cmd+Shift+F`: workspace search
- `Ctrl/Cmd+D`: open today's daily note
- `Ctrl/Cmd+G`: open or close the graph view
- `Ctrl/Cmd+Shift+B`: show or hide backlinks

## Stack

- Rust 2024 edition
- GPUI 0.2.x
- Markdown files on disk as the source of truth
- An in-memory index for links and full-text search

## Build

Windows (MinGW toolchain, which is what this repository is developed against):

```powershell
rustup default stable-x86_64-pc-windows-gnu
cargo run
```

Linux and macOS are supported by the codebase; see `docs/architecture.md` for
platform notes.

## Design principles

1. **Your files are the database.** No proprietary format, no lock-in.
2. **Never lose a note.** Autosave, atomic writes, conflict banners, and
   recycle-bin deletion.
3. **Native speed.** The UI thread never scans a vault or reads a file tree.
4. **Quiet interface.** Near-black surfaces, warm type, one accent, no clutter.

## License

MIT. Bundled fonts are licensed under the SIL Open Font License; see
`assets/fonts/`.
