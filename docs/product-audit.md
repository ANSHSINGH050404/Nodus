# Product audit and search improvement

## Product and architecture

Nodus serves people organizing local Markdown knowledge, including developers
connecting notes to source files. Its core loop is opening a folder, editing
notes, connecting them with WikiLinks, and retrieving them with search,
backlinks, tags, and graphs. Git provides optional remote synchronization.
There is no account service, billing integration, relational database, or
organization model. These require product decisions beyond the current scope.

The knowledge core contains filesystem operations, text buffers, indexes,
recovery snapshots, frontmatter projections, and developer references. GPUI
entities own editor buffers and text inputs. The root view in `src/app/mod.rs`
owns workspace runtime, tabs, overlays, action handlers, and subscriptions.
Session metadata lives outside the workspace in the OS configuration directory.
Markdown remains the source of truth. No migration is needed for these changes.

## Priorities

| Priority | Finding | Value, effort, and risk | Status |
| --- | --- | --- | --- |
| 1 | Search rows advertise clicks and arrow navigation without handlers | High retrieval value; small, bounded change | Implemented |
| 1 | Old search results remain selectable during debounce | Prevent opening a result from an obsolete query; low effort | Implemented |
| 1 | Duplicate note titles lack folder context | High value for larger workspaces; low effort | Implemented |
| 2 | Search cannot constrain title or path, exclude text, or match phrases | Useful for project vaults; moderate parsing effort | Implemented with core tests |
| 2 | Search silently ignores terms after the eighth | Incorrect matches; low effort | Removed truncation |
| 2 | Full-text search and lazy index construction run synchronously in UI callbacks | Large vault responsiveness; moderate concurrency risk | Deferred |
| 2 | Quick switcher also renders pointer rows without click handlers and advertises arrows | Common navigation workflow; requires separate selection/filter review | Deferred |
| 3 | Large root view combines many workflows | Maintenance risk; split along existing workflow modules incrementally | Deferred |
| 3 | Themes offer several dark palettes but no light palette | Daylight usability; needs visual validation across all controls | Deferred |
| 3 | Architecture document layout refers to old module paths | Contributor navigation; low effort | Corrected |

## Delivered behavior

Search accepts a typed query containing ordinary terms, excluded terms, title
filters, and path filters. Conditions combine with AND. Unknown operators stay
literal, empty operators are ignored, and unfinished quotes remain searchable
while typing. No external service or dependency is involved.

The search modal supports click selection, bounded arrow navigation, and
scrolling the selected row into view. Editing a query clears old results
immediately and shows a pending message. Dismissing the modal invalidates
pending debounce callbacks and restores root focus. Result paths and syntax
help make filtering discoverable.

## Verification scope

Core tests cover retrieval, ranking, snippets, updates, Unicode, limits, phrases,
combined filters, exclusions, normalized paths, incomplete syntax, and queries
longer than eight terms. Application compilation checks GPUI API compatibility.
Visual appearance, native focus behavior, clicks, and arrow-key routing still
require an interactive desktop pass. Compilation alone does not verify them.

Before a production release, also profile large vault searches and exercise
onboarding, recovery, external edit conflicts, Git failures, and keyboard-only
workflows on each supported operating system. This increment does not establish
production readiness for the entire application.

Commands executed on Windows during this increment:

- `cargo test --locked search::tests --lib`: 15 search tests passed.
- `cargo test --locked --all-targets`: 113 tests passed; two benchmarks ignored.
  The first sandboxed run failed on the existing history test's OS data-directory
  write. The rerun with filesystem access passed.
- `cargo check --locked --all-targets`: passed.
- `cargo clippy --locked --all-targets -- -D warnings`: passed after removing
  an existing needless borrow in the sidebar search callback.
- `cargo fmt --check`: passed after formatting existing drift in the root view,
  update module, and benchmark file.
- `cargo build --locked`: debug build passed.
- `git diff --check`: passed.

Cargo reports an upstream future-compatibility warning for
`proc-macro-error2` 2.0.1. Release builds and interactive desktop validation
were not performed.
