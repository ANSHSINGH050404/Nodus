# Contributing to Nodus

Thanks for helping improve Nodus. Nodus is a native Rust/GPUI Markdown app, and
contributions are released under the [MIT License](LICENSE).

## Before you start

- Search existing issues and discussions before opening a new one.
- Open an issue for non-trivial changes so the approach can be agreed first.
  Small fixes, documentation, and tests can go straight to a pull request.
- Use the bug report template for reproducible problems and the feature request
  template for proposals. Report vulnerabilities privately as described in
  [SECURITY.md](SECURITY.md).
- Use GitHub Discussions for questions, workflows, and early ideas that are not
  yet a concrete bug or feature request.

## Development setup

Install a Rust toolchain. The crate uses Rust 2024 and declares
`rust-version = "1.85"`. Platform prerequisites match what CI installs; see
[Build](README.md#build) and [`.github/workflows/ci.yml`](.github/workflows/ci.yml).

Windows development in this repository targets
`stable-x86_64-pc-windows-gnu`. CI and release builds use
`x86_64-pc-windows-msvc`. Release-mode Windows builds need `fxc.exe` from the
Windows SDK. macOS needs Xcode or the Command Line Tools. Linux system packages
are listed in the CI workflow.

```powershell
cargo run
```

`cargo run` uses the real Nodus state directories. Test with a disposable
workspace rather than your own notes.

## Checks

Run these from the repository root before opening a pull request:

```powershell
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --all-targets
cargo build --locked --bin nodus
```

Run a single test with `cargo test --locked <name>`, or a test in one
integration file with `cargo test --locked --test <file> <name>`. The ignored
search benchmark is:

```powershell
cargo test --locked --test search_bench -- --ignored --nocapture --test-threads=1
```

There is no automated GPUI UI test harness. Verify UI changes manually with
`cargo run` and describe what you checked in the pull request.

## Architecture and invariants

Nodus has two layers. Workspace scanning, safe file operations, Markdown
parsing, WikiLink resolution, search, graph construction, and persisted state
form a UI-independent core. Rendering and input wiring live in `src/app/`. Keep
new knowledge logic in the core and test it with `cargo test`.

The normative product vocabulary is in [GLOSSARY.md](GLOSSARY.md); use
"workspace" rather than "vault".

- Keep knowledge logic UI-free and unit-tested in the core modules under `src/`
  (outside `src/app/`). Put rendering and input wiring in `src/app/`.
- A workspace contains only the user's Markdown and attachments. Never add
  Nodus metadata, app state, or `.nodus/` to a workspace (ADR 0002).
- Use the `workspace` APIs for user files: `atomic_write`,
  `atomic_write_if_unchanged` with `content_revision`, `safe_join`, and the
  trash-backed `delete_entry`. Do not add plain `fs::write`, permanent deletes,
  or unvalidated paths.
- Use `NoteId` (normalized workspace-relative, `/` separators) for note
  identity, not raw paths.
- Preserve unknown Markdown and frontmatter verbatim except for the intended
  edit.
- Update tests with behavior changes, and keep commits small and focused.

The documented non-goals for v1 are block WYSIWYG editing, executable plugins,
hosted sync, a native mobile app, and a persistent database index.

## Website

The website in `website/` is a separate Next.js app. Read
[`website/AGENTS.md`](website/AGENTS.md) first, then use the commands in
[`website/README.md`](website/README.md). Its checks run separately from the
Rust workspace.

## Pull requests

- Describe the behavior change and link the issue it addresses.
- Include the commands you ran and the platforms you tested.
- Keep unrelated refactors out of the same pull request.
- Expect CI to run formatting, clippy, Rust tests on Windows, macOS, and Linux,
  release builds, and the website checks when `website/` changes.
- Do not include secrets, private notes, workspace paths, or personal data.

Maintainers may ask for changes or close contributions that conflict with the
documented non-goals. Releases are prepared by maintainers; see
[RELEASING.md](RELEASING.md).

By participating in this project, you agree to follow the
[Code of Conduct](CODE_OF_CONDUCT.md).
