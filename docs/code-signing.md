# Code signing policy

Nodus ships Windows installers and macOS bundles from
[GitHub Releases](https://github.com/ANSHSINGH050404/Nodus/releases/latest).
Release builds are signed when signing credentials are configured. The
signature binds the artifact to the public source tree in this repository.

- **Windows:** Authenticode signing through SignPath or a PFX certificate.
- **macOS:** Developer ID Application signing and Apple notarization. See
  [macos.md](macos.md) for the certificate, notarization, and verification
  steps.

Neither workflow publishes private keys or Apple credentials. If credentials
are not configured, the release is still published, but the platform may warn
about an unknown publisher.

## Windows signing providers

The release workflow supports two providers, in this order:

1. **SignPath** — used when `SIGNPATH_API_TOKEN` is configured. Nodus is
   applying to the [SignPath Foundation](https://signpath.org/), which provides
   free code signing for open-source projects. The certificate is issued to
   SignPath Foundation.
2. **PFX certificate** — used when the PFX secrets below are configured and
   SignPath is not.

If neither is configured, the release is still published, but unsigned, and
Windows SmartScreen may show an unknown-publisher warning.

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

- `application` — signs `nodus.exe`.
- `installer` — signs `Nodus-Setup-*.exe`.

The workflow signs the application first, packages it with Inno Setup, then
signs the installer. Each signing request waits for a human approver.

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
