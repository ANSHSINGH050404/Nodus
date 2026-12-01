# Desktop download flow

## How Obsidian handles downloads

The homepage navigation links to `/download`. The hero also starts with that destination and labels the button for the visitor’s OS. Its shared script changes the hero link to a package or app store on recognized non-Windows devices. Windows keeps the original link to the download page. [Obsidian homepage](https://obsidian.md/) · [Download script](https://obsidian.md/download.js)

The download page leads with one suggested download. Below it, visitors can choose another platform or package format. For example, Linux users see AppImage first and can choose a Deb or another format from the Linux section. The script checks Android before Linux and recognizes touch-capable iPads reporting a Mac platform. [Download page](https://obsidian.md/download) · [Download script](https://obsidian.md/download.js)

## Applying this to Nodus

Give the homepage one download action and keep a stable `/download` destination for people choosing a build for another machine. On that page, suggest the detected desktop OS and keep all three packages visible. For mobile, unknown devices, or disabled JavaScript, show the desktop choices without guessing. [Nodus release notes](releases/v0.2.0.md)

Label each package with its compatibility requirements. Windows users get an x64 installer, Mac users get a universal DMG for Intel and Apple silicon, and Linux users get an x86-64 tarball requiring glibc 2.44 or newer. Keep the package links and version together in the website’s release data. [Website release data](../website/app/release.ts) · [Nodus release notes](releases/v0.2.0.md)
