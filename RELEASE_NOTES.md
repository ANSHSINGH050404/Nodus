# Nodus 0.4.1

This release brings the OpenCode Rune appearance to Nodus: the full theme catalog, bundled Inter and OpenMono fonts, a theme picker that previews before it saves, and quieter progress for a sidebar refresh.

## Themes

- Nodus now ships the 47 built-in OpenCode Rune themes next to the seven **Classic** palettes. Open **Settings → Appearance → Theme**, or press `Ctrl/Cmd+T` to cycle through them.
- Hover a theme or move through the list with the arrow keys to preview it across the window. Press Enter or click to save it; Escape restores the previous look.
- New profiles start with **OpenCode Dark**. A saved System, Light, or Dark scheme survives the upgrade, and a Classic palette keeps its original colors.
- **Increase contrast** applies to both collections and starts off.
- Theme, color scheme, and typography are saved outside the workspace. No note or workspace file stores Nodus settings.

## Typography

- Inter is bundled for interface text and Markdown prose, and OpenMono for Source mode and code. Both load offline; no system font is required.
- Defaults are a 696 px reading column, 14 px prose, and 13 px code. Font size, line height, and width stay adjustable, and **Reset typography** restores these defaults without changing your colors.
- Fenced code in Source mode, Live Preview, and Reading mode is colored per token for JavaScript, TypeScript, Rust, C and C++, C#, Go, Java, Kotlin, Swift, Python, and JSON. Examples are highlighted, never executed.

## Sidebar refresh

- The refresh action spins once per 800 ms while a rescan is in flight and settles on a whole turn, so even an instant refresh reads as deliberate motion. Idle windows request no animation frames.

## Install

- The **Windows** installer is unsigned. Windows may show an unknown publisher or SmartScreen warning.
- The universal **macOS** app is ad-hoc signed without a verified Developer ID or Apple notarization. Gatekeeper may block the first launch.
- The **Linux** x86-64 archive requires glibc 2.35 or newer.

Verify your download against the SHA-256 checksum published beside it. See the [installation guide](https://nodus-pi-sand.vercel.app/guide) for platform instructions.

Windows 0.2.2 and newer support in-app updates. Windows 0.2.0 and 0.2.1 require a manual installation once. macOS and Linux use manual installation.

Inter, OpenMono, and the OpenCode Rune theme catalog ship with their license notices in the application.

This release keeps notes and attachments as ordinary files. No workspace migration is required.
