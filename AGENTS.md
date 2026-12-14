# AGENTS.md

Nodus is a native Rust/GPUI Markdown app. A workspace is a plain folder of Markdown and attachments; the app keeps its own state outside it. UI lives in `src/app/`; the UI-independent core is the other `src/*` modules (`workspace`, `notes`, `markdown`, `search`, `index`, `backlinks`, `graph`, `persistence`, ...). Entrypoints: `src/main.rs` calls `diagnostics::initialize()` then `app::run()`; `src/bin/nodus-updater.rs` is the Windows update helper.

## Commands

Run from the repository root:

- `cargo run` — launch the desktop app. Windows development is against `stable-x86_64-pc-windows-gnu` (per the README); CI and releases use `x86_64-pc-windows-msvc`.
- `cargo fmt --check`
- `cargo clippy --locked --all-targets -- -D warnings`
- `cargo test --locked --all-targets`
- `cargo build --locked --bin nodus`
- Single test: `cargo test --locked <name>`; integration file: `cargo test --locked --test backup_workflow <name>`.
- Ignored benchmark: `cargo test --locked --test search_bench -- --ignored --nocapture --test-threads=1`.
- Audit: `cargo audit --deny yanked` (CI pins cargo-audit 0.23.0; known unmaintained advisories are documented, not suppressed).

Use `--locked` for verification. CI runs fmt and clippy on Ubuntu, tests on Windows/macOS/Linux, and gates release-mode builds on all three. There is no automated GPUI UI test harness; verify UI changes manually with `cargo run`.

## Build and platform gotchas

- Windows release builds need `fxc.exe` from the Windows SDK for GPUI's HLSL shaders; debug builds do not. `build.rs` embeds the manifest/icon (GPUI's `windows-manifest` feature breaks on paths with spaces) and generates the missing `ktmw32` import library for MinGW.
- macOS needs Xcode or the Command Line Tools (`xcrun metal`). Linux system packages are listed in `.github/workflows/ci.yml`.
- The Windows binary is a GUI-subsystem app (`windows_subsystem = "windows"`), so don't rely on console output. Startup/panic events go to `Nodus/diagnostics/app.jsonl` under the OS local-data directory (`%LOCALAPPDATA%` on Windows); diagnostics are allowlisted metadata only, so don't add note text or workspace paths.
- Windows packaging expects MSVC output under `target/x86_64-pc-windows-msvc/release/`, including `nodus-updater.exe`; build with `cargo build --release --bins --target x86_64-pc-windows-msvc`. The GNU dev build does not satisfy `installer/nodus.iss` (Inno Setup 6). macOS and Linux use `installer/macos/package.sh` and `installer/linux/package.sh`.
- Release tags must match `Cargo.toml`; tagged Windows/macOS releases require signing/notarization credentials (see `docs/code-signing.md`, `docs/macos.md`).

## Architecture and invariants

- Keep knowledge logic UI-free and unit-tested in core modules; put rendering/input wiring in `src/app/`. `src/app/mod.rs` is the root view and `src/app/state.rs` owns UI state. The UI is flat under `src/app/`; see `docs/architecture.md` for the module map.
- Workspaces carry no Nodus metadata (ADR 0002). Session state is `Nodus/state.json` in the OS config directory; history, recovery, locks, and diagnostics live under OS local-data `Nodus/`. Never add `.nodus/` or app state to a workspace. `cargo run` uses these real directories, so test with a disposable workspace.
- Use `workspace` APIs for user files: `atomic_write` / `atomic_write_if_unchanged` with `content_revision`, `safe_join`, and trash-backed `delete_entry`. Don't add plain `fs::write`, permanent deletes, or unvalidated paths; autosave, history, and conflict detection depend on this.
- Preserve unknown Markdown and frontmatter verbatim except for the intended edit. The frontmatter/project view parser is intentionally a small read-only subset, not a general YAML writer.
- Use `NoteId` (normalized workspace-relative, `/` separators) for note identity, not raw paths. Scans skip dot entries, `node_modules`, `target`, `dist`, `build`, `__pycache__`, and symlinks; nesting deeper than 64 fails.
- Interface work follows `docs/design-philosophy.md` (principles, precedence, focus mode) and `docs/design-system.md` (tokens, typography, component states). Put new tokens in `src/app/theme.rs` and shared controls in `src/app/components.rs`; don't hardcode one-off colors or spacing. Release performance budgets and reproduction steps live in `docs/performance.md`; startup instrumentation is allowlisted metadata only.
- `GLOSSARY.md` terms are normative (workspace, note, entry, source mode, live preview, reading mode; avoid "vault"). Non-goals in `docs/architecture.md` and `docs/adr/`: no persistent database index, no workspace metadata, no executable plugins, no block WYSIWYG.
- Tracked source lives in `src/`, `tests/`, `installer/`, `resources/`, `vendor/`, `docs/`, `website/`, and `.github/`; `marketing/`, `c/`, `target/`, `dist/`, and logs are gitignored local artifacts.

## Website (`website/`)

Separate Next.js 16 app, Node 22.18+. Read `website/AGENTS.md` first: that Next.js version has breaking changes; consult `website/node_modules/next/dist/docs/` when unsure. `website/README.md` covers release metadata and deployment.

From `website/`:

- `npm ci`
- `npm test` (Node test runner)
- `npm run lint`
- `npm run build` (also the typecheck; there is no separate typecheck script)
- `npx playwright install chromium` then `npm run test:browser` — serves the production build on `127.0.0.1:3100`, so build first.
- `npm run verify:downloads` — streams published assets and checks SHA-256; needs network, so don't use it as a PR gate against unpublished files.

`website/app/release.ts` is the download source of truth; `website/tests/release.test.mjs` pins expected URLs. When a release is published, update `Cargo.toml`, `release.ts`, and that test together; don't advertise an unpublished build. The public Linux download intentionally tracks the last verified package, which can lag the source version; don't bump it without a tested package.
