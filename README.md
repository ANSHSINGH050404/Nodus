# Nodus

**Your knowledge, interconnected.**

Nodus is a native, local-first knowledge management application for Markdown.
It is built with Rust and [GPUI](https://gpui.rs), the GPU-accelerated UI
framework that powers Zed. There is no Electron, no web view, and no database
between you and your notes: a workspace is just a folder of Markdown files.

![Nodus graph view: notes connected by WikiLinks, with the file explorer alongside](docs/assets/nodus-graph.png)

## Download

[Download Nodus for Windows, macOS, or Linux](https://nodus-pi-sand.vercel.app/download). Linux x86-64 builds are packaged on Ubuntu 22.04 and require glibc 2.35 or newer. Extract the archive and run `./nodus` inside the Nodus folder.

Windows 10 and 11 users can download the latest installer from
[GitHub Releases](https://github.com/ANSHSINGH050404/Nodus/releases/latest).
The installer runs per-user, does not require administrator rights, and can be
removed from **Settings → Apps**.

macOS 11 and newer users can download the universal DMG or ZIP from the
[0.4.14 release](https://github.com/ANSHSINGH050404/Nodus/releases/tag/v0.4.14). The app is ad-hoc signed without Apple notarization and may be blocked on first launch. See the website installation guide before installing.
Previously published builds may be unsigned. Release builds publish a SHA256 checksum next to
every archive so you can verify the download.

Check the publisher of the package you downloaded. Previously published unsigned
packages may trigger Windows SmartScreen or macOS Gatekeeper warnings. A valid
signature does not guarantee that SmartScreen immediately trusts a new publisher.

## Code signing policy

The normal Windows 0.4.14 release is unsigned, published with maintainer approval
from the tested CI installer. Windows may show a SmartScreen warning.
Future Windows release tags require Authenticode signatures unless explicitly approved; macOS uses Developer ID
signing plus Apple notarization. New tagged releases fail if required credentials
or signature checks are missing. See
[RELEASING.md](RELEASING.md) for signing setup, packaging, and publication.

## First launch

Choose an existing Workspace or create one. Before opening an existing folder,
Nodus shows its path and the number of Markdown notes it found. To create a
Workspace, choose a parent folder and name. Nodus shows the full path before it
creates the folder and an editable `Welcome.md` note. Opening an existing
Workspace leaves its files unchanged.

Report problems through [GitHub Issues](https://github.com/ANSHSINGH050404/Nodus/issues/new/choose).
Use [private security reporting](SECURITY.md) for vulnerabilities. Recovery
copies, history, backups, and session state stay on your device and are not
encrypted by Nodus. Review diagnostics before sharing them in a public issue.

Nodus refuses new note and folder destinations excluded from workspace scans.
These include names beginning with a dot and build folders such as `target`
and `node_modules`. To recover visibility of a note created there by an older
version, show hidden files in your operating system's file explorer, move the
note to a visible workspace folder and remove the leading dot from its name.
Refresh the workspace in Nodus, then create and verify a new backup. Existing
hidden files remain on disk.

## Launch hardening in this checkout

These changes are included in the published Windows and Linux 0.2.6 and later releases.
See [release preparation](RELEASING.md) for checks and signing setup requirements.

Quick Switcher supports pointer selection, arrow keys, and workspace-relative
paths. Only one Nodus process under the same OS user can hold a workspace for editing. Content hashes
detect external changes even when a file's timestamp is unchanged. External
editors and sync tools do not participate in the Nodus lock.

Open **Workspace Backups** in the command palette, then choose **Create backup**
or **Verify and restore a backup**. Choose a destination outside the workspace for a backup. Snapshots
include saved notes, attachments, and empty folders, with a checksum for each
file. They exclude hidden application data, Git metadata, `node_modules`, and
`target`, and reject symbolic links and non-portable paths.
Restoring verifies the snapshot and creates a separate `Nodus-Recovered-*`
folder. Open that folder and review its files before replacing any working
workspace. Backups are unencrypted. Store a copy on another disk or device to
protect against drive loss.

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

## Workspace redesign in 0.4.14

Version 0.4.14 refreshes the workspace, branding, and website. New profiles use
charcoal-green and warm-paper surfaces with Mint and Forest accents, a
connected-node N mark, and bundled Lora display headings alongside Inter
interface text. Classic and imported themes retain their existing palettes.

- The sidebar shows the workspace identity, Search notes, and New note. Settings
  scrolls in a single column with section navigation on wide windows and a
  compact layout on smaller ones.
- Reading mode adds a note-context panel with a clickable outline and backlinks,
  controlled by the existing backlinks shortcut. Narrow windows retain the
  discovery strip, and focus mode restores the prior layout.
- The website uses a light design with expandable workspace, link, search, and
  graph previews. Download and help routes remain available.

## Capture, recovery, and project views

### Writing improvements in 0.4.13

Version 0.4.13 combines the 0.4.11–0.4.13 writing milestones. Published downloads
use the verified packages listed on the website.

Type `[[` in Source or Live Preview to complete note names and paths. Add `#`
to choose a heading. Use Up/Down and Enter or Tab to insert a suggestion, or
Escape to dismiss. Duplicate titles show their paths. A create action makes a
new note, including in an existing workspace folder, and inserts its WikiLink.

Select text and choose **Extract selection into note** from the command palette,
editor menu or selection toolbar. The extracted note stays in the same folder.
Undo restores the selected text and keeps the new note. Ctrl/Cmd+K opens a
Markdown link dialog. Shift+F10 opens the editor menu.

Paste a screenshot or drop image files into an editable note. **Attach image**
in the command palette opens a file picker. Nodus saves images up to 32 MiB each
in `Attachments`, preserves existing files and inserts relative Markdown embeds.
If the note or selection changes during import, the images remain available in
`Attachments` and the note is left intact.

On an otherwise empty source line, type `/` to choose a Markdown structure or
insert a local template. Indentation and line endings are preserved. Templates
can also be inserted with **Insert template into note** in the command palette.

Double-click selects a word, triple-click selects a line, and Shift plus movement
keys extends the selection. Ctrl/Cmd+Shift+T reopens a closed tab with its mode
and position. Double-click a Reading block to edit that part of the source.

### Existing capture and recovery workflows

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

### Built-in plugins

Open **Plugins** from the sidebar or **Plugin marketplace** from the command palette.
Choose **View details**, install on this device, then choose **Enable here**
and review workspace access. Each workspace starts with all plugins disabled.
Use **Installed** to disable a plugin here or uninstall it across workspaces.
The six bundled plugins work offline. Nodus does not load third-party code.

- **Word Count** shows statistics for the active note or selection.
- **Writing Prompt** offers a new idea with **Next idea**.
- **Calendar** opens or creates a daily note using your Daily Notes settings.
- **Tasks** filters Markdown checkboxes and jumps to their source.
- **Kanban** displays headings as columns. Move simple bullets between them.
- **Advanced Templates** previews substitutions for a selection or sample.

For Tasks, Kanban and Advanced Templates, choose **Enable edits here** to
change the active note. Changes use normal undo, recovery and autosave.
Editing tools support editable notes up to 80 KiB outside split mode. Word Count
also reads notes in reading mode and the focused pane in split mode. Word Count
and Writing Prompt offer display options in their plugin details: character counts
and a rotation of three or six prompts.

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

The Files sidebar filter searches the complete workspace tree, including
collapsed folders. Matching files retain their parent paths, and matching
folders reveal their contents. Clear the filter to return to your previous
folder expansion.

### Workspace search

Open workspace search with `Ctrl/Cmd+Shift+F`. All terms must match, and
title matches rank ahead of body matches. Narrow a query with:

- `"release plan"` to match an adjacent phrase.
- `title:meeting` to match a note title.
- `file:meeting.md` to match only the filename, including its extension.
- `content:meeting` to match only the note body; `-file:` and `-content:` exclude matches in those fields.
- `path:projects/` to search within matching workspace-relative paths.
- `-draft` or `-"needs review"` to exclude text in titles or bodies.

Combine these, for example `release path:projects/ title:plan -draft`.
Use `(design OR research) tag:work -draft` for alternatives. Adjacent terms and
filters bind more tightly than uppercase `OR`; parentheses group alternatives.
Quote an operator or parentheses to search literally: `"OR"`, `"(draft)"`.
An unfinished group remains searchable while typing. Boolean queries are
limited to 512 tokens and 64 nested groups. Saved searches use the same syntax.
Filters are case insensitive. Quote values containing spaces, such as
`path:"Project Notes/"`. Path and title filters also work without body terms.
Use Up/Down and Enter to open a result, or click a result. Body matches open
in source mode with the first matching term selected and scrolled into view.
Navigation uses current editor text, including unsaved edits. Filter-only and
title-only matches preserve the note's mode. Each result shows
its relative path to distinguish notes with the same title. Results are
shown in ranked pages of 50. Choose **Load more results** to continue through
all matches. The sidebar uses pages of 100. Changing the query or refreshing
the search index starts again from the first page.

Choose **Note heading outline** in the command palette to search headings in
the active note. Up/Down and Enter move to a section while preserving Source,
Live Preview or Reading mode. The current section is marked. **Copy link**
copies a Markdown fragment link for use within that note. Repeated heading
names receive distinct fragments. Back and Forward restore the position from
before and after a heading jump, including headings beyond the first preview
chunk.

- `Ctrl/Cmd+P`: quick switcher (search or create a note)
- `Ctrl/Cmd+Shift+P`: command palette
- `Ctrl/Cmd+F`: find in the active note or Reading view
- `Ctrl/Cmd+H`: find and replace in the active note (on macOS, `Cmd+Option+F`); Replace is unavailable in Reading view
- `Ctrl/Cmd+Shift+F`: workspace search
- `Ctrl/Cmd+D`: open today's daily note
- `Ctrl/Cmd+G`: open or close the graph view (on macOS, `Cmd+Option+G`)
- `Ctrl/Cmd+Shift+B`: show or hide the sidebar
- `Ctrl/Cmd+Shift+L`: show or hide the backlinks strip
- `Ctrl/Cmd+Shift+D`: focus mode
- `Ctrl/Cmd+T`: cycle through color themes (on macOS, `Cmd+Option+T`)
- `Ctrl/Cmd+\`: split editor vertically
- `Ctrl/Cmd+-`: split editor horizontally
- `Ctrl/Cmd+Shift+U`: remove split
- `Ctrl/Cmd+1`: focus primary pane
- `Ctrl/Cmd+2`: focus secondary pane
- `Alt+←` / `Alt+→`: previous or next note (macOS: `Cmd+Option+←` / `→`)

## Reading view

Use the **Reading** / **Source** button to switch modes. Reading view parses
paragraphs, headings, nested emphasis, inline code, strikethrough, ordered and
unordered lists, task lists, quotes, fenced and indented code, and tables.
Complete initial frontmatter is hidden. Raw HTML is displayed as literal text.

Markdown links open local workspace notes and images, or HTTP/HTTPS/mail links.
Local paths support percent-encoded spaces and Unicode. Heading fragments jump
to matching top-level headings within the rendered preview. WikiLinks such as
`[[Project]]`, `[[Project|Label]]`, and `[[Project#Summary]]` open notes through
the workspace index. Duplicate names show a path chooser; missing notes show
feedback. WikiLinks also resolve unique aliases from simple frontmatter `aliases`
(or legacy `alias`) text and list values; ambiguous aliases use the same path
chooser.

Click a task checkbox in reading view to update its Markdown marker. Changes
use the editor's undo history and autosave, preserving the rest of the file.
After clicking a checkbox, `Ctrl/Cmd+Z` undoes the change and
`Ctrl/Cmd+Shift+Z` redoes it. Standalone WikiLink image embeds and local Markdown
images are also supported.

`![[Note]]` and `![[Note#Heading]]` render read-only note embeds in Reading view
with an **Open note** action. Nested embeds are limited to 8 levels, and cycles,
missing notes, duplicate titles, and missing headings show fallback messages.
Links and images inside an embed resolve relative to the embedded note, embedded
frontmatter is hidden, and embedded task checkboxes are display-only.

Parsed documents are cached until the editor changes or reloads. The initial
preview renders the first 500 source lines; **Load more** appends the next
500-line chunk without losing your place, and task markers keep pointing at
their original source bytes. Source editing preserves the full Markdown file.
Table column alignment (`:---`, `:---:`, `---:`) is carried from the Markdown
delimiter row to headers and body cells. Each note keeps its own Reading scroll
position across tab switches and restarts.

Press `Ctrl/Cmd+F` in Reading view to highlight matches in visible text,
including headings, styled text, code, and Unicode text, and use Enter or the
Next/Previous buttons to move through them. Escape closes the panel and
restores focus; Replace stays unavailable and never modifies the note.

## Live Preview, callouts, and math

Click **Live Preview** or press `Ctrl/Cmd+Shift+E` to edit with inactive inline
Markdown delimiters hidden. The cursor line and selected lines reveal their
source. Click **Source** to show all syntax. The preference is saved per workspace;
switching modes does not rewrite notes. This is a fixed-line inline preview,
not a block WYSIWYG editor.

Reading mode renders Obsidian-style `> [!warning] Title` callouts, including
nested callouts and custom types. Add `+` or `-` after the marker to make a
callout foldable, initially expanded or collapsed. Task checkboxes inside
callouts use the same undo and autosave pipeline as other tasks.

Use `$x^2$` for inline math and `$$` blocks for display math in Reading mode.
Typesetting runs locally in background tasks, without a browser or server.
Unsupported commands show an error with their source. Rendering is bounded to
64 expressions per preview, 4,096 source bytes per expression, and a limited
image budget. Callout widgets and typeset math appear in Reading mode; Live
Preview keeps their source editable.

## Color themes

Open **Settings → Appearance → Theme** to search 48 built-in Rune themes: the 47
[imported OpenCode themes](https://github.com/anomalyco/opencode-rune/tree/ff194298891b4ece852afba504eb5726ad48d4bc/apps/desktop/assets)
plus the branded **Nodus** theme, and seven **Classic** themes. Hover or use the arrow keys to preview a theme.
Click or press Enter to save it, or press Escape to cancel. `Ctrl/Cmd+T`
cycles through the themes (on macOS, `Cmd+Option+T`).

New profiles start with **Nodus**, our branded theme, and the **Dark** color
scheme. It uses charcoal-green surfaces with a Mint accent in dark and a
Forest accent in light. Choose **System** to follow your desktop or **Light** to
keep a light appearance.
Classic themes keep their original colors and fixed appearance. Nodus remembers
your scheme when you switch back to Rune. **Increase contrast** applies to both
collections and starts off.

Nodus bundles [Inter and OpenMono](https://github.com/anomalyco/opencode-rune/tree/ff194298891b4ece852afba504eb5726ad48d4bc/apps/desktop/assets/fonts)
for offline use. Inter is used for the interface and Markdown prose. OpenMono
is used for source mode and code. The default reading column is 696 px wide,
with 14 px prose and 13 px code. Adjust font size, line height, and width in
**Settings**. **Reset typography** restores these defaults while keeping your
chosen colors.

The graph lays out linked notes with a settling animation and stops repainting
when it is still. Click a note to trace its links, drag a note to arrange the
graph, or drag empty space to pan. Scroll to zoom around the pointer; use **Fit**
to frame the current graph. Double-click a note or select it and press Enter to
open it. Arrow keys move the selection and Escape clears it.

## Split panes

Open two note tabs, then split the editor to see them side by side or stacked.
When space is tight, side-by-side panes stack automatically and return to their
original layout when the window widens. Each pane has its own tab strip and
active tab; tabs share one buffer per note, so moving or switching a tab keeps
unsaved edits, selections, and undo history. Each note keeps its own reading
position. Click a pane to focus it, and opening a note adds or selects it in the
focused pane. Closing the last tab in a pane collapses the split.

Drag the divider to resize panes, or focus it with Tab and use the arrow keys.
Press Home or double-click the divider to restore equal sizes. Moving the active
tab to the other pane is available from each pane's tab strip and the command
palette.

The workspace session keeps each pane's tabs, order and active tab, along with
the split direction, divider position and focused pane. Restoring a session
reopens image tabs as well as notes and drops entries that could not be loaded.

- `Ctrl/Cmd+\` — split vertically
- `Ctrl/Cmd+-` — split horizontally
- `Ctrl/Cmd+Shift+U` — remove split
- `Ctrl/Cmd+1` / `Ctrl/Cmd+2` — focus primary or secondary pane
- `Ctrl+Shift+Tab` / `Ctrl+Tab` — previous or next tab in the focused pane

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

## Updates

Nodus checks GitHub Releases at startup and hourly while open. Click
**Download update** to download the package inside Nodus on Windows, macOS, and
Linux. Progress is shown in the header; the package must pass SHA-256 verification
before **Restart to update** becomes available. Nodus saves edited notes and
workspace state before handing off. Save failures leave the app open. On Windows
a separate helper waits for Nodus to exit, runs the installer silently in the
existing installation folder, and relaunches Nodus. On macOS and Linux a staged
script waits for Nodus to exit, swaps in the new app (the Linux binary and package
files, or the whole `Nodus.app` bundle), and relaunches it; if the swap fails, the
previous app is restored. Failures are recorded in `Nodus/update-error.log` under
the OS local application-data directory.

In-app installation replaces the app where it currently runs, so the install
folder must be writable; otherwise Nodus explains that the update must be
downloaded manually from the release page. Platforms or architectures without a
release package (for example Linux aarch64) also use the release page.
A failed check shows an error instead of reporting that the installed version
is current. Download failures can be retried with the update button. Restart
installation on Windows requires the bundled `nodus-updater` helper from an
installed build.

Versions 0.2.0 and 0.2.1 shipped without a working update HTTP client. Users of
those versions must download the next installer from the website manually to
receive the corrected checker. Publishing a release cannot repair an updater
already installed on a user's computer.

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

To build a `Nodus.app` bundle, DMG, and ZIP, see [RELEASING.md](RELEASING.md).
The macOS packaging script signs and notarizes when the Developer ID
credentials are configured.

Linux is supported by the codebase and CI; see `.github/workflows/ci.yml` for the
system dependencies and platform notes.

## Development tooling and compatibility

Run `./scripts/setup-rust-anything.ps1` to install the pinned Rust Anything
CLI and configure its MCP server and workflow skill for Codex. Run
`./scripts/check-rust-anything.ps1` to verify that setup. Restart Codex to load
the newly installed skill and MCP server.

Nodus is already Rust; this tool does not migrate the GPUI application or
automatically add Obsidian features. The reading and editing sections above
describe the supported Markdown behavior and current limits.

## Design principles

Nodus follows five principles: **native first**, **content first**, **keyboard
first**, **minimal but powerful**, and **performance as a feature**.
Accessibility, correctness, privacy and data integrity are non-negotiable gates
around them. Read [the design philosophy](docs/design-philosophy.md),
[the design system](docs/design-system.md) and
[the performance budgets](docs/performance.md).

## Contributing

Contributions are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md) for build
commands, architecture invariants, and the pull request checklist. Use
[GitHub Discussions](https://github.com/ANSHSINGH050404/Nodus/discussions) for
questions and ideas. By participating, you agree to the
[Code of Conduct](CODE_OF_CONDUCT.md).

## License

MIT. Math renderer, OpenCode Rune, and font notices are in `resources/licenses/`. New packages
include those notices and the Nodus license in their licenses directory.

## Recovery, connections, and daily notes (0.2.2)

Open the command palette with Ctrl/Cmd+Shift+P:

- **Recovery and Trash** previews unsaved drafts alongside current disk contents and restores a separate recovered note. Deleted workspace entries remain recoverable until explicitly removed. Recovery storage is local to this device, outside the workspace; it is not a cloud backup.
- **Backlinks and Unlinked Mentions** opens source context, navigates to the source line, and previews a WikiLink before applying it. Duplicate titles require choosing the destination. Save source edits and refresh before linking.
- **Daily Notes and Tasks** provides a calendar, folder and template settings, and incomplete tasks from daily notes. Templates support `{{date}}`, `{{title}}`, and `\n` for a new line. Completing a task edits the original Markdown and preserves its history. Ctrl/Cmd+D opens today's note.

Workspace search supports `tag:work`, `-tag:archive`, `path:Projects/`, `title:meeting`, quoted phrases, and excluded terms. Title, Folder, and Tag buttons insert filters. Queries use the open workspace only.

Users upgrading from 0.2.0 or 0.2.1 must download and install 0.2.2 once because those versions have a broken update transport. Windows 0.2.2 supports verified in-app downloads and restart for future releases. macOS upgrades use release downloads.

## Settings and workspace tools (0.2.3)

Open **Settings** from the sidebar or press `Ctrl/Cmd+,` to change the theme and typography, reach daily-note settings, view shortcuts, inspect recovery, and check for updates.

Open **Bookmarks** from the sidebar or press `Ctrl/Cmd+Shift+M` to save the active note, selected folder, or current workspace search. Bookmarks are stored per workspace.

Renaming or moving a Markdown note opens a preview of incoming WikiLink changes. Confirm to apply the checked changes and preserve note history. Local Markdown links, reference definitions, and image paths are adjusted when renaming or moving notes. Folder and attachment renames or moves are refused when they would break note links; move Markdown notes individually to use the rewrite preview.

In Reading mode, hover over a resolved WikiLink or local Markdown note link to read a bounded note excerpt without navigating. Open unsaved target notes use their editor text.

The command palette also provides **Workspace Backups** and **Edit Note Properties**. Backups include notes and attachments, verify checksums, and restore into a new recovered workspace. Store backups on another device or disk for protection against drive loss. The property editor supports simple top-level frontmatter values; complex YAML stays available in Source mode and is rejected rather than rewritten.

## Resume my thinking

Choose **Resume my thinking** in the command palette (Ctrl/Cmd+Shift+P) to pick
up the session saved before opening this workspace. With no saved session,
Nodus uses your currently open notes. **Restore working context** reopens the
saved notes and focuses the last active note while keeping current tabs and edits.

The panel shows exact source text for decisions, open questions, and next steps
from working notes and their resolved WikiLinks/backlinks. Click an entry to
open its source line. Open editors contribute unsaved text. Use `Decision: ... because ...`,
`Question: ...`, `Next: ...`, unchecked Markdown tasks, or the headings `Decisions`,
`Open questions`, and `Next steps`. Code blocks, frontmatter, quoted lines,
and completed tasks are excluded. Each section shows up to eight entries from up
to twelve working notes and six connected notes. This feature runs locally
without AI or a network service and never generates claims.

Resume builds context on a background executor. Unsaved WikiLinks and backlinks
from every working note contribute connected notes. Completed task items, including
their continuation paragraphs and nested content, are excluded. If notes change
while a brief is being built, choose **Refresh context** to read them again.
