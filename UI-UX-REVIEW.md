# Native workspace design review

## Product and journeys

Nodus serves people who write and connect Markdown notes in folders they own.
The primary loop is open a workspace, find or create a note, write, follow links,
and return to the same context. Recovery and transparent save status support
trust; source, live preview, and reading modes serve different writing tasks.
Secondary workflows include daily notes, bookmarks, graph exploration, search,
properties, project views, backups, history, and developer references.

Review method: source inspection of the root renderer, shared primitives, editor,
navigation, pickers, menus, settings, graph, reading view, and feature panels.
This is an engineering inspection, not user research or an observed usability
study. Do not infer task completion rates or measured performance from it.

## Direction

Keep the note as the primary surface. Use the existing charcoal and amber brand,
system UI typography, and the user's configurable editor typography. Amber marks
an action or selection; it should not fill every selected result. Separate
navigation from content with surface hierarchy and a single boundary. Use short,
sentence-case labels and preserve the glossary's workspace and note language.

The existing palettes remain available. Default dark colors include charcoal
`#171819`, amber `#F5B64C`, and warm neutral text. The light palette retains its
paper surface with darker amber for readable primary actions. Theme colors and
shared geometry live in `src/app/theme.rs`: 32 px controls, 30 px explorer rows,
5 px control corners, 8 px panel corners, 4/8/12 px spacing, 16 px panel padding,
and 520 px search pickers. UI headings remain modest; no display font, gradients,
or entrance animations are introduced.

```text
workspace / history       active note path             modes / commands
navigation | notes       | open tabs (horizontal scrolling)
           | search     | Markdown content               | backlinks
           | tags       |                                |
workspace counts                                  cursor / words / save
```

## Screen and feature decisions

| Surface | Finding and decision |
| --- | --- |
| First launch | Preserve folder preview and explicit creation. Remove decorative framing from the shared empty-state mark; place recent workspace paths below names. |
| Activity rail | Icons alone require learned knowledge. Label Files, Search, and Tags while expanded; retain the compact collapsed rail. Keep graph, bookmarks, and settings. |
| Explorer | Preserve virtualization, context menus, filtering, and safe move previews. Increase row height and text contrast; use a restrained selected surface. |
| Header | Preserve history and all three writing modes. Expose Commands directly, keeping secondary operations in the existing menu. |
| Tabs | Hidden overflow makes open notes inaccessible by pointer. Permit horizontal scrolling, bound long titles, prevent tabs shrinking, enlarge close targets. |
| Source and live preview | Preserve editing, IME, undo, source mapping, find, and autosave. Avoid replacing the editor in a shell redesign. |
| Reading and split panes | Preserve reading navigation, task actions, persistent context, and independent buffers. Manual small-window and long-note checks remain necessary. |
| Sidebar search | Keep the search field visible and scroll results independently. Add a useful no-results message. |
| Quick switcher | Preserve fuzzy path matching and duplicate-title paths. Remove redundant selected badge and saturated selection fill. |
| Commands | Preserve workspace prerequisites, arrow navigation, Enter, and Escape. Use the same picker geometry and selection rules. |
| Workspace search | Preserve query operators, highlights, pending feedback, and keyboard selection. Align picker appearance and add page navigation. |
| Find and replace | Preserve match counts and replace safety. Share dialog geometry with search pickers. |
| Context menus | Preserve keyboard selection, edge snapping, destructive emphasis, and focus return. Match shared panel corners and control height. |
| Settings | Preserve persisted themes, editor controls, and recovery access. Shared buttons and text fields adopt common geometry and feedback. |
| Backlinks and mentions | Preserve relationship discovery and destination confirmation. Share feature-panel treatment; avoid introducing new navigation layers. |
| Graph | Preserve local/global exploration, bounded rendering, cached graph construction, and user-triggered sound. No performance claim without profiling. |
| Daily notes | Preserve calendar, templates, unfinished tasks, and revision-aware edits. Retain existing feature organization. |
| Bookmarks and resume | Preserve workspace-scoped shortcuts and source-derived context. They remain secondary to the writing loop. |
| Properties and project board | Preserve the deliberately limited frontmatter model and existing workflows. No general YAML rewrite. |
| Recovery, conflicts, history, rename | Preserve every data-safety decision and preview. Shared controls improve consistency without removing confirmations. |
| Backups and developer tools | Keep secondary operations discoverable through Commands. Preserve destination verification and source references. |
| Modals | Bound the wrapper to the available window and provide overflow access for oversized content. This is a fallback, not a complete responsive reflow. |
| Status and notifications | Make small default-theme status text more readable. Preserve error, unsaved, conflict, and update states. |

## Interaction and accessibility

Shared controls now have press feedback as well as hover feedback. Picker hover
preserves the selected foreground/background pairing; previously a dark selected
foreground could remain when hover replaced its bright background. Search,
commands, and note switching accept Page Up/Page Down in addition to arrows.
Shared buttons and fields now participate in native tab order, with visible focus
feedback and GPUI Enter/Space activation. F6 and Shift+F6 enter control navigation;
Tab and Shift+Tab traverse controls. Dialog traversal wraps within the dialog,
and Escape returns to the active editor. Hover-only explorer actions are visible
when focused. Existing editing and menu shortcuts remain in place. Text fields retain their focus border and use readable
placeholder text. A contrast test checks default-palette body, muted, secondary,
and primary-button text against their intended surfaces at 4.5:1.

Known gaps: custom feature controls are not all tab stops, and screen-reader
announcements need dedicated work against GPUI's supported APIs. Native focus
traversal needs broader interaction testing. Alternative palettes have contrast
coverage for main text and primary buttons, but not every semantic color/surface
pairing. Graph motion still needs a reduced-motion preference.
No new animation was added. Horizontal scrolling is a tab overflow fallback;
automatic reveal of a keyboard-selected offscreen tab still needs verification.

## Verification and acceptance

Verification on Windows GNU: strict Clippy and the locked desktop build passed.
The final locked all-target test run passed 264 tests, with 3 intentionally ignored.
It was run with `-j 1` after parallel Windows linking caused resource pressure.
Formatting was applied to the combined working tree. Concurrent source edits
mean these results describe the source snapshot compiled by each command. The contrast regression is meaningful coverage for the palette change;
visual component snapshots are unavailable in the repository.

Manual acceptance should use a disposable workspace at 1280×820 and 900×600,
with default light and dark themes: first launch; long workspace paths; empty
workspace; many tabs; long titles; search with many/no results; keyboard picker
selection and paging; all writing modes; splits; graph; settings; backup busy
state; rename preview; conflict and recovery. Check 125–200% display scaling.
Do not use personal notes for visual fixtures.

Native source-mode captures were inspected in both Nodus and Light themes at
normal and compact window sizes. They exposed corrupted title punctuation and
an over-wide explorer. Those were corrected, the system font was explicitly
applied at the root, and a layout regression test now checks that the explorer
shrinks to preserve note space without changing its saved width. Captured files
are local artifacts under `marketing/ui-review/`.

The temporary isolated preview used its own state file and disposable notes.
Subsequent overlay captures could not be obtained reliably: the earlier files
named as command-palette captures actually showed the editor, and the newer
preview process did not expose a capturable window. Therefore command-palette,
settings, reading-mode, and final focus behavior have no rendered sign-off.

## Quality assessment

Scores are provisional design/code-review judgments, not measured usability
results. They are deliberately below a release-quality visual sign-off until
the native acceptance matrix is exercised.

| Category | /10 | Evidence and limit |
| --- | ---: | --- |
| Visual quality | 7 | Light/dark native source-mode captures inspected; typography and title issues corrected afterward, with final overlays still unverified. |
| Consistency | 7 | Shared control/picker geometry adopted across main workflows; legacy panel details remain. |
| Usability | 7 | Scrollable search and tabs address concrete access problems; no user study. |
| Discoverability | 7 | Labeled primary navigation and visible Commands; some rail actions remain icon-only. |
| Information hierarchy | 8 | Note stays central, secondary operations remain in menus, paths are subordinate to names. |
| Interaction quality | 7 | Press feedback, stable selected hover, page navigation; complete pointer testing pending. |
| Accessibility | 6 | Contrast tests, visible control focus, tab traversal, dialog containment, and F6 actions implemented; screen readers and complete custom-control coverage remain unverified. |
| Responsiveness | 7 | Adaptive explorer width, bounded modal overflow, and tab scrolling; custom panels do not all reflow. |
| Performance | 7 | Existing explorer virtualization and graph caching retained; no timing or memory measurements. |
| Native feel | 8 | GPUI rendering, system typography, compact controls, native folder workflows retained. |
| Power-user experience | 8 | Existing actions preserved; page navigation in three pickers, F6 control traversal, and Escape return to writing added. |
| Product personality | 8 | Existing amber/charcoal identity and plain-folder model retained without decorative styling. |

This change establishes the shared shell and component direction. It does not
claim that every feature has been reworked or every platform visually validated.
