import Link from 'next/link'
import { downloads, RELEASE_NOTES_URL, RELEASE_VERSION } from '../release'
import DownloadButton from '../download-button'
import HelpNav from '../help-nav'

export const metadata = { title: 'Download Nodus for desktop', alternates: { canonical: '/download' } }

export default function DownloadPage() {
  return (
    <main className="download-page">
      <Link className="brand" href="/" aria-label="Nodus home">← Nodus</Link>
      <h1>Download <em>Nodus.</em></h1>
      <p className="download-version">Version {RELEASE_VERSION} · <Link href="/changelog">Changelog</Link> · <a href={RELEASE_NOTES_URL}>Release notes</a></p>
      <DownloadButton installer />
      <p className="package-detail">New here? Read the <Link href="/guide">installation and recovery guide</Link>. Keep a separate backup of important notes.</p>
      <p className="package-detail">The Windows installer is unsigned and may show an unknown-publisher warning. Verify its checksum before installing. Nodus can download and install updates itself on Windows, macOS, and Linux when the install folder is writable.</p>
      <h2 id="platforms">All desktop downloads</h2>
      {downloads.map(({ platform, detail, url, action, instruction, alternate }) => (
        <section key={platform} className="download-row">
          <div><h3>{platform}</h3><p>{detail}</p></div>
          <div>
            <a href={url} aria-label={`${action} for ${platform}`}>{action}</a>
            {alternate && <> · <a href={alternate}>Universal ZIP</a></>}
            <p>{instruction}</p>
            {platform === 'macOS' && <p>The current {RELEASE_VERSION} package is ad-hoc signed without a verified Developer ID or Apple notarization and may be blocked by macOS. Review the installation steps before downloading.</p>}
            <p><Link href={`/guide#install-${platform.toLowerCase()}`}>{platform} installation steps</Link></p>
            <details><summary>Verify download</summary><a href={url + '.sha256'}>{action.replace('Download ', '')} checksum</a>
              {alternate && <> · <a href={alternate + '.sha256'}>ZIP checksum</a></>}
            </details>
          </div>
        </section>
      ))}
      <h2>After installation</h2>
      <p>Launch Nodus and choose <strong>Create Workspace</strong> for a new notes folder, or <strong>Open Workspace</strong> for existing Markdown notes. <Link href="/guide#first-note">Create and save your first note</Link>.</p>
      <HelpNav />
    </main>
  )
}
