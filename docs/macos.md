# macOS

Nodus builds and runs natively on Apple Silicon and Intel Macs. The app uses
GPUI's Metal backend; there is no web view or runtime bundle to install.

macOS builds run in CI on `macos-latest`. A tag push also builds a universal
(`arm64` + `x86_64`) `.app` and publishes a DMG and ZIP through the macOS
release workflow.

## Requirements

- macOS 11 or newer
- Rust stable (`rustup`)
- Xcode or the Xcode Command Line Tools (`xcode-select --install`)

GPUI's build script invokes `xcrun metal` to compile its Metal shaders. If
`xcrun metal` is unavailable, install full Xcode and select it with
`sudo xcode-select -s /Applications/Xcode.app`.

## Run from source

```bash
cargo run
```

This opens an unbundled development binary. It uses the same configuration and
local-data directories as the packaged app:

- configuration: `~/Library/Application Support/Nodus/`
- recovery history: `~/Library/Application Support/Nodus/history/`

## Build an app bundle

```bash
cargo build --release
./installer/macos/package.sh \
  --binary target/release/nodus \
  --version 0.2.0 \
  --output dist
```

The script creates:

- `dist/Nodus.app`
- `dist/Nodus-0.2.0-macOS-arm64.dmg`
- `dist/Nodus-0.2.0-macOS-arm64.zip`
- a `.sha256` file for each archive

Use `--no-dmg` or `--no-zip` to skip one archive format. Without a signing
identity the bundle is ad-hoc signed so it can run locally, but it is not
distributable through Gatekeeper.

### Universal build

On an Apple Silicon or Intel build host, install both Rust targets and combine
the binaries with `lipo`:

```bash
rustup target add aarch64-apple-darwin x86_64-apple-darwin
export MACOSX_DEPLOYMENT_TARGET=11.0
cargo build --locked --release --target aarch64-apple-darwin
cargo build --locked --release --target x86_64-apple-darwin
lipo -create \
  -output target/Nodus-universal \
  target/aarch64-apple-darwin/release/nodus \
  target/x86_64-apple-darwin/release/nodus
./installer/macos/package.sh \
  --binary target/Nodus-universal \
  --version 0.2.0 \
  --output dist
```

The packager detects both architectures and names the artifacts
`Nodus-<version>-macOS-universal.*`.

## Signing and notarization

Distribution builds use a **Developer ID Application** certificate. The bundle
identifier is `app.nodus.Nodus`. Apple's notary service requires the hardened
runtime, which the packager enables with `codesign --options runtime`.

### Local signing

```bash
export NODUS_MACOS_SIGN_IDENTITY="Developer ID Application: Your Name (TEAMID)"
./installer/macos/package.sh --binary target/Nodus-universal --version 0.2.0
```

### Local notarization

```bash
export NODUS_MACOS_SIGN_IDENTITY="Developer ID Application: Your Name (TEAMID)"
export NODUS_MACOS_APPLE_ID="you@example.com"
export NODUS_MACOS_TEAM_ID="TEAMID"
export NODUS_MACOS_NOTARY_PASSWORD="app-specific-password"
./installer/macos/package.sh --binary target/Nodus-universal --version 0.2.0
```

The script signs the app, submits it to `notarytool`, staples the accepted
ticket to the app, verifies it with `spctl`, and then creates the archives.
Create the app-specific password at
[appleid.apple.com](https://appleid.apple.com/account/manage).

### GitHub Actions secrets

The release workflow signs and notarizes when these repository secrets are
configured:

| Secret | Purpose |
| --- | --- |
| `NODUS_MACOS_CERTIFICATE_P12_BASE64` | Base64-encoded Developer ID Application `.p12` |
| `NODUS_MACOS_CERTIFICATE_PASSWORD` | Password for the `.p12` |
| `NODUS_MACOS_APPLE_ID` | Apple ID used by `notarytool` |
| `NODUS_MACOS_TEAM_ID` | Apple Developer Team ID |
| `NODUS_MACOS_NOTARY_PASSWORD` | App-specific password for `notarytool` |

Tagged releases require all five secrets. The maintainer approved one
exception for exactly `v0.2.9`: when all credentials are absent, the workflow
creates an ad-hoc signed build without notarization. It emits a warning because
Gatekeeper may block this build on other Macs. Any partial signing or
notarization configuration fails instead of producing an unsigned fallback.
Later tags continue to require signing and notarization.

### Verify a release

```bash
codesign --verify --deep --strict --verbose=2 Nodus.app
xcrun stapler validate Nodus.app
spctl --assess --type execute --verbose=4 Nodus.app
shasum -a 256 -c Nodus-0.2.0-macOS-universal.dmg.sha256
```

To open an unsigned local build, right-click **Nodus.app** and choose **Open**,
or remove the quarantine attribute:

```bash
xattr -dr com.apple.quarantine Nodus.app
```

## CI and releases

- `.github/workflows/ci.yml` runs `test-macos` and an unsigned
  `build-macos` packaging check on `macos-latest`.
- `.github/workflows/release-macos.yml` runs on `v*` tags, checks that the tag
  matches `Cargo.toml`, builds a universal binary, and publishes a draft
  release with the DMG, ZIP, and checksums. It verifies the packaged app remains
  running for five seconds using a disposable home directory. That startup
  check does not establish Gatekeeper acceptance of an ad-hoc signed package.
- The Windows and macOS release workflows share a tag. Both create the draft
  release only if it does not exist and upload their own assets with
  `--clobber`.

Signing and notarization are configured through the repository secrets above;
no Apple credentials are committed to the repository.
