# Nodus 0.2.7

This release includes **unsigned Windows x64** and **Linux x86-64** packages.
Windows may show an unknown-publisher or SmartScreen warning. The Windows
installer is published to the normal update channel with maintainer approval; it
has no Authenticode signature. Verify the published SHA-256 checksum before
installing, and keep a backup of important workspaces.

The Windows installer is the exact build produced and exercised by the Windows
CI build for this release. Its filename was changed for publication; its
contents and SHA-256 hash are unchanged. Hosted checks verified installation,
startup, updater handoff, restart, binary integrity, preservation of notes,
attachments and session state, and uninstallation.

The Linux x86-64 archive is built on Ubuntu 22.04 and verified for GLIBC 2.35
compatibility and X11 startup by the Linux release workflow. See
`Nodus-0.2.7-Linux-x86_64.tar.gz.requirements.txt` for shared library details.

## Changes

- Nodus has a new app icon. The Nodus Continuum mark now appears in the Windows
  and Linux packages, the in-app brand mark, and the website.
- The website ships matching favicon, Apple touch icon, and app icon assets.

## Installation and updates

Download `Nodus-Setup-0.2.7.exe` (Windows) or `Nodus-0.2.7-Linux-x86_64.tar.gz`
(Linux) and compare its hash with the adjacent `.sha256` file. Windows 0.2.2
and newer can discover this latest release through the in-app updater and
download its checksum-verified installer. Manual installation is also supported.

Users on 0.2.0 and 0.2.1 also require manual installation because their update
transport cannot fetch fixes.

macOS remains at [0.2.4](https://github.com/ANSHSINGH050404/Nodus/releases/tag/v0.2.4)
until signing and notarization credentials are configured. The source includes
the new icon, but no new macOS package is attached here.
