# Obsidian compatibility work

Nodus remains a native Rust/GPUI application whose workspaces are ordinary
Markdown folders. The target is familiar note-taking workflows and compatible
files. Installing development tools does not establish feature parity.

## Rust Anything setup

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

## Compatibility priorities

| Workflow | Current implementation | Next verification or gap |
| --- | --- | --- |
| Existing Markdown folders | Workspace scan, source editing, atomic saving, recovery | Test representative fixtures across operating systems |
| Folder navigation | Click expansion/collapse and note opening verified on Windows | Keyboard tree navigation and contextual menus |
| Explorer filtering | Full-tree filename search reveals collapsed branches and preserves ancestor paths; match, no-match, and clearing verified on Windows | Larger workspace profiling and other platforms |
| Links and discovery | Clickable WikiLinks with display labels, duplicate-name chooser, top-level heading jumps, backlinks, tags, graph | Frontmatter alias resolution, nested-heading/block navigation, note transclusion |
| Workspace search | Terms, phrases, exclusions, title and path filters | Obsidian's `file:`, `content:`, boolean expressions, and other operators differ |
| Reading view | Parsed Markdown, editable task markers, WikiLink and Markdown navigation, and local images | Callouts, math, table alignment, and richer embeds |
| Editing | Source buffer, undo, autosave, find/replace, split panes | Live Preview and reliable shared editing state between panes |
| Configuration | Local session state and several dark themes | Settings UI, persisted theme/editor preferences, light theme |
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

## Verification for this increment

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

Reading-view task markers are read-only, raw HTML stays literal, regular
WikiLinks remain literal, and heading fragments currently open their note
without scrolling. Live Preview, math, callouts, remote images, and editing
tables remain future work. Cross-platform visual behavior and full IME
composition have not been verified.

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

Live Preview, callout rendering, math typesetting, block links, frontmatter
aliases, and note transclusion remain unimplemented. This increment does not
claim complete Obsidian compatibility.

This increment passed 135 tests, Clippy with warnings denied, formatting, and
the debug build. Native Windows checks verified one-marker autosave, keyboard
undo/redo restoring exact source, missing-note feedback, pointer and keyboard
selection of duplicate notes, and heading navigation across changing backlinks
panel sizes. The heading check caught and corrected a minimal-scroll alignment
problem by using top-of-item scrolling. Test notes lived outside `D:\Ansh`.
