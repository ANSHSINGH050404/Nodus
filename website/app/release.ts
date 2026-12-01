export const RELEASE_VERSION = '0.2.0'
export const GITHUB_URL = 'https://github.com/ANSHSINGH050404/Nodus'
export const RELEASE_NOTES_URL = `${GITHUB_URL}/releases/tag/v${RELEASE_VERSION}`
const assets = `${GITHUB_URL}/releases/download/v${RELEASE_VERSION}`

export const downloads = [
  { platform: 'Windows', detail: 'Windows 10 or 11 · x64', action: 'Download installer', url: `${assets}/Nodus-Setup-${RELEASE_VERSION}.exe` },
  { platform: 'macOS', detail: 'Intel and Apple silicon · macOS 11+', action: 'Download DMG', url: `${assets}/Nodus-${RELEASE_VERSION}-macOS-universal.dmg` },
  { platform: 'Linux', detail: 'x86-64 · glibc 2.44+', action: 'Download tar.gz', url: `${assets}/Nodus-${RELEASE_VERSION}-Linux-x86_64.tar.gz` },
]
