import Link from 'next/link'
import SiteHeader from './site-header'
import GraphField from './graph-field'
import QuickSwitcher from './quick-switcher'
import LinkCard from './link-card'
import ProductStage from './product-stage'
import { GITHUB_URL } from './release'

export const metadata = { alternates: { canonical: '/' } }

export default function Home() {
  return (
    <main id="top" className="redesign-home">
      <SiteHeader />
      <section className="concept-hero concept-width" aria-labelledby="hero-title">
        <div>
          <h1 id="hero-title">Write it down.<br />Watch it connect.</h1>
          <p>A local-first notebook for thoughts<br className="desktop-break" /> that refuse to stay in one place.<br className="desktop-break" /> Plain Markdown, honest links.</p>
          <Link className="concept-button" href="/download">Download Nodus <span aria-hidden="true">→</span></Link>
        </div>
        <svg className="constellation" viewBox="0 0 440 440" role="img" aria-label="Five notes connected by a thread">
          <path d="M72 184 184 110 315 164 260 286 126 308" fill="none" stroke="#a8d5c2" strokeWidth="2" />
          {[[72, 184], [184, 110], [315, 164], [260, 286], [126, 308]].map(([cx, cy]) => <circle key={cx} cx={cx} cy={cy} r="9" fill="#e7cb8f" />)}
        </svg>
      </section>
      <section className="concept-section concept-width" id="workspace" aria-labelledby="workspace-title">
        <p className="concept-label">01 / Workspace</p>
        <div className="concept-heading">
          <h2 id="workspace-title">A calmer place to think.</h2>
          <p>Write in plain Markdown. Keep your notes organized, connected and close at hand.</p>
        </div>
        <div className="concept-workspace">
          <div className="concept-notebook" aria-label="A connected notebook preview">
            <aside><strong>Nodus</strong><span>Search</span><span>All notes</span><span>Daily notes</span><span>Ideas</span></aside>
            <div><h3>A connected notebook</h3><p>Capture a thought. Link it to another.<br />Your notes grow into a web of ideas.</p></div>
          </div>
        </div>
        <details className="concept-demo"><summary>Explore the workspace</summary><ProductStage /></details>
      </section>
      <section className="concept-section concept-width" id="instruments" aria-labelledby="instruments-title">
        <p className="concept-label">02 / Instruments</p><h2 id="instruments-title">Find the thread.</h2>
        <div className="concept-instruments">
          <details className="concept-tool"><summary><h3>Quick switcher</h3><p>Jump to any note without breaking flow.</p><span>Try it ↗</span></summary><QuickSwitcher /></details>
          <details className="concept-tool"><summary><h3>Links &amp; backlinks</h3><p>Follow ideas in both directions.</p><span>Follow a link ↗</span></summary><LinkCard /></details>
          <details className="concept-tool"><summary><h3>Graph view</h3><p>See connections at a glance.</p><span>Explore the graph ↗</span></summary><GraphField /></details>
        </div>
      </section>
      <section className="concept-section concept-local concept-width" id="local-first" aria-labelledby="local-title">
        <p className="concept-label">03 / Local-first</p>
        <div className="concept-heading"><h2 id="local-title">Your notes. Your files.</h2><p>Plain Markdown files live on your device.<br />Your thoughts stay yours.</p></div>
        <Link className="concept-button concept-button-gold" href="/download">Download Nodus <span aria-hidden="true">→</span></Link>
      </section>
      <footer className="concept-footer concept-width">
        <a href="#top">Nodus · Local-first notes</a>
        <nav aria-label="Footer"><Link href="/guide">Guide</Link><Link href="/support">Support</Link><Link href="/privacy">Privacy</Link><Link href="/changelog">Changelog</Link><a href={GITHUB_URL} target="_blank" rel="noreferrer">GitHub ↗</a></nav>
      </footer>
    </main>
  )
}
