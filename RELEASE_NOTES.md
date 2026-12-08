# Nodus 0.2.8

This release includes **unsigned Windows x64** and **Linux x86-64** packages.
Windows may show an unknown-publisher or SmartScreen warning. The Windows
installer is published to the normal update channel with maintainer approval; it
has no Authenticode signature. Verify the published SHA-256 checksum before
installing, and keep a backup of important workspaces.

The Windows installer is the exact build produced and exercised by
[CI run 48078931533](https://github.com/ANSHSINGH050404/Nodus/actions/runs/48078931533)
at commit `cf44701`. Its filename was changed for publication; its contents and
SHA-256 hash are unchanged. Hosted checks verified installation, startup,
updater handoff, restart, binary integrity, preservation of notes, attachments
and session state, and uninstallation.

The Linux x86-64 archive was built on Ubuntu 22.04 and verified for GLIBC 2.35
compatibility and X11 startup in
[Linux release run 48144027863](https://github.com/ANSHSINGH050404/Nodus/actions/runs/48144027863).
See `Nodus-0.2.8-Linux-x86_64.tar.gz.requirements.txt` for shared library
details.

## Changes

- Find and replace inside the active note: `Ctrl+F` and `Ctrl+H` on Windows and
  Linux, with highlighted matches, wrapping next/previous navigation, and
  Replace All as a single undo step. The same actions are available from the
  command palette.
- The command palette is now searchable, with the same keyboard and pointer
  interaction as Quick Switcher.
- New **System**, **Nodus**, and **Light** themes. System follows the operating
  system's light or dark appearance, and the theme picker uses an aligned
  two-column grid.
- Settings controls editor font size, line height, and centered column width.
  Source, Live Preview, and Reading mode share the same typography.
- Nodus restores each note's cursor and scroll position when you reopen the
  workspace.
- Settings has a wider two-column layout with a fixed header and footer, so the
  main sections and update controls fit without scrolling at the default window
  size.
- Split panes use the active note and the next open note, and clicking a pane
  focuses it before opening another note.
- Undo and redo group related edits and repeated replacements more reliably.

## Installation and updates

Download `Nodus-Setup-0.2.8.exe` (Windows) or `Nodus-0.2.8-Linux-x86_64.tar.gz`
(Linux) and compare its hash with the adjacent `.sha256` file. Windows 0.2.2
and newer can discover this latest release through the in-app updater and
download its checksum-verified installer. Manual installation is also supported.

Users on 0.2.0 and 0.2.1 also require manual installation because their update
transport cannot fetch fixes.

macOS remains at [0.2.4](https://github.com/ANSHSINGH050404/Nodus/releases/tag/v0.2.4)
until signing and notarization credentials are configured. The source includes
the current desktop changes, but no new macOS package is attached here.
