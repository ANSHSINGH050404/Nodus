# Nodus appearance

**Approved design brief · 12 December 2026**

This brief sets the layout, typography, theme defaults and contrast for the
redesign of Nodus's existing Rust and GPUI app. Existing note workflows and
data safety requirements still apply.

## Design direction

Use OpenCode Rune as the visual reference for the Nodus desktop app. Match the
interface typography, spacing, tab treatments, sidebar, panel edges and controls.
Keep the Nodus name, note workflows and keyboard shortcuts.

The reference is [OpenCode Rune at ff1942988](https://github.com/anomalyco/opencode-rune/tree/ff194298891b4ece852afba504eb5726ad48d4bc).
Use the following screenshots in the reference repository to compare hierarchy
and spacing.

| Reference in `docs/assets/` | What to match in Nodus |
| --- | --- |
| `app-hero-light.png` | Full-width tabs, active tab fill, compact headers and split pane edges |
| `showcase-terminal.png` | Dark sidebar, muted navigation, selected row and panel contrast |
| `showcase-appearance.png` | Settings navigation, grouped rows, descriptions and aligned controls |

## Window layout

Keep the native title bar. Directly below it, run one tab strip across the
window. Start with the sidebar toggle and workspace switcher, followed by the
open notes. Put the active path, mode controls and note actions in a compact
header inside the main area. Keep note history as keyboard and command-palette
behaviour; do not add browser-style back and forward buttons, breadcrumbs or
page navigation chrome.

Combine Files, Search, Tags and Graph in one collapsible left sidebar. Place
Bookmarks and Settings at the bottom. Remove the separate activity rail. The
sidebar toggle stays reachable even when the sidebar is collapsed.

Start the resizable sidebar at 240 px. When the sidebar would leave less than
480 px for the editor, show it as a temporary overlay. Restore the prior width
and expanded or collapsed state when the window widens. Opening the overlay
must leave the note and its scroll position intact.

Use Rune's 28 px navigation rows, 16 px icons, 6 px row corners and 10 px panel
corners. Shorten the displayed path before truncating the active note name.
Make the full path available on hover and keyboard focus.

## Appearance

Offer the 47 imported OpenCode themes plus the branded **Nodus** theme (48 Rune
themes). Each has light and dark variants.
Keep **Theme** and **Color scheme** independent. A user can choose Rune's Nord once,
then switch between System, Light and Dark without losing Nord. Follow the
operating system while System is selected. Save preferences outside the workspace.

New profiles start with the branded **Nodus** theme and the **Dark** color scheme.
Nodus uses Champagne Gold (`#D4B483`) in dark and Bronze (`#7A5A2E`) in light on
warm neutral surfaces; see [ADR 0007](docs/adr/0007-nodus-brand-theme.md).
Preserve a saved System, Light or Dark preference on upgrade.
Group the seven original Nodus palettes under **Classic**. Preserve an explicitly
selected palette on upgrade, including when an OpenCode theme shares its name.
Show the fixed light or dark appearance of a Classic palette and disable the
scheme selector while it is active. Remember the previous Rune scheme so that
switching back restores it.

Use the collection and a [stable theme identifier](docs/adr/0005-theme-and-color-scheme.md)
to distinguish same-name themes.
Nord, Dracula and One Dark appear in both collections. Saving a display name
alone would make those choices ambiguous.

Provide a searchable theme picker in Appearance. Preview the highlighted theme
throughout the window on hover or keyboard navigation. Click or press Enter to
save. Escape cancels the preview and restores the saved appearance.

Preserve the exact source colors of imported Rune themes. The branded Nodus
entry is the app's own palette and the documented exception. Offer
**Increase contrast** as
an independent setting across all themes, off by default. When enabled, adjust
text and focus indicators, targeting at least 4.5 to 1 for ordinary text.
Keep visible keyboard focus distinct from selection and pair meaningful status
colors with labels or symbols in both presentations.

## Typography

Use the reference app's [bundled Inter and OpenMono fonts](https://github.com/anomalyco/opencode-rune/tree/ff194298891b4ece852afba504eb5726ad48d4bc/apps/desktop/assets/fonts).
Use Inter for interface text and Markdown prose, and OpenMono for Source
mode and code. Apply the chosen colors in Source mode, Live Preview and Reading
mode. Preserve custom font size, line height and column width on upgrade.

| Element | Default size | Default line height |
| --- | ---: | ---: |
| Interface | 13 px | 16 px |
| Markdown prose | 14 px | 22.4 px |
| Source and code | 13 px | 20 px |

Use the reference Markdown heading hierarchy and a 696 px maximum reading
column by default. Let the column shrink to fit a split pane.

On upgrade, compare each old preference separately with its previous default
of 15 px font size, 1.6 line height or 860 px column width. Adopt the new
default for each match and preserve each differing value. An intentional
choice equal to an old default will also change because the old preferences
record only values. Run the migration once. **Reset typography** restores the
new defaults without changing the theme.

## What stays familiar

- A tab represents an open note. In a split, the focused pane receives typing.
- Source mode, Live Preview and Reading mode keep their existing meanings.
- The quick switcher opens notes, the command palette runs actions and
  workspace search finds content.
- Keep save and conflict states readable in words. A change of theme must
  leave the active note, selection and unsaved edits intact.

## Checks for the redesign

1. Compare light and dark windows with the reference at 1280 × 820 and
   900 × 600. Check a long note path, multiple tabs, a split and a narrow
   window on either side of the sidebar threshold.
2. Open every Rune theme in both schemes. Compare interface and syntax
   colors with the base values in `apps/desktop/assets/theme.json` and the
   theme overrides in `apps/desktop/assets/themes.json` in the reference.
3. Preview a different theme over an unsaved note and press Escape. Verify
   the saved theme returns. Repeat with Enter and verify it survives a restart.
4. Choose Rune Nord with Light, switch to Classic Nord and return to Rune
   Nord. Check that Light returns. Switch to System, change OS appearance
   and verify that the theme name stays the same.
5. Upgrade a profile with a custom 18 px font and the old default width.
   Expect the font to stay at 18 px and the width to become 696 px. Verify
   that later customizations survive restarts.
6. Check selections, Markdown formatting, code and keyboard focus in all three
   modes. Check caret placement in Source mode and Live Preview. Verify higher
   contrast with links, muted text, selected rows, search results and conflict
   messages.
