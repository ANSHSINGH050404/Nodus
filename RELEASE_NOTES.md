# Nodus 0.2.11

Corrections to graph presentation and workspace navigation following 0.2.10.

## Changes

- Replace wrapping navigation captions with a compact icon rail and full-label
  tooltips. Long workspace names use ellipses, and entries have full-path
  tooltips instead of hard-cut names.
- Give the active note path the available header width. Hide writing-mode and
  backlink controls while the graph is displayed.
- Give the graph its own active tab. Closing it returns to the current note;
  Ctrl/Cmd+W no longer closes a background note while viewing the graph.
- Return to note content when selecting a note tab, choosing a note in the
  explorer, Quick Switcher, or workspace search, or switching tabs by keyboard.
- Distribute unlinked notes across an area instead of forcing them onto a large
  perimeter circle. A 73-note, 37-link regression fixture covers this behavior.
- Reduce overview label density and emphasize connected notes. Zooming and
  focusing reveal more labels. All notes remain in the graph.
- Use compact graph controls with a visible Local/Global selection.

## Signing and installation

Published using the same signing status approved for the previous release.
The Windows installer is unsigned and may show an unknown-publisher or
SmartScreen warning. The universal macOS app is ad-hoc signed without Apple
notarization and may be blocked by Gatekeeper. Verify the adjacent SHA-256
checksum and follow the [installation guide](https://nodus-pi-sand.vercel.app/guide).

Windows 0.2.2 and newer support in-app updates. Windows 0.2.0 and 0.2.1 require
manual installation once. macOS and Linux use manual installation. Notes and
attachments remain ordinary files in the workspace; this update introduces no
workspace metadata or note-format migration.
