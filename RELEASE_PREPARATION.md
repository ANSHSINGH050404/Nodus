# Nodus 0.4.14 release preparation

Status: source prepared locally; not ready to publish. No source, tag, draft release, or package has been pushed or published by this preparation.

## Release identity

- Candidate version: `0.4.14` in Cargo.toml and the root Cargo.lock package.
- Proposed tag: `v0.4.14`; not created locally or remotely.
- Remote: `origin`, `https://github.com/ANSHSINGH050404/Nodus.git`.
- Branch: `main`.
- Redesign commit: `52ec62b8d7d8d193026cfc68bfac64144ca76cb5`.
- Last verified public release: `v0.4.13`. Keep website/app/release.ts and its URL tests on that version until new packages are public and verified.

The release-preparation commit containing this file is a candidate source snapshot, not a verified platform release. Final signing disclosures and any required fixes must be committed and checked before choosing the final tag target.

## Current blockers

The repository Actions secret list was empty when checked on 2026-12-25. Windows and macOS workflows require signing for tags without an explicit version-specific exception. Existing exceptions include v0.4.13, but not v0.4.14. No signing gate or unsigned exception was changed.

Windows requires either:

- SignPath: SIGNPATH_API_TOKEN and SIGNPATH_ORGANIZATION_ID; application signing must cover both nodus.exe and nodus-updater.exe, followed by installer signing and approver approval.
- PFX: NODUS_SIGNING_PFX_BASE64 and NODUS_SIGNING_PFX_PASSWORD.

macOS requires NODUS_MACOS_CERTIFICATE_P12_BASE64, NODUS_MACOS_CERTIFICATE_PASSWORD, NODUS_MACOS_APPLE_ID, NODUS_MACOS_TEAM_ID, and NODUS_MACOS_NOTARY_PASSWORD for Developer ID signing and notarization.

Configure credentials privately, or obtain explicit maintainer approval for a new version-specific unsigned/ad-hoc exception and record it in the workflows and release disclosures. The old exceptions do not authorize this candidate.

Local release packaging is also unavailable in the inspected Windows environment: the x86_64-pc-windows-msvc Rust target is not installed; fxc, Visual Studio's standard installer location, and Inno Setup 6 were not found in the checked locations/PATH. GNU development builds are not installer inputs. macOS and Linux package/runtime verification remains outstanding.

## Build and release sequence — future authorization required

1. Resolve signing, finalize signing disclosures in RELEASE_NOTES.md, and commit any changes. Recheck the exact intended release commit.
2. Run Rust formatting, Clippy, tests, and builds, plus website unit, lint, production-build, and desktop/mobile browser checks. Use one build job locally to avoid Windows memory exhaustion. The redesign has prior local verification: 459 native tests passed (7 intentionally ignored), 68 focused app tests passed after final visual polish (1 ignored), 5 website tests and 26 browser/accessibility tests passed; native UI and keyboard workflows were reviewed on Windows. Those results are not hosted release-package verification for this new version.
3. After authorization to push source, push the verified commit to origin/main and require CI, Website, and security checks on that exact commit. The previously successful upstream baseline does not validate this candidate.
4. After authorization to tag, create an annotated v0.4.14 tag at the verified commit and push it. Each release workflow checks that the tag matches Cargo.toml. Do not create/push the tag during this preparation.
5. Review all three tag-triggered workflows: release-windows.yml builds MSVC app/updater, signs and packages with Inno Setup, verifies signatures, and tests installation/reinstallation/historical upgrades; release-macos.yml builds Intel/Apple-silicon binaries, combines them with lipo, signs/notarizes and verifies the universal app/DMG/ZIP; release-linux.yml builds the Ubuntu 22.04-compatible x86-64 archive, verifies symbols/libraries, and runs extracted-app startup checks under Xvfb. Workflows upload verified assets to a draft release and refuse to replace published assets.
6. Verify every package and checksum and inspect the draft notes/signing disclosures. Publish only after separate authorization and all gates pass.
7. After publication, update website/app/release.ts and website/tests/release.test.mjs together for the actually verified public platform assets, rerun website checks and npm run verify:downloads, and publish that metadata change through the normal review/deployment process. Preserve the last verified platform URL when a package is not ready.

## Expected draft assets

- Nodus-Setup-0.4.14.exe and its .sha256.
- Nodus-0.4.14-macOS-universal.dmg and its .sha256.
- Nodus-0.4.14-macOS-universal.zip and its .sha256.
- Nodus-0.4.14-Linux-x86_64.tar.gz, its .sha256, and its .requirements.txt.

See RELEASING.md, docs/code-signing.md, installer/nodus.iss, and the three release workflow files for the authoritative packaging/signing implementation. A local source archive is not a compiled or signed release build.
