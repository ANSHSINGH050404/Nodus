// Keep RELEASE_VERSION in step with the newest published GitHub release.
// The installer filename itself is versioned, so the "latest" redirect needs
// the matching asset name.
export const RELEASE_VERSION = '0.2.0'
export const GITHUB_URL = 'https://github.com/ANSHSINGH050404/Nodus'
export const INSTALLER_URL = `${GITHUB_URL}/releases/latest/download/Nodus-Setup-${RELEASE_VERSION}.exe`
export const CHECKSUM_URL = `${INSTALLER_URL}.sha256`
export const RELEASE_NOTES_URL = `${GITHUB_URL}/releases/tag/v${RELEASE_VERSION}`
