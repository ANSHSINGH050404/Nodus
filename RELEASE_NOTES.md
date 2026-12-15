# Nodus 0.4.4

This release brings in-app updates to Linux and macOS, joining Windows.

## In-app updates on every platform

- Click **Download update** to download the new package inside Nodus on Windows, macOS, and Linux. The download must pass SHA-256 verification before **Restart to update** becomes available, and progress is shown in the header.
- Nodus saves edited notes and workspace state before restarting. On Windows the bundled helper runs the installer in the existing install folder. On macOS and Linux a staged script waits for Nodus to exit, swaps in the new app, and relaunches it; if the swap fails, the previous app is restored and the failure is logged to `update-error.log`.
- On Linux the update replaces the `nodus` binary plus its licenses and package notes, leaving any other files in the install folder untouched. On macOS it replaces the whole `Nodus.app` bundle.
- In-app installation replaces the app where it currently runs, so the install folder must be writable. If it is not — or no package exists for your platform or architecture, such as Linux aarch64 — Nodus says so and opens the release page for a manual download instead.
- A failed update check still shows an error rather than reporting the installed version is current, and failed downloads can be retried with the update button.

## Install

- The **Windows** installer is unsigned. Windows may show an unknown publisher or SmartScreen warning.
- The universal **macOS** app is ad-hoc signed without a verified Developer ID or Apple notarization. Gatekeeper may block the first launch.
- The **Linux** x86-64 archive requires glibc 2.35 or newer.

Verify your download against the SHA-256 checksum published beside it. See the [installation guide](https://nodus-pi-sand.vercel.app/guide) for platform instructions.

This release keeps notes and attachments as ordinary files. No workspace migration is required.
