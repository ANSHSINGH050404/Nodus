# Code signing policy

Nodus ships Windows installers and macOS bundles from
[GitHub Releases](https://github.com/ANSHSINGH050404/Nodus/releases/latest).
Tagged release workflows require signing credentials and validate the
signatures before uploading release assets, except for explicitly maintainer-approved
unsigned tags listed in the release workflows, including `v0.4.6`, `v0.4.7`, `v0.4.8`, `v0.4.10`, `v0.4.13`, `v0.4.14`, and `v0.4.15`. Previously published builds may also be unsigned.
A signature identifies the publisher and detects changes made to the package
after signing.

- **Windows:** Authenticode signing through SignPath or a PFX certificate.
- **macOS:** Developer ID Application signing and Apple notarization. See
  [macos.md](macos.md) for the certificate, notarization, and verification
  steps.

Neither workflow publishes private keys or Apple credentials. If credentials
are not configured, tags without an explicit unsigned exception fail before packaging.
For `v0.2.9`, Windows may show an unknown-publisher warning; macOS bundles are
ad-hoc signed without notarization and may be blocked by Gatekeeper. The
workflows still run tests, package verification, startup checks, and Windows
upgrade checks before uploading draft assets. Configured signing providers
must still produce valid signatures; the exception does not accept failed
signing or partial macOS credentials. Use ordinary CI builds for development.

## Windows signing providers

The release workflow supports two providers, in this order:

1. **SignPath** — used when `SIGNPATH_API_TOKEN` is configured. The
   [SignPath Foundation](https://signpath.org/) provides free code signing for
   approved open-source projects. The certificate is issued to SignPath
   Foundation.
2. **PFX certificate** — used when the PFX secrets below are configured and
   SignPath is not.

If neither is configured, the tagged release workflow fails unless the tag has
an explicit maintainer-approved exception in the workflow. That exception emits a visible workflow warning and does not
authorize unsigned releases for unlisted versions.

## Windows signing configuration

Repository secrets:

| Secret | Purpose |
| --- | --- |
| `SIGNPATH_API_TOKEN` | SignPath API token with submitter permission |
| `SIGNPATH_ORGANIZATION_ID` | SignPath organization ID |

Optional repository variables (defaults shown):

| Variable | Default |
| --- | --- |
| `SIGNPATH_PROJECT_SLUG` | `nodus` |
| `SIGNPATH_SIGNING_POLICY_SLUG` | `release-signing` |
| `SIGNPATH_APP_CONFIG_SLUG` | `application` |
| `SIGNPATH_INSTALLER_CONFIG_SLUG` | `installer` |

PFX fallback secrets:

| Secret | Purpose |
| --- | --- |
| `NODUS_SIGNING_PFX_BASE64` | Base64-encoded PFX certificate |
| `NODUS_SIGNING_PFX_PASSWORD` | PFX password |

## SignPath artifact configurations

Create two artifact configurations in the SignPath project. Both use a ZIP
root, because `actions/upload-artifact` uploads a ZIP by default.

- `application` — signs both `nodus.exe` and `nodus-updater.exe`.
- `installer` — signs `Nodus-Setup-*.exe`.

Update an existing SignPath application configuration to cover both executables.
The workflow rejects a signing response that omits either one. The PFX route
signs each executable directly.

The workflow signs the application and updater first, packages them with Inno Setup, then
signs the installer. Each signing request waits for a human approver.

Before uploading draft assets, the Windows workflow validates signatures when
a signing provider is configured and runs installed-package smoke checks on a
disposable GitHub-hosted runner. It
tests a same-version reinstall, manual upgrades from 0.2.0 and 0.2.1, and the
production helper upgrade from 0.2.2. Keep those baseline installers and checksums
available. GPU initialization and desktop startup on hosted runners remain real
checks that can fail; syntax validation does not establish their success.

## SignPath project requirements

- The GitHub.com trusted build system is linked to the SignPath project.
- The SignPath GitHub App has access to this repository.
- Every signing request is approved by a project approver.
- All jobs before signing run on GitHub-hosted runners.
- The repository keeps this code signing policy and a link to it from the
  project home page.

## Verifying a Windows release

```powershell
Get-AuthenticodeSignature .\Nodus-Setup-0.2.0.exe | Format-List
signtool verify /pa /v .\Nodus-Setup-0.2.0.exe
```

Compare the installer hash with the published `.sha256` file:

```powershell
(Get-FileHash .\Nodus-Setup-0.2.0.exe -Algorithm SHA256).Hash
Get-Content .\Nodus-Setup-0.2.0.exe.sha256
```

Signing establishes a verified publisher and lets SmartScreen reputation build
over consecutive releases. It does not guarantee that the warning disappears on
the first signed download.
