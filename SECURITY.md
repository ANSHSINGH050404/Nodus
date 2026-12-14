# Reporting a vulnerability

Report vulnerabilities privately through [GitHub security advisories](https://github.com/ANSHSINGH050404/Nodus/security/advisories/new).
If private reporting is unavailable, open an issue requesting a private contact without disclosing exploit details or private files.

Include the affected Nodus version, operating system, a minimal reproduction,
and the impact. Do not attach personal notes, access tokens, or Git credentials.

Security fixes target the latest desktop release. Linux legacy downloads are
experimental and may lack fixes in current Windows and macOS builds.

Tagged Windows releases require valid signatures on the application, updater,
and installer. Tagged macOS releases require Developer ID signing and Apple
notarization. A maintainer-approved, version-specific signing exception may be
published instead (for example, an unsigned Windows build or an ad-hoc signed
macOS build); each exception is recorded in [RELEASING.md](RELEASING.md) with the
release's SHA-256 checksums and applies only to that tag. Unsigned development
builds must not be presented as stable releases.
