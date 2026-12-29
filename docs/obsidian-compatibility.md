# Obsidian compatibility work

Nodus remains a native Rust/GPUI application whose workspaces are ordinary
Markdown folders. The target is familiar note-taking workflows and compatible
files. Installing development tools does not establish feature parity.

## Current workflow coverage (0.4.14 source, 2026-12-25)

This table describes shipped behavior, not cross-platform certification. The
[README](../README.md) is the user-facing feature guide; the
[architecture](architecture.md) and [ADRs](adr/) define scope. Windows interaction
results below are historical and do not certify the redesigned 0.4.14 interface.
macOS and Linux native interaction remains unverified in this review.

| Workflow | Current support | Limitation or follow-up |
| --- | --- | --- |
| Plain Markdown folders | Scan, atomic writes, conflicts, history, recovery, verified backups | No workspace metadata or persistent database index |
| Navigation | Explorer filtering, split panes, heading outline, WikiLinks, aliases, duplicate-target chooser | Nested headings [#38](https://github.com/ANSHSINGH050404/Nodus/issues/38); block references [#39](https://github.com/ANSHSINGH050404/Nodus/issues/39) |
| Retrieval | Terms, phrases, exclusions, title/path/tag filters, saved searches and ranked paging | Boolean groups [#45](https://github.com/ANSHSINGH050404/Nodus/issues/45) |
| Reading mode | Tasks, local images, note embeds, callouts, math, tables, Find and chunk loading | No Live Preview note embeds; nested navigation remains incomplete |
| Editing | Source mode, inline Live Preview, undo, autosave, literal Find and Replace | Find options [#33](https://github.com/ANSHSINGH050404/Nodus/issues/33) and regex [#34](https://github.com/ANSHSINGH050404/Nodus/issues/34); no block WYSIWYG |
| Data-only templates | Markdown and a manifest under OS config `Nodus/extensions/`; substitutions and preview | No executable extension code; see README template format |
| Built-in plugins | Word Count, Writing Prompt, Calendar, Tasks, Kanban, Advanced Templates | Bundled Rust implementations only; installed per device and enabled per workspace; editing needs separate opt-in |
| Plugin editing | Tasks, Kanban and Advanced Templates use normal undo, recovery and autosave | Editable notes up to 80 KiB outside split mode; no third-party executable plugins or Obsidian JavaScript API |
| Session and appearance | OS-side state, cursor/scroll positions, per-tab modes, themes and typography | Native keyboard, screen-reader and scaled-window verification [#46](https://github.com/ANSHSINGH050404/Nodus/issues/46), [#47](https://github.com/ANSHSINGH050404/Nodus/issues/47), [#48](https://github.com/ANSHSINGH050404/Nodus/issues/48) |
| Other formats and sync | Attachments stay ordinary files; user-configured Git sync | No `.canvas`/`.base` editing or Obsidian Sync compatibility claim |

Built-in plugins and data-only templates are separate facilities. Neither loads
third-party executable code. Unknown Markdown and frontmatter must survive
unrelated edits verbatim. Remaining correctness and performance work is tracked
in [#64](https://github.com/ANSHSINGH050404/Nodus/issues/64).

## Historical tooling and verification (pre-0.4.14)

The following increment notes are retained as historical evidence. Their test
counts, feature gaps and interaction results apply to those increments only.

### Rust Anything setup

[Rust Anything](https://github.com/erkamyaman/rust-anything) migrates supported
source languages to Rust and compares recorded behavior with a port. Nodus's
desktop source is already Rust, so `rust-anything analyze ./src --json` reports
zero supported source files and zero migration units. Its default `ts` language
label does not mean Nodus is TypeScript. The website is a separate application
and is not part of this migration.

Version 5.1.0 is pinned for reproducible developer setup:

```powershell
./scripts/setup-rust-anything.ps1
./scripts/check-rust-anything.ps1
```

Setup installs the Windows CLI through npm and registers its MCP server and
bundled skill for Codex. It preserves other Codex settings and creates a config
backup. The MCP server and skill become available after restarting Codex; the
CLI can be used immediately. The configuration lives in the user's Codex
directory, not in Nodus or its Cargo dependencies.

`doctor` also checks other detected agents and optional source-language runtimes.
The project check requires Cargo and the Codex MCP/skill configuration. It does
not install unrelated runtimes or configure other agents.

The tool is available for future migrations from an actual reference source
module. No Obsidian source module or executable recording was supplied here.
No migration bridge, behavioral recording, or `gate` parity result exists for
Nodus. GPUI interaction and Markdown compatibility require their own tests.

### Historical compatibility priorities

| Workflow | Current implementation | Next verification or gap |
| --- | --- | --- |
| Existing Markdown folders | Workspace scan, source editing, atomic saving, recovery | Test representative fixtures across operating systems |
| Folder navigation | Click expansion/collapse and note opening verified on Windows | Keyboard tree navigation and contextual menus |
| Explorer filtering | Full-tree filename search reveals collapsed branches and preserves ancestor paths; match, no-match, and clearing verified on Windows | Larger workspace profiling and other platforms |
| Links and discovery | Clickable WikiLinks with display labels, frontmatter alias resolution, duplicate-name chooser, top-level heading jumps, backlinks, tags, graph | Nested-heading/block navigation and block references |
| Workspace search | Terms, phrases, exclusions, title and path filters | Obsidian's `file:`, `content:`, boolean expressions, and other operators differ |
| Reading view | Parsed Markdown, editable tasks, WikiLinks, read-only note embeds, local images, foldable callouts, native math, table alignment, find highlighting, and chunked load more past the initial 500 lines | Live Preview embeds and richer embeds |
| Editing | Source buffer, inline Live Preview, undo, autosave, find/replace, per-pane split tabs with a resizable divider, and independent pane focus | Block WYSIWYG |
| Configuration | Local session state with cursor/scroll restore, full Settings UI, persisted theme/typography, and light/system themes | Per-platform visual validation and richer per-workspace settings |
| Extensions | Data-only templates | No Obsidian JavaScript plugin compatibility |
| Canvas and Bases | Ordinary attachments can remain on disk | No editing support for `.canvas` or `.base` files |
| Sync | User-configured Git sync | No compatibility claim for Obsidian Sync |

Prioritize reading-view correctness, navigation, and file compatibility before
expanding the plugin or sync surface. Each slice needs core regression tests
and a native interaction check. Preserve unknown Markdown and frontmatter
verbatim when saving.

## References

- [Obsidian search](https://help.obsidian.md/Plugins/Search) documents its query
  language. Nodus supports only the subset described in its README.
- [Obsidian basic formatting](https://help.obsidian.md/Editing+and+formatting/Basic+formatting+syntax)
  provides a behavior reference for future Markdown fixtures.

These documents describe intended behavior; they are not proof that Nodus
matches it. Do not label this application a complete Obsidian clone until the
remaining workflows have been implemented and verified.

### Historical verification for the Rust Anything increment

- `scripts/setup-rust-anything.ps1` succeeded, including a repeated setup with
  unchanged Codex entries. The original Codex config was backed up by the tool.
- `scripts/check-rust-anything.ps1` passed for version 5.1.0, Cargo, Codex MCP,
  and the installed skill. An MCP initialize/tools-list exchange also succeeded.
- `cargo test --locked --all-targets` passed 119 tests; two benchmarks remain
  ignored. Three new tests cover recursive explorer filtering.
- `cargo clippy --locked --all-targets -- -D warnings`, `cargo fmt --check`,
  `cargo build --locked`, and `git diff --check` passed.
- Native Windows interaction checked matching, no-match feedback, and clearing
  the file filter in `D:\Ansh` without editing notes.

Cargo still reports the upstream `proc-macro-error2` future-compatibility warning.
These checks do not establish full Obsidian parity or release readiness.

## Parsed reading view increment

Reading view now has a pure document model and a separate GPUI renderer. The
editor caches parsed documents and invalidates the cache on edits and reloads.
The existing 500-source-line limit remains; unfinished fenced code retains its
visible text at the cutoff. No dependencies or file migrations were added.

The native check exposed two pre-existing source-editor defects. It had no
registered GPUI input handler, and mouse hit testing omitted the editor's
viewport origin. Input registration and coordinate translation now follow the
installed GPUI APIs, including nearest-character hit testing at line ends.
These fixes are necessary for the source/reading loop.

Core tests cover Markdown structures, escaping, Unicode, images, frontmatter,
truncation, and local-link path handling. Native Windows checks use a separate
fixture workspace to exercise formatting, local image rendering, a Markdown
note link with a percent-encoded space, source typing and autosave, and reload
refresh. Notes in `D:\Ansh` are not edited by these checks.

At this historical increment, tasks and WikiLinks were still read-only/literal.
Subsequent increments below supersede those limits. Raw HTML stays literal;
remote images and table editing remain unsupported. Cross-platform visual
behavior and full IME composition have not been verified.

Verification passed 129 tests (including ten new parser/link tests), Clippy
with warnings denied, formatting, the debug build, and diff checks. Two existing
benchmarks remain ignored. The Rust Anything MCP analyzer was called after
the restart and still reports no migration units for this Rust codebase.

## Reading actions increment

WikiLinks use pulldown-cmark's installed WikiLink extension, keeping code and
escaped syntax literal. The existing note index remains the resolution source.
Ambiguous names show a path chooser; missing targets show an error. Navigation
keeps reading mode, and a scroll handle targets top-level rendered headings.
Markdown fragments support percent encoding and simple hyphenated heading names.
Headings beyond the preview limit or inside nested blocks are reported as absent.

Task markers retain original byte ranges even after stripping frontmatter for
display. Toggling validates the rendered buffer revision and expected marker,
then replaces one ASCII character through the existing buffer, undo, indexing,
autosave, and history pipeline. File conflicts block task toggling. Reading-view
undo/redo bindings apply when the reading surface has focus, preserving source
editor key handling.

At this historical increment, Live Preview, callouts, and math were still
unimplemented; the integrated increment below adds them. Block links,
frontmatter aliases, and note transclusion remain unsupported.

This increment passed 135 tests, Clippy with warnings denied, formatting, and
the debug build. Native Windows checks verified one-marker autosave, keyboard
undo/redo restoring exact source, missing-note feedback, pointer and keyboard
selection of duplicate notes, and heading navigation across changing backlinks
panel sizes. The heading check caught and corrected a minimal-scroll alignment
problem by using top-of-item scrolling. Test notes lived outside `D:\Ansh`.

## Integrated Live Preview, callouts, and math

Live Preview projects inactive inline syntax without changing Markdown bytes.
Active and selected lines reveal source; workspace sessions remember the mode.
Callouts support custom types, nested content, titles, and optional folding.
Tasks preserve source offsets and keep expanded callouts open after an edit.
Native background math rendering supports inline and display expressions with
theme-aware images, bounded parsing/concurrency/cache sizes, and visible errors.

This is inline Live Preview, not block WYSIWYG: callout widgets and typeset math
render in Reading mode. Math is limited to 64 expressions per document preview,
4,096 source bytes per expression, and bounded image dimensions. Unsupported
TeX commands retain visible source and error feedback. The existing 500-line
Reading preview limit still applies.

Verification: `cargo test --locked --all-targets` passed 148 unit tests and one
integration workflow test; two existing benchmarks were ignored. Formatting,
Clippy with warnings denied, the locked debug build, and diff checks passed.
Windows fixture checks verified syntax hiding, inline/display formulas, invalid
math feedback, folding, callout-task autosave without collapse, WikiLink
navigation, and Live Preview restoration after restart. Full IME composition,
other platforms, and the Windows installer build were not exercised.

## Frontmatter aliases and Reading note embeds

WikiLinks resolve through the workspace link index in a fixed order: exact
workspace-relative path, path without extension, case-insensitive note title,
then a simple frontmatter alias. Aliases come from the supported top-level
`aliases` property and the legacy `alias` property, accepting plain text
values and simple lists with Unicode and case-insensitive matching. Unsupported
YAML such as anchors, tags, block scalars, nested mappings, and malformed
escapes is ignored. Ambiguous aliases use the existing duplicate-name chooser
and stay in unresolved-link health reports; unrelated property edits preserve
the original alias text byte-for-byte. Renaming a note rewrites links that
resolved through its aliases while leaving its frontmatter aliases intact.

Reading mode renders read-only `![[Note]]` and `![[Note#Heading]]` note embeds,
including alias targets. Heading embeds show the matching top-level heading and
its subsection. Every rendered embed has an **Open note** action; duplicate
titles offer the candidate paths, and missing notes, missing headings, cycles,
depth overflow, and unavailable sources show fallback text. Recursion is capped
at 8 nested levels below the host, with cycles detected against the ancestor
stack first. Embedded task checkboxes are display-only, links and images resolve
relative to the embedded note, and viewing an embed does not modify either file.
Frontmatter is hidden in embedded previews. Existing WikiLink image embeds and
escaped `\![[...]]` literals keep their previous behavior.

Verification: `cargo test --locked --all-targets` passed 315 library tests and
28 tests across the updater and integration suites; four existing ignored tests
remain. `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`,
`cargo build --locked --bin nodus`, and `git diff --check` passed. New core and
integration tests cover alias resolution, collisions, updates, removal, Unicode,
unsupported YAML, rename behavior, and verbatim frontmatter preservation, plus
embed parsing, nested embeds, cycles, duplicate titles, missing headings and
sources, the depth limit, image-embed preservation, and embedded-relative paths.
Native GPUI interaction for embeds was not re-checked in this environment.
