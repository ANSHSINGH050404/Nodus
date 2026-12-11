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
npx playwright install chromium
npm run test:browser
npm run verify:downloads
```

Use `npm run start` to inspect the production site locally. Confirm that the
header, hero, and closing download buttons lead to platform selection. Check
that each platform links to its installation steps and that packages and
checksums return files. The website checks do not verify native installation
or runtime behavior.

`test:browser` starts the prebuilt production server on port 3100 and checks all
public routes on desktop and mobile Chromium, serious/critical axe findings,
navigation, canonical metadata, page errors, and horizontal overflow. Run build
first. Playwright traces are retained for failures.

`verify:downloads` downloads every advertised package, streams its SHA-256 hash,
and compares it with the named checksum file. It fails for missing assets,
invalid checksums, corruption, empty files, or responses above 1 GiB. Run it after
publishing assets and on a schedule, not as a PR gate against unpublished files.
Do not change advertised URLs based only on a successful build; confirm published
platform assets, runtime checks, and checksums first.

Set `SITE_URL` to the public deployment origin before building a custom-domain
deployment. The default is the existing Vercel production URL. It must be an
HTTP(S) origin without a path, credentials, or query. Canonical links, social
metadata, robots, and sitemap use that origin. No analytics SDK is configured.

Help pages live at `/guide`, `/support`, and `/privacy`. Review their storage and
network descriptions whenever desktop behavior changes. Never attach private
workspace content to public issue reports.
