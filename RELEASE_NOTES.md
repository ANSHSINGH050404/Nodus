# Nodus 0.4.2

This release brings the Nodus brand appearance to the app, adds a keyboard-first Focus mode, and fixes editing, frontmatter, tags, search, Find, and WikiLink bugs reported in issues #19-#30.

## Appearance and focus

- The **Nodus** theme is now the default, with Champagne Gold in dark mode and Bronze in light mode, alongside the **Classic** palettes and OpenCode Rune themes.
- **Focus mode** (`Ctrl/Cmd+Shift+D`) hides the surrounding chrome and restores your previous layout when you exit. The sidebar opens as a temporary overlay, and the mode is operable from the keyboard.
- Notes sit in a borderless panel flush with the window shell in Source, Live Preview, and Reading modes. Split panes keep their spacing.
- Removed the browser-style back and forward buttons; navigation history stays available from the command palette and keyboard shortcuts. The status bar fades after an edit without shifting the layout.
- Resolved keyboard shortcut conflicts for Graph (`Ctrl/Cmd+G`), Theme (`Ctrl/Cmd+T`), Replace (`Ctrl/Cmd+H`), and history navigation.
- Added startup timing diagnostics and documented interface performance budgets.

## Editing

- Undo no longer merges deletions across cursor moves, and repeated forward deletes coalesce into one undo step (#19).
- End and Enter preserve CRLF boundaries in Windows notes (#21), and Enter before the first character of a list item keeps its marker (#29).
- Find folds Greek sigma consistently, so uppercase and final sigma match and replace correctly (#28).

## Search, tags, and links

- Workspace search maps folded Unicode matches back to the original source without panicking (#20).
- Fully quoted search phrases are treated as literal text, including partially quoted path and title filters (#30).
- Inline tags keep non-ASCII letters and combining marks, and nested tags are searchable (#27).
- Frontmatter tag lists ignore YAML comments and read indented list items without creating phantom tags (#26).
- An unmatched `[[` inside inline code no longer hides the next real WikiLink, and backlinks and renames preserve the code span (#25).
- An unclosed `---` is treated as a horizontal rule instead of hiding WikiLinks and tags from the index (#24).

## Frontmatter properties

- Property edits recognize frontmatter delimiters with trailing spaces (#23).
- List edits refuse to continue past blank or comment lines that could orphan existing items (#22).

## Install

- The **Windows** installer is unsigned. Windows may show an unknown publisher or SmartScreen warning.
- The universal **macOS** app is ad-hoc signed without a verified Developer ID or Apple notarization. Gatekeeper may block the first launch.
- The **Linux** x86-64 archive requires glibc 2.35 or newer.

Verify your download against the SHA-256 checksum published beside it. See the [installation guide](https://nodus-pi-sand.vercel.app/guide) for platform instructions.

Windows 0.2.2 and newer support in-app updates. Windows 0.2.0 and 0.2.1 require a manual installation once. macOS and Linux use manual installation.

This release keeps notes and attachments as ordinary files. No workspace migration is required.
