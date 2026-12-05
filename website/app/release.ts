export const RELEASE_VERSION = '0.2.4'
export const GITHUB_URL = 'https://github.com/ANSHSINGH050404/Nodus'
export const INSTALLER_FILENAME = `Nodus-Setup-${RELEASE_VERSION}.exe`
// Pin the tag and filename together so publishing another release cannot break downloads.
export const INSTALLER_URL = `${GITHUB_URL}/releases/download/v${RELEASE_VERSION}/${INSTALLER_FILENAME}`
export const CHECKSUM_URL = `${INSTALLER_URL}.sha256`
export const RELEASE_NOTES_URL = `${GITHUB_URL}/releases/tag/v${RELEASE_VERSION}`

const previewVersion = '0.2.5'
const previewTag = `preview-v${previewVersion}`
const previewFilename = `Nodus-Setup-${previewVersion}-unsigned.exe`
const previewInstallerUrl = `${GITHUB_URL}/releases/download/${previewTag}/${previewFilename}`
export const WINDOWS_PREVIEW = {
  version: previewVersion,
  installerUrl: previewInstallerUrl,
  checksumUrl: `${previewInstallerUrl}.sha256`,
  notesUrl: `${GITHUB_URL}/releases/tag/${previewTag}`,
}

const desktopVersion = '0.2.4'
const linuxVersion = '0.2.0'
const assets = `${GITHUB_URL}/releases/download/v${desktopVersion}`
export const downloads = [
  {
    platform: 'Windows',
    detail: 'Windows 10 or 11 · x64',
    instruction: 'Using 0.2.0 or 0.2.1? Download and run this installer once to enable future in-app updates.',
    action: 'Download installer',
    url: INSTALLER_URL,
  },
  {
    platform: 'macOS',
    detail: 'Version 0.2.4 · Intel and Apple silicon · macOS 11+',
    instruction: 'Open the disk image and drag Nodus into Applications.',
    alternate: `${assets}/Nodus-${desktopVersion}-macOS-universal.zip`,
    action: 'Download DMG',
    url: `${assets}/Nodus-${desktopVersion}-macOS-universal.dmg`,
  },
  {
    platform: 'Linux',
    detail: 'Legacy experimental 0.2.0 · x86-64 · glibc 2.44 or newer',
    instruction: 'Extract the archive, open the Nodus folder, and run ./nodus.',
    action: 'Download tar.gz',
    url: `${GITHUB_URL}/releases/download/v${linuxVersion}/Nodus-${linuxVersion}-Linux-x86_64.tar.gz`,
  },
]

export const PLATFORM_DOWNLOADS = [
  {
    platform: 'macOS',
    architecture: 'Version 0.2.4 · Apple silicon and Intel',
    filename: `Nodus-${desktopVersion}-macOS-universal.dmg`,
    instructions: 'Open the DMG and follow the included installation contents.',
  },
  {
    platform: 'Linux',
    architecture: 'Legacy experimental 0.2.0 · x86-64 · glibc 2.44 or newer',
    filename: `Nodus-${linuxVersion}-Linux-x86_64.tar.gz`,
    instructions: 'Extract the archive, open its Nodus folder, and run ./nodus.',
  },
].map((download) => {
  const version = download.platform === 'Linux' ? linuxVersion : desktopVersion
  const url = `${GITHUB_URL}/releases/download/v${version}/${download.filename}`
  return { ...download, url, checksumUrl: `${url}.sha256` }
})
