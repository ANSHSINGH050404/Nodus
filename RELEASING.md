# Publish a Nodus release

Use a new version. Published assets are immutable. Release workflows refuse to
replace files on a published GitHub release. The `docs/` directory is local and
ignored by Git; this file keeps the publication instructions in the repository.

## Approved signing exception for 0.4.14

The maintainer approved v0.4.14 on 2026-12-25 on the normal release channel
under the established unsigned policy: unsigned Windows packages, an ad-hoc
signed universal macOS app without Apple notarization, and the Linux x86-64
package. No SignPath, PFX, or Developer ID credentials are configured. Include
signing warnings and SHA-256 checksums. Verify CI, packaged startup, Windows
install and upgrade paths, and checksums before publishing. Update public
download links only after publication.

## Approved signing exception for 0.4.5

The maintainer approved v0.4.5 on the normal release channel under the
established unsigned policy: unsigned Windows packages, an ad-hoc signed
universal macOS app without Apple notarization, and the Linux x86-64 package.
No SignPath, PFX, or Developer ID credentials are configured. Include signing
warnings and SHA-256 checksums. Verify CI, packaged startup, Windows install
and upgrade paths, and checksums before publishing. Update public download
links only after publication.

## Approved signing exception for 0.4.4

The maintainer approved v0.4.4 on the normal release channel under the
established unsigned policy: unsigned Windows packages, an ad-hoc signed
universal macOS app without Apple notarization, and the Linux x86-64 package.
No SignPath, PFX, or Developer ID credentials are configured. Include signing
warnings and SHA-256 checksums. Verify CI, packaged startup, Windows install
and upgrade paths, and checksums before publishing. Update public download
links only after publication.

## Approved signing exception for 0.4.3

The maintainer approved v0.4.3 on the normal release channel under the
established unsigned policy: unsigned Windows packages, an ad-hoc signed
universal macOS app without Apple notarization, and the Linux x86-64 package.
No SignPath, PFX, or Developer ID credentials are configured. Include signing
warnings and SHA-256 checksums. Verify CI, packaged startup, Windows install
and upgrade paths, and checksums before publishing. Update public download
links only after publication.

## Approved signing exception for 0.4.2

The maintainer approved v0.4.2 on the normal release channel under the
established unsigned policy: unsigned Windows packages, an ad-hoc signed
universal macOS app without Apple notarization, and the Linux x86-64 package.
No SignPath, PFX, or Developer ID credentials are configured. Include signing
warnings and SHA-256 checksums. Verify CI, packaged startup, Windows install
and upgrade paths, and checksums before publishing. Update public download
links only after publication.

## Approved signing exception for 0.4.1

The maintainer approved v0.4.1 on the normal release channel under the
established unsigned policy: unsigned Windows packages, an ad-hoc signed
universal macOS app without Apple notarization, and the Linux x86-64 package.
No SignPath, PFX, or Developer ID credentials are configured. Include signing
warnings and SHA-256 checksums. Verify CI, packaged startup, Windows install
and upgrade paths, and checksums before publishing. Update public download
links only after publication.

## Approved signing exception for 0.4.0

The maintainer requested the living-graph release under the established
unsigned policy: unsigned Windows packages, an ad-hoc signed universal macOS
app without notarization, and the Linux x86-64 package. Include signing
warnings and SHA-256 checksums. Verify CI, packaged startup, Windows install
and upgrade paths, and checksums before publishing. Update public download
links only after publication.

## Approved signing exception for 0.3.0

The maintainer approved v0.3.0 only on the normal update channel with unsigned
Windows packages, an ad-hoc signed universal macOS app without notarization,
and the Linux x86-64 package. Include signing warnings and SHA-256 checksums.
Verify CI, packaged startup, Windows install and upgrade paths, and checksums
before publishing. Update public download links only after publication.

## Approved signing exception for 0.2.12

The maintainer approved the normal release channel for v0.2.12 with unsigned
Windows packages, an ad-hoc signed universal macOS app without Apple
notarization, and the Linux x86-64 package. This exception applies only to
v0.2.12. Include signing warnings and SHA-256 checksums. Verify each package,
the Windows installation and upgrade paths, and the startup checks before
publishing. Keep the website on the previous downloads until publication.

## 0.2.11 follow-up release

The maintainer requested a follow-up release of the graph and navigation
corrections under the session's existing signing choice: unsigned Windows and
ad-hoc-signed, unnotarized macOS packages on the normal release channel. The
version-specific workflow exception now includes v0.2.11. Other tags still
require signing credentials. Verify platform packages, installation and upgrade
checks, startup checks, and checksums before publishing. Update advertised
website downloads only after the packages are public.

## Approved unsigned 0.2.10 release

The maintainer explicitly approved publishing Windows 0.2.10 unsigned and macOS
0.2.10 ad-hoc signed without Apple notarization to the normal release channel.
Version-specific exceptions are recorded in the release workflows; other
stable tags still require publisher signing credentials. Release notes must
state the signing status. Publish only after CI, package/runtime checks, Windows
installation and historical-upgrade checks, and asset checksum verification pass.
Keep public website downloads on the last published version until the new
platform packages are available.

## Approved unsigned 0.2.8 release

The maintainer explicitly approved publishing Windows 0.2.8 unsigned to the normal
update channel. The v0.2.8 release contains the exact installer from successful
CI run 48078931533 at commit cf44701, renamed Nodus-Setup-0.2.8.exe, its SHA-256
checksum, and the Linux x86-64 package from Linux release run 48144027863. Its
release notes disclose the missing Windows signature.

## Approved unsigned 0.2.7 release

The maintainer explicitly approved publishing Windows 0.2.7 unsigned to the normal
update channel. The v0.2.7 release contains the exact installer from successful
CI run 47835736301 at commit 0194647, renamed Nodus-Setup-0.2.7.exe, its SHA-256
checksum (verified against 0.2.2 in-app handoff in upgrade smoke run 47907877819),
and the Linux x86-64 package from Linux release run 47841168635. Its release
notes disclose the missing Windows signature.

## Approved unsigned 0.2.6 release

The maintainer explicitly approved publishing Windows 0.2.6 unsigned to the normal
update channel. The v0.2.6 release contains the exact installer from successful
CI run 47508499328 at commit c1ff936, renamed Nodus-Setup-0.2.6.exe, its SHA-256
checksum (verified against 0.2.2 in-app handoff in upgrade smoke run 47510917245),
and the Linux x86-64 package from Linux release run 47508535769. Its release
notes disclose the missing Windows signature.

## Approved unsigned 0.2.5 release

The maintainer explicitly approved publishing Windows 0.2.5 unsigned to the normal
update channel. The v0.2.5 release contains the exact installer from successful
CI run 47435163786 at commit 920b484, renamed Nodus-Setup-0.2.5.exe,
and its SHA-256 checksum. Its release notes disclose the missing signature.
The latest release API and canonical asset names support existing 0.2.2+ updaters.
This manual exception does not relax automated signing requirements. Published
assets remain immutable; future changes require a new version.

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
