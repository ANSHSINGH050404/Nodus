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
