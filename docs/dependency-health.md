# Dependency health

## Advisory follow-up, 2026-12-30

RustSec advisories RUSTSEC-2026-0740 (zbus) and RUSTSEC-2026-0741 (zvariant)
were published on 2026-12-29, after the release lockfile was audited, and both
flag the versions shipped in 0.4.15. The lockfile now uses `zbus` and
`zbus_macros` 5.19.2 and `zvariant` 5.15.2, the patched releases named by the
advisories. No other packages changed.

The `cargo audit --deny yanked` gate remains enabled and the maintenance
warnings in the inventory below are unchanged.

## Release security update, 2026-12-29

The 0.4.15 release lockfile upgrades `zbus` and `zbus_macros` to 5.19.1
to address RUSTSEC-2026-0724, reported by the release preparation's security
workflow. Its compatible dependency family now uses `zbus_names` 4.3.4 and
`zvariant` / `zvariant_derive` 5.15.0. These packages require Rust 1.87, so
the manifest's minimum Rust version is raised accordingly.

The `cargo audit --deny yanked` gate remains enabled. The maintenance warnings
in the historical inventory below are not suppressed by this update. Platform
release workflows verify the updated lockfile before publishing packages.

## Lockfile review, 2026-12-25

`cargo-audit 0.23.0 audit --deny yanked --json` passed with zero
vulnerabilities and no yanked packages. The advisory database was commit
`bc59f0e1a3b483937cc168f612e1fee83e0216ec` (updated 2026-12-24).
All twelve maintenance advisories in the earlier inventory below remain: none
disappeared. Multiple font package versions produce fifteen package warnings.
No dependency or lockfile update is included in this review.

Inverse paths were checked with `cargo tree --locked --target all -i <package>`;
the all-targets graph matters because several warnings are absent on Windows.

| Remaining package | Path from a direct Nodus dependency | Replacement candidate / blocker |
| --- | --- | --- |
| async-std 1.13.2 | gpui_http_client 0.2.2 → zed-async-tar 0.5.0-zed | Upstream tar/client migration to smol; not a lockfile-only replacement |
| pin-utils 0.1.1 | Same path → async-std | Upstream replacement with `core::pin::pin!` / pin-project-lite |
| chrono 0.4.45 | trash 5.2.9 (non-Windows path) | Upstream trash date handling must migrate to jiff/time; preserve OS trash timestamps |
| instant 0.1.13 | gpui / gpui_http_client → gpui_util 0.2.2 → futures-lite 1.13.0 → fastrand 1.9.0 | Upstream futures-lite/fastrand upgrade or web-time migration |
| paste 1.0.15 | gpui 0.2.2 → image 0.25.9 → ravif 0.12.0 → rav1e 0.8.1 | Upstream rav1e migration to pastey or built-in macros |
| proc-macro-error2 2.0.1 | gpui 0.2.2 → stacksafe 0.1.4 → stacksafe-macro 0.1.4 | Upstream macro migration to manyhow/proc-macro2-diagnostics; also emits the existing future-compatibility warning |
| rustls-pemfile 2.2.0 | gpui_http_client 0.2.2 → zed-reqwest 0.12.15-zed | Upstream HTTP fork migration to rustls-pki-types `PemObject` |
| rustybuzz 0.14.1 | gpui 0.2.2 → cosmic-text 0.14.2 | Upstream text shaping migration to harfrust |
| rustybuzz 0.20.1 | gpui 0.2.2 → usvg 0.45.1 (also via resvg) | Upstream SVG shaping migration to harfrust |
| ttf-parser 0.20.0 / 0.21.1 | gpui → cosmic-text (fontdb 0.16.2 / rustybuzz 0.14.1) | Upstream font stack migration to skrifa |
| ttf-parser 0.25.1 | latex-rust 2.1.1; also gpui → usvg → fontdb 0.23.0 / rustybuzz 0.20.1 | Both math and SVG/font stacks need migration to skrifa |
| zbus_names 4.3.1 | gpui → ashpd 0.11.1 or oo7 0.5.0 → zbus 5.13.2 / zbus_macros | zbus 6 integrates names; ashpd/oo7 API migration required |
| zvariant 5.9.2 / zvariant_derive 5.9.2 | Same portal/keyring paths through zbus and zbus_names | zbus 6 integrates wire/derive functionality; GVariant users need zgvariant |

These are candidates identified by the advisories, not verified drop-in updates.
No patched version is advertised by these maintenance advisories. Prefer an
upstream GPUI/HTTP-client update that migrates its parents together. Forcing
unrelated major versions through Cargo patches would bypass those API changes.
Any proposed update needs locked fmt/clippy/tests/build on Windows, macOS and
Linux, plus native text shaping, math/SVG rendering, TLS, portal/keyring and
trash/restore checks as applicable. Keep the audit gate and warnings visible.

## Earlier inventory (2026-12-09)

The 2026-12-09 RustSec audit reported three vulnerabilities in `serde_json`
1.0.154: RUSTSEC-2026-0649, RUSTSEC-2026-0650, and RUSTSEC-2026-0659. The
lockfile updates `serde_json` to 1.0.157, which resolves all three. The same
audit reported yanked `serde`, `serde_core`, and `serde_derive` 1.0.229; the
lockfile uses 1.0.230. The audit also reports unmaintained transitive
dependencies. An earlier lockfile updated a yanked `pin-project-lite` 0.2.18 to
0.2.19.

The security workflow runs `cargo audit --deny yanked`. Known vulnerabilities
and yanked dependencies fail CI. Maintenance warnings remain visible. They are
not suppressed with an ignored-advisory list.

| Advisory | Dependency | Reported versions |
| --- | --- | --- |
| RUSTSEC-2025-0052 | async-std | 1.13.2 |
| RUSTSEC-2026-0543 | chrono | 0.4.45 |
| RUSTSEC-2024-0384 | instant | 0.1.13 |
| RUSTSEC-2024-0436 | paste | 1.0.15 |
| RUSTSEC-2026-0441 | pin-utils | 0.1.1 |
| RUSTSEC-2026-0173 | proc-macro-error2 | 2.0.1 |
| RUSTSEC-2025-0134 | rustls-pemfile | 2.2.0 |
| RUSTSEC-2026-0206 | rustybuzz | 0.14.1, 0.20.1 |
| RUSTSEC-2026-0192 | ttf-parser | 0.20.0, 0.21.1, 0.25.1 |
| RUSTSEC-2026-0371 | zbus_names | 4.3.1 |
| RUSTSEC-2026-0370 | zvariant | 5.9.2 |
| RUSTSEC-2026-0372 | zvariant_derive | 5.9.2 |

These advisories describe maintenance status rather than a patched security
defect. The advisories provide no fixed version that resolves the warnings.
Follow their dependency paths with `cargo tree -i <package>` and evaluate
upstream framework updates with the full desktop and installer checks. Do not
silence them by claiming a clean maintenance report.

The three patched `serde_json` advisories no longer appear at 1.0.157.

The website audit also runs in CI. The current npm lockfile removes the reported
vulnerable `cross-spawn` resolution. Dependabot proposes future Cargo, npm, and
GitHub Actions updates. Review updates and rerun validation before merging.
