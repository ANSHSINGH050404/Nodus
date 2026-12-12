# Nodus 0.2.12

This patch protects unsaved edits, improves Markdown imports and keeps deeply nested content visible in reading mode.

## Saving and recovery

- When an open note disappears from disk, saving or closing it keeps a separate recovery copy. Reusing the same filename no longer clears that copy.
- Consecutive edits to the same note share a pending recovery write. Nodus reports recovery and session write failures in the app and preserves earlier copies of damaged session files.
- If two Nodus operations try to save the same revision, only one can replace it. An outdated conflict preview asks you to review your latest edits. Choosing the disk version saves displaced local edits in history.
- History restore waits until you save your edits and finish text composition.

## Imports and reading mode

- Drop Markdown files or folders into an open workspace to review the import before copying. Nested folders are preserved and existing notes are skipped. Imported .mkd and .mdown files use the .md extension.
- Nodus skips overlapping source and destination folders and rechecks the source folder after confirmation. Windows scans exclude reparse points, including some cloud placeholders.
- Restored note identifiers use the same validation as newly opened notes.
- Very deeply nested Markdown falls back to literal text. Lists and tables at the nesting limit keep their contents.

## Signing and installation

- The **Windows** installer is unsigned. Windows may show an unknown publisher or SmartScreen warning.
- The universal **macOS** app is ad-hoc signed without a verified Developer ID or Apple notarization. Gatekeeper may block the first launch.
- The **Linux** x86-64 archive requires glibc 2.35 or newer.

Verify your download against the SHA-256 checksum published beside it. See the [installation guide](https://nodus-pi-sand.vercel.app/guide) for platform instructions.

Windows 0.2.2 and newer support in-app updates. Windows 0.2.0 and 0.2.1 require a manual installation once. macOS and Linux use manual installation.

This release keeps notes and attachments as ordinary files. No workspace migration is required.
