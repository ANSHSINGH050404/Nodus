import assert from 'node:assert/strict'
import test from 'node:test'
import {
  CHECKSUM_URL,
  INSTALLER_URL,
  PLATFORM_DOWNLOADS,
  RELEASE_NOTES_URL,
} from '../app/release.ts'

test('published Windows installer and checksum use the same fixed release', () => {
  assert.equal(
    INSTALLER_URL,
    'https://github.com/ANSHSINGH050404/Nodus/releases/download/v0.2.11/Nodus-Setup-0.2.11.exe',
  )
  assert.equal(CHECKSUM_URL, `${INSTALLER_URL}.sha256`)
  assert.equal(
    RELEASE_NOTES_URL,
    'https://github.com/ANSHSINGH050404/Nodus/releases/tag/v0.2.11',
  )
})

test('other platforms point to published versioned packages and checksums', () => {
  assert.deepEqual(
    PLATFORM_DOWNLOADS.map(({ platform, url, checksumUrl }) => ({ platform, url, checksumUrl })),
    [
      {
        platform: 'macOS',
        url: 'https://github.com/ANSHSINGH050404/Nodus/releases/download/v0.2.11/Nodus-0.2.11-macOS-universal.dmg',
        checksumUrl: 'https://github.com/ANSHSINGH050404/Nodus/releases/download/v0.2.11/Nodus-0.2.11-macOS-universal.dmg.sha256',
      },
      {
        platform: 'Linux',
        url: 'https://github.com/ANSHSINGH050404/Nodus/releases/download/v0.2.11/Nodus-0.2.11-Linux-x86_64.tar.gz',
        checksumUrl: 'https://github.com/ANSHSINGH050404/Nodus/releases/download/v0.2.11/Nodus-0.2.11-Linux-x86_64.tar.gz.sha256',
      },
    ],
  )
})
