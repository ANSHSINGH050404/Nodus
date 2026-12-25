# Nodus design system

This document defines the visual and interaction tokens shared by every Nodus
surface. It is normative for the desktop app and subordinate only to
[the design philosophy](design-philosophy.md) and its non-negotiables.

The implementation lives in `src/app/theme.rs` (colour and geometry tokens),
`src/app/typography.rs` (type metrics), `src/app/components.rs` (shared
controls) and `src/app/assets.rs` (icons). Views consume tokens; they do not
invent them.

## Brand and colour

Nodus's branded theme is **Nodus**, in the Rune collection, and it is the
default for new profiles. It follows the Figma workspace redesign: charcoal-green surfaces, Mint selections,
and warm paper in light mode. The connected-node N mark has a Gold terminal node.

| Role | Dark | Light |
| --- | --- | --- |
| Brand accent | `#A8D5C2` Mint | `#285D52` Forest |
| Base surface | `#191F22` | `#F7F7F0` |
| Raised surface | `#232F33` | `#EDF1E9` |
| Strong surface | `#29383B` | `#E2EAE1` |
| Shell | `#172023` | `#EEF2EB` |
| Primary text | `#F2EDE2` | `#1C2926` |
| Muted text | `#BAC6C1` | `#4F6259` |
| Faint text and icons | `#A3B5AC` | `#53665C` |
| Text on accent | `#162A24` | `#F7F7F0` |

Contrast targets:

- Primary, muted and faint text: at least 4.5:1 against its surface.
- Faint icons and line numbers: at least 3:1, since they are decorative or
  repeated labels. Any icon that carries the only meaning follows the text
  target.
- Accent text and focus indicators: at least 4.5:1 where they carry meaning.
- Text on an accent-filled control: at least 4.5:1.

The branded palette is covered by contrast regression tests for primary, muted,
faint, accent, and on-accent text in both appearances.

Imported Rune themes keep their exact source colours. Classic themes keep their
original fixed palettes, including Classic Nodus and its historical amber
accent. The branded Rune Nodus theme is the current default; it is not a
recolour of an imported theme.

Semantic status colours are not brand colours. Danger stays red, success stays
green and warning stays amber in every theme, and each is paired with a word,
icon or shape when it carries meaning. Blue must not appear as a chrome accent
in the Nodus theme; links are content semantics, not brand decoration.

### Semantic tokens

Views use `Theme` fields. A raw colour literal is allowed only in
`src/app/theme.rs` (palettes) and for fully transparent borders.

| Group | Tokens | Meaning |
| --- | --- | --- |
| Surfaces | `bg`, `surface`, `surface_2`, `surface_hover`, `overlay`, `backdrop`, `shell` | Window, panels, controls, overlays and the outer shell |
| Text | `fg`, `muted`, `dim`, `accent_fg` | Primary, secondary, faint and on-accent text |
| Lines | `border`, `border_strong`, `focus` | Dividers, strong outlines and keyboard focus |
| Accent | `accent`, `accent_soft`, `accent_dim`, `button_bg` | Brand, selection, primary action and focus |
| Status | `danger`, `danger_soft`, `success`, `success_soft`, `warning` | Destructive, confirmation and caution states |
| Content | `link`, `wikilink`, `code_fg`, `code_bg`, `quote_bg`, `selection`, `active_line`, `match_bg`, `match_active_bg`, `row_active`, `code_block_bg` | Markdown and navigation semantics |

Rules:

- `accent` is for selection, focus, primary actions and brand marks. It is not
  a general highlight.
- `danger` is only for destructive actions and errors. `success` is only for
  confirmed outcomes. `warning` is only for caution and search matches.
- `link` styles link affordances only. `wikilink` distinguishes internal note
  links. Neither is used for chrome.
- Selection uses the accent at low opacity; it must remain distinguishable from
  the active line and search matches.
- Code colours belong to code. Syntax highlighting never leaks into chrome.

## Typography

Inter is the interface and prose face. OpenMono is the source and code face.
Both are bundled; no network font loading.

| Role | Size | Line height | Weight |
| --- | ---: | ---: | ---: |
| Interface | 13 px | 16 px | 440 / 530 / 670 |
| Markdown prose | 14 px (user) | 1.6x (user) | 440 |
| Source and code | 13 px | 20 px | 440 |
| H1 (Lora) | 54 px scaled | 65 px scaled | 400 |
| H2 | 20 px scaled | 30 px scaled | 600 |
| H3 | 14 px scaled | 21 px scaled | 670 |
| H4–H6 | 14 px scaled | 21 px scaled | 530 |

The user controls font size (12–28 px), line height (1.2–2.2) and reading width
(480–1600 px, default 696 px). The reading column shrinks to fit a split pane.
Headings and code share the user's scale so a note never mixes two typographic
systems.

Rules:

- One type scale per surface. Do not use an interface size to fake a heading.
- Use weight and spacing before adding a new size.
- Text is left-aligned; centred text is reserved for empty states and dialogs.
- Labels are sentence case. All-caps is reserved for compact badges.
- Truncate with an ellipsis at the trailing edge, and expose the full value on
  hover and keyboard focus.

## Spacing and geometry

The base rhythm is four logical pixels.

| Token | Value | Use |
| --- | ---: | --- |
| `SPACE_1` | 4 | Icon-to-label, tight pairs |
| `SPACE_2` | 8 | Control groups, row gaps |
| `SPACE_3` | 12 | Button padding, related groups |
| `SPACE_4` | 16 | Panel padding |
| `SPACE_5` | 20 | Section separation |
| `SPACE_6` | 24 | Empty states, dialog padding |
| `CONTROL_HEIGHT` | 32 | Buttons, inputs, icon buttons |
| `ROW_HEIGHT` | 28 | Navigation and list rows |
| `CONTROL_RADIUS` | 6 | Buttons, rows, inputs |
| `PANEL_RADIUS` | 10 | Panels, modals, cards |
| `PANEL_GAP` | 8 | Split-pane gap and sidebar resizer strip |
| `HEADER_HEIGHT` | 44 | Note header |
| `TAB_BAR_HEIGHT` | 36 | Tab strip |
| `STATUS_BAR_HEIGHT` | 24 | Status bar |
| `INSPECTOR_WIDTH` | 240 | Reading note context |
| `SIDEBAR_MIN_WIDTH` | 180 | Sidebar minimum |
| `SIDEBAR_MAX_WIDTH` | 480 | Sidebar maximum |
| `MIN_CONTENT_WIDTH` | 480 | Below this, the sidebar overlays |
| `PICKER_WIDTH` | 520 | Command palette and pickers |

Rules:

- Use the nearest token, not an arbitrary value.
- Controls that sit in a row share a height and a baseline.
- Rounded corners are 6 px for controls and 10 px for panels; never mix both on
  one element.
- The status bar may fade to 35% opacity for 900 ms after an edit, then return.
  It keeps `STATUS_BAR_HEIGHT`; only opacity changes, so the writing surface
  never moves.
- A layout change must not shift the caret or scroll position of the note.

### Default writing surface

Files and Search share one sidebar navigation row. The labelled Tools popup
contains Tags, Graph, Bookmarks, and Plugins; Settings stays directly visible.
The popup supports arrow keys, Home/End, Enter, and Escape, and Browse tags is
also available in the command palette. When Tags or Graph is active, the Tools
label names that view.

New workspace sessions start with backlinks closed. An explicitly saved open
or closed preference is restored unchanged. Focus mode keeps its existing
whole-window behavior.

## Iconography

Icons are embedded 16x16 SVGs drawn with `currentColor`, 1.4–1.5 px strokes,
rounded caps and joins. They are geometric and functional, not illustrative.

| Size | Use |
| ---: | --- |
| 14 px | Inline with 13 px text, tab affordances |
| 16 px | Navigation, toolbars, standard buttons |
| 20 px | Empty states and large affordances |

Rules:

- An icon-only button has a tooltip and an accessible label; the tooltip is not
  the only label.
- Pair an unfamiliar icon with text. Icons do not replace words in primary
  actions.
- Do not use colour alone to change an icon's meaning; pair status icons with a
  label or shape.
- The Nodus mark is the only brand illustration in chrome.

## Component states

Every interactive component defines these states:

| State | Treatment |
| --- | --- |
| Default | Surface and text tokens; no border unless the control needs one |
| Hover | `surface_hover`; cursor changes; no layout change |
| Pressed | `surface_2`; shorter than 120 ms; no bounce |
| Focused | A full-perimeter focus indicator at least 3:1 against adjacent colours; 1 px on standard controls, 2 px on large controls; never removed |
| Selected | `accent_soft` surface plus a check, marker or text weight change; not colour alone |
| Disabled | Reduced opacity, no pointer action, removed from tab order, reason explained where useful |
| Loading | Spinner or progress plus a text label; the control does not resize |
| Destructive | `danger` treatment and an explicit confirmation for irreversible actions |

Focus indicators must not change the size or position of the control. Reserve
the border or ring space in the default state. Hover and focus are independent:
a focused control does not lose its ring when the pointer enters, and a hovered
control does not fake focus.

## Motion

Interface motion is feedback, not decoration. State changes are instant or at
most 120 ms; nothing delays input, and no animation is required to understand a
state. The graph's living motion is opt-in, presentation-only, and follows its
own toggle (ADR 0003). Reduced-motion support is manual until GPUI exposes a
cross-platform signal.

There are no page transitions, carousels, parallax effects or ambient animation
in chrome.

## Platform behaviour

- **Window**: use the native title bar and window controls. The app does not
  draw fake traffic lights or window buttons. Double-click, drag, resize,
  maximise and system menu behaviour come from the platform.
- **Text**: IME composition, dead keys, selection, undo, redo, cut, copy, paste
  and word movement follow platform conventions. Custom rendering must not
  break them.
- **Dialogs**: use native file dialogs for opening, saving and choosing folders.
- **Keys**: `Cmd` on macOS, `Ctrl` elsewhere. Quit, close, preferences and
  window shortcuts use platform conventions. Alt+Arrow is not repurposed while
  it means word movement on a platform.
- **Focus**: Tab moves within a control group, F6 moves between regions, and
  Escape dismisses the topmost overlay. Focus is restored to the control that
  opened a dialog when it closes.
- **Context menus**: available from the keyboard as well as the pointer; arrow
  navigation, Enter to run, Escape to dismiss.
- **Navigation**: note history is available through keyboard commands and the
  palette. There are no browser back/forward buttons, breadcrumbs or page
  routes.
- **Appearance**: System follows the operating system; Light and Dark are
  explicit. The theme and colour scheme remain independent.
- **Diagnostics**: startup and crash events are allowlisted metadata. Never add
  note text, titles or workspace paths.

## Shortcut ownership

One chord, one owner. The focused editor owns typing commands; the window owns
workspace commands. When they collide, the workspace command moves rather than
relying on focus order.

| Action | Chord | Owner |
| --- | --- | --- |
| Bold, italic, inline code | `Ctrl/Cmd+B`, `Ctrl/Cmd+I`, `Ctrl/Cmd+Backtick` | Editor |
| Outdent, indent | `Ctrl/Cmd+[`, `]` | Editor |
| Undo, redo | `Ctrl/Cmd+Z`, `Shift+Z` | Editor |
| Toggle sidebar | `Ctrl/Cmd+Shift+B` | Window |
| Toggle backlinks | `Ctrl/Cmd+Shift+L` | Window |
| Focus mode | `Ctrl/Cmd+Shift+D` | Window |
| Graph | `Ctrl/Cmd+G` (Windows/Linux), `Cmd+Option+G` (macOS) | Window |
| Cycle theme | `Ctrl/Cmd+T` (Windows/Linux), `Cmd+Option+T` (macOS) | Window |
| Previous, next note | `Alt+←`, `Alt+→` (Windows/Linux), `Cmd+Option+←`, `→` (macOS) | Window |
| Find and replace | `Ctrl/Cmd+H` (Windows/Linux), `Cmd+Option+F` (macOS) | Editor |
| Word left, right | `Ctrl+←`, `Ctrl+→` (Windows/Linux), `Option+←`, `→` (macOS) | Editor |
| Line start, end | `Home`, `End` (Windows/Linux), `Cmd+←`, `→` (macOS) | Editor |

Rules:

- Never bind a workspace action to `Cmd+B`, `Cmd+I`, `Cmd+Backtick`,
  `Cmd+[`, `Cmd+]`, `Cmd+Z` or `Cmd+Shift+Z` while the editor uses them.
- On macOS, leave `Cmd+H`, `Cmd+M`, `Cmd+Q`, `Cmd+Space` and plain
  `Option+Arrow` to the system and native text behaviour.
- On macOS, `Cmd+Left` and `Cmd+Right` move to the line edge, not by word.
- A shortcut that cannot be shown on both platforms uses the palette label for
  the current platform, not a generic guess.
- Every command remains in the palette even when it has no direct chord.

## Focus mode

Focus mode removes the tab strip, sidebar, document header, backlinks strip and
status bar. The document panel is borderless and flush with the shell in every
mode — separation comes from surface tones, never a panel border or shell gap —
so focus mode changes only which chrome is shown. The app is not put into
operating-system fullscreen.

The mode is transient. Leaving restores the previous docked or overlaid sidebar
state, backlinks strip and tab strip. The sidebar can still be summoned as a
temporary overlay; selecting a note or pressing Escape dismisses the overlay,
and a second Escape leaves focus mode. The palette, quick switcher and tab
commands keep working. Turning the backlinks strip on leaves focus mode,
because the strip is chrome and never appears inside the mode.

## Empty workspace

The empty workspace fills the document area with a centered, bounded resume
surface. New note, Open a note, and enabled Templates actions stay together;
up to four existing recent notes provide direct return paths. The group scrolls
when the window is short, and actions wrap when it is narrow. With no active
document, the document toolbar and note plugin strip are hidden. Workspace counts
and command hints remain in the bottom status bar. Opening a document replaces
the resume surface immediately.

## Governance

1. Add a token to `theme.rs` before using a new value in a view.
2. Add a shared primitive to `components.rs` before writing a one-off control.
3. A new persistent panel needs a philosophy review: what it replaces, and why
   a palette command is not enough.
4. A visual change updates this document when it changes a rule, not when it
   merely uses one.
5. Run the relevant tests and a manual keyboard pass after shell changes.


## Figma workspace redesign

The sidebar identifies the workspace above Search notes and New note. Files and
full-text Search remain available; Tools retains all existing secondary views.
The existing backlinks toggle opens a right note-context panel in Reading mode
when the document area is at least 860 px wide. It combines a clickable outline
from the cached reading document with up to four backlinks and Discover mentions.
Smaller windows retain the original bottom strip and searchable outline modal.
Focus mode hides both presentations, and saved visibility preferences are preserved.

Settings uses a single scrollable column with section navigation on wide windows.
The navigation disappears in compact windows; all controls remain in reading order.
Lora is bundled under the SIL OFL alongside Inter and OpenMono. Source text remains
monospaced; display headings apply only to Reading and Live Preview.

The website uses warm paper, forest actions, a gold secondary download action,
and the five-node constellation. Existing interactive demos expand on demand.
Download metadata and help routes retain their existing sources of truth.
