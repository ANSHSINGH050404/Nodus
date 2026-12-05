# Publish a Nodus release

Use a new version. Published assets are immutable. Release workflows refuse to
replace files on a published GitHub release. The `docs/` directory is local and
ignored by Git; this file keeps the publication instructions in the repository.

## Configure signing privately

Stable releases use the signed `v<version>` workflows. A maintainer-approved
unsigned Windows prerelease can instead publish the tested development installer
from a successful CI run under `preview-v<version>`. Mark it as a GitHub
prerelease, disclose its unsigned status, retain its checksum, and keep stable
download links unchanged. This channel does not relax the signed-release gates.

Tagged Windows releases require one signing provider:

- SignPath uses `SIGNPATH_API_TOKEN` and `SIGNPATH_ORGANIZATION_ID`. The default
  project is `nodus`, policy is `release-signing`, and artifact configurations are
  `application` and `installer`. The application configuration must sign both
  `nodus.exe` and `nodus-updater.exe`.
- An existing Authenticode certificate uses `NODUS_SIGNING_PFX_BASE64` and
  `NODUS_SIGNING_PFX_PASSWORD` instead.

Tagged macOS releases require `NODUS_MACOS_CERTIFICATE_P12_BASE64`,
`NODUS_MACOS_CERTIFICATE_PASSWORD`, `NODUS_MACOS_APPLE_ID`,
`NODUS_MACOS_TEAM_ID`, and `NODUS_MACOS_NOTARY_PASSWORD` for Developer ID and
Apple notarization.

Set these through repository **Settings > Secrets and variables > Actions**.
Do not put certificate passwords or signing tokens in source files or issue
reports. GitHub authentication alone does not provide a signing certificate.
The workflows fail when credentials are missing; development builds do not
establish a verified publisher.

## Verify the source

Update the package version in `Cargo.toml` and the root package in `Cargo.lock`.
Keep advertised website downloads on the last published version until the new
packages exist.

Run from the repository root:

```powershell
cargo fmt --check
cargo test --locked --all-targets
cargo clippy --locked --all-targets -- -D warnings
cargo build --locked --bin nodus
```

Run `npm test`, `npm run lint`, `npm run build`, and `npm run test:browser` from
`website`. Check the actual desktop interface with a disposable workspace.
Exercise saving, conflicts, recovery, backup creation, and restoration.

## Build and publish

Push the verified source, then push the matching `v<version>` tag. The Windows,
macOS, and Linux workflows upload packages to a draft release after their checks.

Windows verifies signatures on the app, updater, and installer. Its disposable
runner tests fresh installation, restart, uninstallation, and historical update
paths. Sentinel notes, attachments, and session settings must survive.

macOS builds a universal app, signs it, notarizes it, and verifies the packages.
Linux builds inside Ubuntu 22.04, checks runtime symbols and shared libraries,
and exercises the extracted app under Xvfb before uploading its archive.

Review every required workflow result and the expected assets and checksums.
Publish the draft after the checks pass. Use `RELEASE_NOTES.md` as the release
description. Update `website/app/release.ts` and its tests only for packages
that are publicly downloadable, then run `npm run verify:downloads`.

Local Windows installer packaging requires MSVC, the Windows SDK, and Inno
Setup 6. GNU debug builds are not installer inputs. macOS packaging requires
Xcode. The hosted workflows define the complete build environments.
