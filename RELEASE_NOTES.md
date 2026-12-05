# Nodus 0.2.6

This is an **unsigned Windows x64 release**. Windows may show an
unknown-publisher or SmartScreen warning. It is published to the normal update
channel with maintainer approval; it has no Authenticode signature. Verify the
published SHA-256 checksum before installing, and keep a backup of important
workspaces.

The installer is the exact build produced and exercised by the CI run for this
release. Its filename was changed for publication; its contents and SHA-256 hash
are unchanged. Hosted checks verified installation, startup, updater handoff,
restart, binary integrity, preservation of notes, attachments and session state,
and uninstallation.

## Changes

- The sidebar now uses a compact activity rail: Files, Search, Tags, and Graph
  stay at the top, with Bookmarks and Settings at the bottom.
- The header uses compact icon controls for navigation, backlinks, document
  view, updates, and app actions. Source, Live Preview, and Reading modes each
  have a direct button.
- File and folder actions appear on hover or right-click instead of a
  persistent selection toolbar. New note and folder actions remain available
  for folders.
- The file filter toggles open and closed, clears when dismissed, and returns
  keyboard focus to the editor.
- File-tree rows span the sidebar so hover actions, drag targets, and clicking
  are easier to hit.
- The workspace switcher is more compact, and the update indicator only appears
  when an update is available or in progress.

## Installation and updates

Download `Nodus-Setup-0.2.6.exe` and compare its hash with the adjacent
`.sha256` file. Windows 0.2.2 and newer can discover this latest release
through the in-app updater and download its checksum-verified installer. Manual
installation is also supported.

Users on 0.2.0 and 0.2.1 also require manual installation because their update
transport cannot fetch fixes.

This release includes Windows only. Existing macOS (0.2.4) and experimental
Linux (0.2.0) downloads remain available from their earlier releases. All three
operating systems passed source tests and builds in the linked CI run; that does
not imply that new macOS or Linux packages are attached here.
