# Dependency health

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
