# Nodus 0.4.3

This release adds read-only note embeds in Reading view and resolves WikiLinks through simple frontmatter aliases.

## Reading view

- `![[Note]]` and `![[Note#Heading]]` render read-only note embeds with an **Open note** action, alongside inline embeds and alias targets (#40).
- Nested embeds are capped at eight levels. Cycles, missing notes, duplicate titles, missing headings, and unavailable sources show fallback text, and duplicate titles offer candidate paths.
- Embedded task checkboxes are display-only, while links and images inside an embed resolve relative to the embedded note.
- Embedded frontmatter is hidden. Existing WikiLink image embeds and escaped `\![[...]]` literals keep their previous behavior.

## WikiLinks and aliases

- WikiLinks resolve in a fixed order: exact workspace-relative path, path without extension, case-insensitive title, then case-insensitive simple frontmatter alias (#37).
- Simple `aliases` and legacy `alias` text or list values from the supported frontmatter subset are indexed, including Unicode values. Unsupported YAML is ignored.
- Ambiguous aliases use the existing duplicate-name chooser and stay in unresolved-link reports. Editing, removing, or renaming a note keeps backlinks consistent while preserving original frontmatter alias text verbatim.
- Workspace health no longer reports index-resolved note embeds as missing attachments.

## Install

- The **Windows** installer is unsigned. Windows may show an unknown publisher or SmartScreen warning.
- The universal **macOS** app is ad-hoc signed without a verified Developer ID or Apple notarization. Gatekeeper may block the first launch.
- The **Linux** x86-64 archive requires glibc 2.35 or newer.

Verify your download against the SHA-256 checksum published beside it. See the [installation guide](https://nodus-pi-sand.vercel.app/guide) for platform instructions.

Windows 0.2.2 and newer support in-app updates. Windows 0.2.0 and 0.2.1 require a manual installation once. macOS and Linux use manual installation.

This release keeps notes and attachments as ordinary files. No workspace migration is required.
