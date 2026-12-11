# Nodus 0.2.10

A clearer native workspace, faster access to actions, and safer everyday editing.

Published without verified publisher signing, with maintainer approval. The
Windows installer is unsigned and may show an unknown-publisher or SmartScreen
warning. The macOS app is ad-hoc signed, is not Apple-notarized, and may be
blocked by Gatekeeper. Verify the adjacent SHA-256 checksum before installing.
See the [installation guide](https://nodus-pi-sand.vercel.app/guide) for platform
steps.

## Interface and navigation

- More consistent controls, spacing, typography, and selected states across the
  light and dark themes, with contrast regression coverage.
- Labeled workspace navigation and writing-mode controls, a visible command
  palette action, and a compact navigation rail when the sidebar is collapsed.
- An explorer that adapts to smaller windows while preserving its saved width.
  Open tabs scroll horizontally, and long titles retain their full-path tooltips.
- Search results scroll independently of the search field. Empty states offer a
  useful next step, and search pickers support Page Up and Page Down.
- A broader command palette with keyword matching and shortcut hints. Quick
  Switcher ranks note matches and offers note creation from the current query.
- F6 and Shift+F6 enter control navigation; Tab and Shift+Tab move between shared
  controls. Dialog traversal stays inside the dialog, controls show keyboard
  focus, and Escape returns to the active editor.
- Clearer save, conflict, missing-note, and notification feedback.

## Editing and file safety

- Track IME composition ranges and UTF-16 selections, and defer autosave until
  composition finishes.
- Preserve local Markdown destinations through note renames and moves. Incoming
  link writes check content revisions, and unsupported folder or attachment
  operations refuse changes that would silently break links.
- Extract links and tags with Markdown code ranges, and keep YAML tag lists
  scoped to the tags property.
- Refresh workspace snapshots off the UI thread, discard stale results, and
  retain deleted open notes in Recovery and Trash.
- Check for a clean Git worktree before syncing and provide actionable failure
  feedback.

## Updating

Save your work and keep a separate backup before installing an update. Windows
0.2.2 and newer support the in-app updater once the installer is published.
Windows 0.2.0 and 0.2.1 require manual installation once. macOS and Linux use
manual installation. Workspace notes and attachments remain ordinary files.
