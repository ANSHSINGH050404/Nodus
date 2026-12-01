export const RELEASE_VERSION = '0.2.0'
export const GITHUB_URL = 'https://github.com/ANSHSINGH050404/Nodus'
export const RELEASE_NOTES_URL = `${GITHUB_URL}/releases/tag/v${RELEASE_VERSION}`
const assets = `${GITHUB_URL}/releases/download/v${RELEASE_VERSION}`

export const downloads = [
  { platform: 'Windows', detail: 'Windows 10 or 11 · x64', instruction: 'Open the installer and follow the setup steps.', action: 'Download installer', url: `${assets}/Nodus-Setup-${RELEASE_VERSION}.exe` },
  { platform: 'macOS', detail: 'Intel and Apple silicon · macOS 11+', instruction: 'Open the disk image and drag Nodus into Applications.', alternate: `${assets}/Nodus-${RELEASE_VERSION}-macOS-universal.zip`, action: 'Download DMG', url: `${assets}/Nodus-${RELEASE_VERSION}-macOS-universal.dmg` },
  { platform: 'Linux', detail: 'x86-64 · glibc 2.44+', instruction: 'Extract the archive, open the Nodus folder and run ./nodus.', action: 'Download tar.gz', url: `${assets}/Nodus-${RELEASE_VERSION}-Linux-x86_64.tar.gz` },
]
