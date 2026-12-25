# Nodus 0.4.14

A calmer workspace, refreshed branding, and a website aligned with the Nodus Figma redesign.

- Charcoal-green and warm-paper surfaces with mint and forest accents. Classic and imported themes retain their palettes.
- A connected-node N logo across the desktop icons, website, favicon, and social preview.
- Bundled Lora display headings, with Inter interface text and the existing user-controlled typography scale.
- Workspace identity, Search notes, and New note actions in the sidebar.
- A Reading note-context panel combining a clickable outline and backlinks, controlled by the existing backlinks shortcut. Narrow windows retain the discovery strip, and focus mode restores the prior layout.
- A scrollable settings layout with section navigation and a compact-window presentation.
- A light website with expandable interactive workspace, link, search, and graph previews. Download and help routes remain available.

Notes and attachments remain ordinary files. No workspace migration is required.

Release preparation only: signing, platform packaging, installation/upgrade checks, and package checksums are pending. No 0.4.14 packages have been published. Confirm and document the actual Windows/macOS signing status before tagging or publishing these notes.

# Nodus 0.4.13

This release combines the 0.4.11 editor, 0.4.12 linking and 0.4.13 capture milestones.

- Native text selection, a selection toolbar, an editor menu, Markdown link insertion and reopening closed tabs.
- Paragraph positioning across Reading and editing modes, with double-click-to-edit in Reading.
- WikiLink and heading completion, linked note creation and extracting selected text into a note.
- Image paste, image drop and a keyboard-accessible attachment picker.
- Slash commands for Markdown structures and local templates.
- Background Quick Capture with descriptive filenames and focus returned to the current note.

Notes and attachments remain ordinary files. Undoing extraction preserves the created note. Late file-operation results preserve newer source edits.

See [0.4.11](docs/releases/v0.4.11.md), [0.4.12](docs/releases/v0.4.12.md) and [0.4.13](docs/releases/v0.4.13.md) for the milestone details.

The Windows installer is unsigned. The macOS app is ad-hoc signed without Apple notarization. Windows may show an unknown-publisher warning; macOS may block first launch. Verify downloads against their published SHA-256 checksums.

# Nodus 0.4.5

This release expands Reading view and makes split workspaces easier to organize.

## Reading view

- Search visible text directly in Reading view with `Ctrl/Cmd+F` (#32). Matches in headings, styled text, code, and Unicode are highlighted, with a match count and Next/Previous navigation. Escape closes find and restores focus; Replace stays unavailable and never modifies the note.
- **Load more** appends the next 500-line chunk without losing your place (#35). Task markers continue to map to their original source bytes, including across a fenced code block that spans the cutoff, long Unicode notes, and files ending exactly at the 500-line limit.
- Markdown table column alignment (`:---`, `:---:`, `---:`) is carried from the delimiter row to headers and body cells, including long cells in horizontally scrollable tables (#36).
- Each note remembers its own Reading scroll position across tab switches and restarts (#31). Older sessions open with safe defaults, and positions survive renames and are reconciled when notes are removed.

## Split panes

- Each split pane now has its own tab strip and active tab (#42). Opening a note adds or selects it in the focused pane, closing a tab affects only that pane, and `Ctrl+Tab` / `Ctrl+Shift+Tab` switch tabs in the focused pane. Note buffers, unsaved edits, selections, and undo history stay shared for the same note, and closing the last tab in a pane collapses the split.
- Move the active tab to the other pane from its tab strip or the command palette.
- Resize split panes with the pointer or keyboard (#41). Drag the divider, or focus it with Tab and use the arrow keys; press Home or double-click the divider to restore equal sizes. Minimum pane sizes are enforced in both orientations, and the existing compact layout fallback still applies.

## Install

- The **Windows** installer is unsigned. Windows may show an unknown publisher or SmartScreen warning.
- The universal **macOS** app is ad-hoc signed without a verified Developer ID or Apple notarization. Gatekeeper may block the first launch.
- The **Linux** x86-64 archive requires glibc 2.35 or newer.

Verify your download against the SHA-256 checksum published beside it. See the [installation guide](https://nodus-pi-sand.vercel.app/guide) for platform instructions.

This release keeps notes and attachments as ordinary files. No workspace migration is required.
