# Nodus website

The download buttons share published release metadata in `app/release.ts`.
Installer and checksum URLs pin the release tag and asset filename together.
Using `latest` with a versioned filename breaks when a newer release appears.

Before changing the release version, publish the packages and verify that their
filenames and checksums match the configured Windows, macOS, and Linux links.
Update the expected public asset URLs in `tests/release.test.mjs` at the same time.
Do not advertise unpublished local builds as available downloads.

Run these checks from this directory with Node 22.18 or newer:

```powershell
npm ci
npm test
npm run lint
npm run build
```

Use `npm run start` to inspect the production site locally. Confirm that the
header, hero, and closing Windows buttons resolve to the same installer and that
platform downloads and checksums return files. The website checks do not verify
installation or runtime behavior on macOS and Linux.
