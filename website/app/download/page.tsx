import Link from 'next/link'
import { downloads, RELEASE_NOTES_URL, RELEASE_VERSION } from '../release'
import DownloadButton from '../download-button'

export const metadata = { title: 'Download Nodus for desktop' }

export default function DownloadPage() {
  return (
    <main className="download-page">
      <Link className="brand" href="/" aria-label="Nodus home">← Nodus</Link>
      <h1>Download <em>Nodus.</em></h1>
      <p className="download-version">Version {RELEASE_VERSION} · <Link href="/changelog">Changelog</Link> · <a href={RELEASE_NOTES_URL}>Release notes</a></p>
      <DownloadButton installer />
      <h2 id="platforms">All desktop downloads</h2>
      {downloads.map(({ platform, detail, url, action, instruction, alternate }) => (
        <section key={platform} className="download-row">
          <div><h3>{platform}</h3><p>{detail}</p></div>
          <div>
            <a href={url} aria-label={`${action} for ${platform}`}>{action}</a>
            {alternate && <> · <a href={alternate}>Universal ZIP</a></>}
            <p>{instruction}</p>
            <details><summary>Verify download</summary><a href={url + '.sha256'}>{action.replace('Download ', '')} checksum</a>
              {alternate && <> · <a href={alternate + '.sha256'}>ZIP checksum</a></>}
            </details>
          </div>
        </section>
      ))}
    </main>
  )
}
