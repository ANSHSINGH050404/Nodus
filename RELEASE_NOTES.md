# Nodus 0.2.6

This release includes **unsigned Windows x64** and **Linux x86-64** packages.
Windows may show an unknown-publisher or SmartScreen warning. The Windows
installer is published to the normal update channel with maintainer approval; it
has no Authenticode signature. Verify the published SHA-256 checksum before
installing, and keep a backup of important workspaces.

The Windows installer is the exact build produced and exercised by
[CI run 47508499328](https://github.com/ANSHSINGH050404/Nodus/actions/runs/47508499328)
from commit `c1ff936a5c6f38f034e76990c2c2bb6722d0d17c`. Its filename was
changed for publication; its contents and SHA-256 hash are unchanged. Hosted
checks verified installation, startup, updater handoff
([upgrade smoke run 47510917245](https://github.com/ANSHSINGH050404/Nodus/actions/runs/47510917245)),
restart, binary integrity, preservation of notes, attachments and session state,
and uninstallation.

The Linux x86-64 archive was built on Ubuntu 22.04 and verified for GLIBC 2.35
compatibility and X11 startup in
[Linux release run 47508535769](https://github.com/ANSHSINGH050404/Nodus/actions/runs/47508535769).
See `Nodus-0.2.6-Linux-x86_64.tar.gz.requirements.txt` for shared library
details.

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

Download `Nodus-Setup-0.2.6.exe` (Windows) or `Nodus-0.2.6-Linux-x86_64.tar.gz`
(Linux) and compare its hash with the adjacent `.sha256` file. Windows 0.2.2
and newer can discover this latest release through the in-app updater and
download its checksum-verified installer. Manual installation is also supported.

Users on 0.2.0 and 0.2.1 also require manual installation because their update
transport cannot fetch fixes.

macOS remains at [0.2.4](https://github.com/ANSHSINGH050404/Nodus/releases/tag/v0.2.4)
until signing and notarization credentials are configured. All three operating
systems passed source tests and builds in the linked CI run; that does not
imply that a new macOS package is attached here.
