import Link from 'next/link'
import { RELEASE_NOTES_URL, RELEASE_VERSION } from '../release'

export const metadata = { title: 'Changelog | Nodus' }

export default function ChangelogPage() {
  return (
    <main className="download-page">
      <Link className="brand" href="/">← Nodus home</Link>
      <h1>What’s new in <em>Nodus.</em></h1>
      <article>
        <h2>Version {RELEASE_VERSION}</h2>
        <p className="download-version">Published <time dateTime="2026-12-01">December 1, 2026</time></p>
        <section className="download-row">
          <h3>Markdown editing</h3>
          <ul>
            <li>Live Preview keeps formatting readable while Markdown remains editable.</li>
            <li>Switch between Live Preview, Source, and Reading modes.</li>
            <li>Follow WikiLinks with Ctrl/Cmd-click.</li>
            <li>Fixed input registration that prevented typing into notes.</li>
          </ul>
        </section>
        <section className="download-row">
          <h3>Graph exploration</h3>
          <ul>
            <li>Animated notes, curved connections, and focused relationship tracing.</li>
            <li>Use arrow keys to trace notes, Enter to open, and Escape to clear the trace.</li>
            <li>Optional motion and stereo sound controls. Sound starts off.</li>
          </ul>
        </section>
        <section className="download-row">
          <h3>Desktop downloads</h3>
          <p>Windows installer, universal macOS DMG and ZIP, and Linux x86-64 archive, with SHA-256 checksums. The Linux package requires glibc 2.44 or newer.</p>
        </section>
        <p className="download-version">These notes describe the published 0.2.0 packages. Version 0.2.1 is not published yet.</p>
        <p className="download-version"><Link href="/download">Download Nodus</Link> · <a href={RELEASE_NOTES_URL}>Full release notes on GitHub</a></p>
      </article>
    </main>
  )
}
