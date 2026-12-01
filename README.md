# Nodus

**Your knowledge, interconnected.**

Nodus is a native, local-first knowledge management application for Markdown.
It is built with Rust and [GPUI](https://gpui.rs), the GPU-accelerated UI
framework that powers Zed. There is no Electron, no web view, and no database
between you and your notes: a workspace is just a folder of Markdown files.

## Download

[Download Nodus for Windows, macOS, or Linux](https://nodus-pi-sand.vercel.app/download). The Linux archive requires x86-64 and glibc 2.44 or newer. Extract it and run `./nodus` inside the Nodus folder.

Windows 10 and 11 users can download the latest installer from
[GitHub Releases](https://github.com/ANSHSINGH050404/Nodus/releases/latest).
The installer runs per-user, does not require administrator rights, and can be
removed from **Settings → Apps**.

macOS 11 and newer users can download the universal DMG or ZIP from the same
releases page. The app is signed and notarized when the corresponding
credentials are configured. Release builds publish a SHA256 checksum next to
every archive so you can verify the download.

Until code-signing credentials are configured, Windows SmartScreen may ask you
to confirm the publisher before running the installer, and macOS Gatekeeper may
require right-click **Open**.

## Code signing policy

Windows builds are Authenticode-signed and macOS builds use Developer ID
signing plus Apple notarization when credentials are configured. See
[docs/code-signing.md](docs/code-signing.md) for the signing policy and
[docs/macos.md](docs/macos.md) for macOS certificate, notarization, and
verification steps.

## First launch

Choose an existing Workspace or create one. Before opening an existing folder,
Nodus shows its path and the number of Markdown notes it found. To create a
Workspace, choose a parent folder and name. Nodus shows the full path before it
creates the folder and an editable `Welcome.md` note. Opening an existing
Workspace leaves its files unchanged.

## Status

Nodus is under active development. The local-first core includes a Markdown
workspace, note editor, WikiLinks, full-text search, tags, backlinks, a local
and global link graph, quick switching, daily notes, image previews for
Markdown embeds, multiple color themes, split panes, and a command palette.
It also includes local recovery history, vault health checks, a frontmatter
project board, quick capture, Git remote sync, and Markdown template
extensions. Developer Workspace connects Markdown notes to local Git source
files. Attachments remain ordinary files in the workspace and can be opened
from the file explorer. Nodus does not provide a hosted sync service, a native
mobile app, or an executable plugin runtime. Mobile Git clients can commit
vault changes for desktop sync.

## Capture, recovery, and project views

- `Ctrl/Cmd+Shift+C` opens Quick Capture and creates a Markdown note in `Inbox`.
- `Ctrl/Cmd+S` saves the current note. Edited notes also autosave after typing
  pauses. Nodus preserves the previous version before replacing a file.
- Choose **Sync Git Workspace** from the command palette to run `git pull --rebase`
  followed by `git push` for the open workspace. It uses the remote and
  credentials already configured in Git. Commit local changes first; the
  command does not stage or commit files for you.
- Open the command palette with `Ctrl/Cmd+Shift+P` to check Workspace Health, open
  the Project Board, view the active note's history, or create from a template.
- Workspace Health lists orphan notes, unresolved WikiLinks, and missing local
  image or file embeds. Selecting a finding opens its source note.
- The Project Board groups notes by the `status` frontmatter property. It reads
  a safe subset of top-level scalar and list properties and does not modify
  Markdown files.

### Developer Workspace

Choose **Open Developer Workspace** in the command palette to see the current
Git branch, revision, changed files, and the notes that mention each source
file. Link a note to a repository line range with this syntax:

```markdown
[[code:src/app/mod.rs#L12-L28]]
```

Code references are separate from WikiLinks, so they do not appear as missing
notes in Workspace Health. Choose **Capture Code Range**, enter a repository path
and one-based line range such as `src/app/mod.rs#L12-L28`, and Nodus creates a
Markdown note under `Code Captures` with the reference and local source text.
The feature reads Git and source files only. It does not commit, stage, edit,
or run repository code.

### Markdown template extensions

Nodus loads data-only Markdown templates from the OS config directory at
`Nodus/extensions/<extension-id>/`. Each extension folder contains a
`nodus-extension.json` manifest and the Markdown files it names. Templates do
not execute code.

```json
{
  "id": "starter-notes",
  "name": "Starter Notes",
  "templates": [
    { "name": "Project", "path": "project.md" }
  ]
}
```

The extension loader rejects path traversal, files outside the extension
folder, non-Markdown templates, invalid names, and duplicate template names.

## Keyboard shortcuts

- `Ctrl/Cmd+P`: quick switcher (search or create a note)
- `Ctrl/Cmd+Shift+P`: command palette
- `Ctrl/Cmd+Shift+F`: workspace search
- `Ctrl/Cmd+D`: open today's daily note
- `Ctrl/Cmd+G`: open or close the graph view
- `Ctrl/Cmd+Shift+B`: show or hide backlinks
- `Ctrl/Cmd+T`: cycle through color themes
- `Ctrl/Cmd+\`: split editor vertically
- `Ctrl/Cmd+-`: split editor horizontally
- `Ctrl/Cmd+Shift+U`: remove split
- `Ctrl/Cmd+1`: focus primary pane
- `Ctrl/Cmd+2`: focus secondary pane

## Color themes

Nodus ships with several themes you can cycle through with `Ctrl/Cmd+T`:

- **Dark** — neutral graphite with violet accent (default)
- **Nord** — arctic blue-grey
- **Dracula** — dark purple/pink
- **Catppuccin Mocha** — warm brown/mauve
- **One Dark** — Atom-style dark

The theme toggle button (palette icon) sits in the header next to the graph view button.

## Split panes

Open a note in two panes side-by-side (vertical split) or stacked (horizontal split):

- `Ctrl/Cmd+\` — split vertically
- `Ctrl/Cmd+-` — split horizontally
- `Ctrl/Cmd+Shift+U` — remove split
- `Ctrl/Cmd+1` / `Ctrl/Cmd+2` — focus primary or secondary pane

## Drag and drop

Drag Markdown files (`.md`, `.markdown`, `.mdown`, `.mkd`) from your file
explorer onto the Nodus window. Nodus creates a note for each dropped file in
the open workspace. Non-Markdown files are skipped. After the drop, Nodus shows
a toast with how many notes were imported and refreshes the workspace index.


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

macOS (Xcode or the Xcode Command Line Tools, macOS 11+):

```bash
xcode-select --install
cargo run
```

To build a `Nodus.app` bundle, DMG, and ZIP, see [docs/macos.md](docs/macos.md).
The macOS packaging script signs and notarizes when the Developer ID
credentials are configured.

Linux is supported by the codebase and CI; see `docs/architecture.md` for the
system dependencies and platform notes.

## Design principles

1. **Your files are the database.** No proprietary format, no lock-in.
2. **Never lose a note.** Autosave, atomic writes, conflict banners, and
   recycle-bin deletion.
3. **Native speed.** The UI thread never scans a vault or reads a file tree.
4. **Quiet interface.** Near-black surfaces, warm type, one accent, no clutter.

## License

MIT. Bundled fonts are licensed under the SIL Open Font License; see
`assets/fonts/`.
