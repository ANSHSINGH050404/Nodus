export const RELEASE_VERSION = '0.2.0'
export const GITHUB_URL = 'https://github.com/ANSHSINGH050404/Nodus'
export const INSTALLER_FILENAME = `Nodus-Setup-${RELEASE_VERSION}.exe`
// Pin the tag and filename together so publishing another release cannot break downloads.
export const INSTALLER_URL = `${GITHUB_URL}/releases/download/v${RELEASE_VERSION}/${INSTALLER_FILENAME}`
export const CHECKSUM_URL = `${INSTALLER_URL}.sha256`
export const RELEASE_NOTES_URL = `${GITHUB_URL}/releases/tag/v${RELEASE_VERSION}`

export const PLATFORM_DOWNLOADS = [
  {
    platform: 'macOS',
    architecture: 'Apple silicon and Intel',
    filename: `Nodus-${RELEASE_VERSION}-macOS-universal.dmg`,
    instructions: 'Open the DMG and follow the included installation contents.',
  },
  {
    platform: 'Linux',
    architecture: 'x86-64 · glibc 2.44 or newer',
    filename: `Nodus-${RELEASE_VERSION}-Linux-x86_64.tar.gz`,
    instructions: 'Extract the archive, open its Nodus folder, and run ./nodus.',
  },
].map((download) => {
  const url = `${GITHUB_URL}/releases/download/v${RELEASE_VERSION}/${download.filename}`
  return { ...download, url, checksumUrl: `${url}.sha256` }
})
