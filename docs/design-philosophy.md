# Nodus design philosophy

This document is the standard every interface change is judged against. It is
normative for the Nodus desktop app. The website may share the brand, but it is
not bound by the desktop keyboard and native-behaviour rules.

Nodus is not trying to look like Obsidian, Linear or Zed. The aim is a distinct,
cohesive, fast, native, content-first application with its own identity.

## Non-negotiables

Four requirements sit outside the precedence hierarchy. No principle, deadline
or visual preference can justify violating them.

**Accessibility.** Every action is reachable from the keyboard, focus is always
visible, text and controls meet the contrast targets in
[the design system](design-system.md), status is never conveyed by colour alone,
and motion is never required to understand or operate the app.

**Correctness.** Markdown stays the source of truth, unknown Markdown and
frontmatter survive unrelated edits, and a conflict is surfaced rather than
guessed at.

**Privacy.** Nodus is local-first. Diagnostics contain allowlisted metadata,
never note text, note titles or workspace paths. There is no telemetry and no
account requirement.

**Data integrity.** Writes are atomic, conflicts never resolve silently, deletion
goes through trash, and recovery copies are created when current disk content
may differ from the edit in memory.

A fast application that loses a note is a failure. A beautiful screen that a
keyboard user cannot operate is a failure. These are gates, not trade-offs.

## The five principles

### 1. Native first

Nodus behaves like a native desktop application. The interface is drawn by GPUI,
so "native" means platform behaviour, not platform widgets: the native title
bar and window controls, the operating system's IME and dead keys, standard text
selection and undo, native file dialogs, the platform's keyboard conventions,
system appearance and display scaling, and ordinary quit and window shortcuts.

It rules out: a web view, browser navigation as the primary model, breadcrumbs
as primary navigation, in-app pages and routes, hamburger menus, hover-only
actions, and fake controls that ignore what the operating system does. A custom
control is allowed when it still behaves the way the platform has trained people
to expect.

Review question: would this feel wrong in a native editor, and does every
platform convention still work?

### 2. Content first

The note is the interface. Chrome exists to reach notes and then get out of the
way. Content means the active note's text in Source mode, Live Preview and
Reading mode, including its images and embedded files. Chrome means the sidebar,
tab strip, status bar, inspectors, toolbars, dialogs and transient overlays.

Chrome earns its pixels. The note occupies the majority of the window at the
default size. Opening or switching to a note focuses the editor. The status bar
may become visually quiet while typing, but it never changes height, so the
writing surface never jumps.

It rules out: a home dashboard, statistics in the writing surface, decorative
chrome, onboarding carousels, and any persistent panel that cannot explain what
it does for the note.

Review question: while the user is writing, what on screen is not the note, and
can it disappear or become quieter?

### 3. Keyboard first

Every action is reachable without a pointer. Every command appears in the
command palette and shows its shortcut when one exists. Every interactive
control is reachable with Tab or F6. Direct shortcuts are reserved for the small
set of actions used every day. Hover information has a focus equivalent, and
tooltips are never the only label.

Workspace and editor shortcuts must not fight. When the same chord has two
meanings, the editor context owns typing commands and the workspace command
must move or be reachable through the palette.

It rules out: mouse-only actions, focus traps, invisible tab stops, hover-only
information, conflicts left to context order, and commands that exist only in a
menu.

Review question: can this be done with the keyboard, is focus visible, and does
it conflict with an existing chord?

### 4. Minimal but powerful

Minimal describes the default surface, not the capability count. Nodus can keep
graphs, daily notes, bookmarks, backup, plugins and project views, but they wait
behind the palette or a contextual entry point until the user needs them.
Complexity is revealed progressively.

New persistent panels are the most expensive UI a feature can add. A feature
gets one primary entry point plus the palette; a new persistent panel must
replace or fold into an existing one. Settings are grouped and collapsed rather
than spread across the writing surface. There are no Simple and Advanced
personas: the app has one surface that reveals depth on demand.

It rules out: a home dashboard, feature tours, permanent sidebars per feature,
settings shown while writing, and modes that split the product into two things
to test.

Review question: how many default pixels does this occupy, and which existing
pixels can it replace?

### 5. Performance as a feature

Speed is part of the product, not an optimisation pass. Windows opens from the
persisted session before a workspace scan completes. Scrolling stays fluid in
long notes. A keystroke never waits on disk, network or a full-document copy.
Lists that can grow are virtualised.

**Invariants** (enforced in review): no filesystem or network work on the UI
thread; the first window appears before the workspace scan; keystrokes do not
clone the whole note; long lists are virtualised.

**Release budgets** (checked before a release): first
frame under 500 ms; a 10,000-note workspace interactive under 2 s; reading a
note from disk under 20 ms; opening a note to a usable caret under 100 ms;
first search results under 150 ms; typing frame time at the 95th percentile
under 16 ms. The reference machine is a four-core x86-64
laptop with 16 GB of RAM, an SSD, integrated graphics and a 1280x820 window,
running a release build. Budgets are adjusted only with recorded evidence.

Startup instrumentation is allowlisted metadata: phase timings, note counts and
platform facts. It never records note text, note titles or workspace paths.

Review question: what is the budget, what did this cost on a 10,000-note
workspace, and is any of it on the UI thread?

## Precedence

When two principles conflict, the higher one wins:

**Non-negotiables > Content > Performance > Keyboard > Native > Minimal.**

Content and performance are pass/fail gates: nothing ships that steals attention
from the note or makes writing feel slow. Keyboard, native and minimal shape the
solution after those gates pass. Minimal is last because minimalism yields to
accessibility and platform expectations.

Examples:

- A custom-drawn tab strip keeps chrome to one row (content over native), but
  the native title bar, dragging, zoom, maximise and window controls stay.
- No first-run shortcut overlay (content over keyboard); the palette and F1
  teach shortcuts on demand.
- Background prefetching adds code (performance over minimal) because it keeps
  the note responsive.
- A native context menu adds commands (native over minimal) because people
  expect right-click to work.
- A focus ring is always visible (keyboard over minimal) even when it adds a
  border that would otherwise be unnecessary.

## Focus mode

Focus mode is a transient whole-window layout that hides the tab strip, sidebar,
status bar and other persistent chrome so only the note remains. Leaving focus
mode restores the previous layout exactly, including whether the sidebar was
open or overlaid. Focus mode is not persisted across launches and is not the
operating system's fullscreen mode.

It is fully operable from the keyboard. The toggle has a direct chord, Escape
leaves the mode after any modal has closed, and the palette, quick switcher and
tab commands continue to work. Summoning the sidebar while in focus mode shows
it as a temporary overlay and returns to the note when dismissed, without
leaving focus mode.

## Note navigation history

Back and forward navigation history is preserved as behaviour. It is available
through keyboard commands and the command palette. There are no browser-style
back and forward buttons, no breadcrumb bar, and no page history UI. Navigation
is part of the note workflow, not a browser metaphor.

## Anti-goals

- No home dashboard or launch screen that stands between the user and a note.
- No unnecessary persistent panels.
- No decorative animation. Motion is limited to state feedback, and the graph's
  optional living motion is presentation only.
- No additional interface complexity in the name of power.
- No browser navigation chrome, web-view idioms or in-app routes.
- No imitation of another product's identity.

## Review checklist

1. Which principle does this change serve?
2. Does it violate accessibility, correctness, privacy or data integrity?
3. If principles collide, does the higher principle win?
4. Does it fit the performance invariants and budgets?
5. Does it add default pixels, a persistent panel or a shortcut conflict?
