import Image from 'next/image'
import { ArrowDownRight, FileText, Folder, GitBranch, Link2, Search, Sparkles } from 'lucide-react'
import ProductStage from './product-stage'

// Bump RELEASE_VERSION to match each published GitHub release tag.
const RELEASE_VERSION = '0.1.1'
const INSTALLER_URL = `https://github.com/ANSHSINGH050404/Nodus/releases/latest/download/Nodus-Setup-${RELEASE_VERSION}.exe`
const CHECKSUM_URL = `${INSTALLER_URL}.sha256`
const RELEASE_NOTES_URL = `https://github.com/ANSHSINGH050404/Nodus/releases/tag/v${RELEASE_VERSION}`

const capabilities = [
  {
    number: '01',
    icon: Link2,
    title: 'Write in your own language.',
    copy: 'Connect thoughts with simple WikiLinks. Follow a thread as it grows, without changing how you write.',
    detail: '[[Ideas stay connected]]',
    className: 'feature-linking',
  },
  {
    number: '02',
    icon: Search,
    title: 'Find the thought you need.',
    copy: 'Search across your workspace, jump to a note in seconds, and see the backlinks that brought you here.',
    detail: 'Ctrl  P   Quick switcher',
    className: 'feature-search',
  },
  {
    number: '03',
    icon: GitBranch,
    title: 'See the shape of an idea.',
    copy: 'A local graph turns your links into a map. Zoom out for the whole workspace, or stay close to one note.',
    detail: 'A map made from your notes',
    className: 'feature-graph',
  },
]

function Logo({ footer = false }: { footer?: boolean }) {
  return (
    <a className={`brand${footer ? ' brand-footer' : ''}`} href="#top" aria-label="Nodus home">
      <Image src="/nodus-mark.svg" alt="" width={30} height={30} priority />
      <span>nodus</span>
    </a>
  )
}

export default function Home() {
  return (
    <main id="top">
      <header className="site-header wrap">
        <Logo />
        <nav className="main-nav" aria-label="Main navigation">
          <a href="#features">The workspace</a>
          <a href="#local-first">Local by nature</a>
          <a href="#start">Get started</a>
        </nav>
        <a className="nav-cta" href={INSTALLER_URL}>Download <ArrowDownRight size={15} /></a>
      </header>

      <section className="hero wrap" aria-labelledby="hero-title">
        <div className="hero-copy">
          <div className="eyebrow"><span className="eyebrow-dot" /> A local-first space for thought</div>
          <h1 id="hero-title">Your thoughts.<br /><span className="serif-italic">Connected.</span></h1>
          <p className="hero-subtitle">Write notes in Markdown. Follow the links between them. Keep every thought on your own computer.</p>
          <div className="hero-actions">
            <a className="button button-primary" href={INSTALLER_URL}>Download for Windows <ArrowDownRight size={16} /></a>
            <a className="text-link" href="#local-first">Made of plain files <ArrowDownRight size={15} /></a>
          </div>
        </div>
        <div className="hero-visual" aria-label="Preview of the Nodus notes workspace">
          <div className="visual-caption"><span>FIELD NOTES / IDEAS</span><span>LOCAL WORKSPACE</span></div>
          <ProductStage />
          <div className="visual-foot"><span>One note leads to another.</span><span className="visual-foot-mark">NODUS 01</span></div>
        </div>
        <a className="scroll-cue" href="#features" aria-label="Scroll to features"><span /> Scroll to explore</a>
      </section>

      <section className="intro-band" id="features">
        <div className="wrap intro-inner">
          <p className="section-kicker">A workspace that thinks like you do</p>
          <div className="intro-heading-row">
          <h2>Less filing.<br /><span className="serif-italic">More finding.</span></h2>
            <p className="intro-description">Ideas rarely stay in one place. Nodus helps your notes reflect that: connected, searchable, and always yours.</p>
          </div>
          <div className="feature-list">
            {capabilities.map(({ number, icon: Icon, title, copy, detail, className }) => (
              <article className={`feature-row ${className}`} key={number}>
                <span className="feature-number">{number}</span>
                <div className="feature-symbol"><Icon size={19} strokeWidth={1.6} /></div>
                <div className="feature-copy"><h3>{title}</h3><p>{copy}</p></div>
                <div className="feature-detail"><span className="detail-line" />{detail}</div>
              </article>
            ))}
          </div>
        </div>
      </section>

      <section className="local-section wrap" id="local-first">
        <div className="local-aside">
          <span className="section-kicker">A simple promise</span>
          <div className="local-stamp"><Folder size={20} strokeWidth={1.4} /><span>ON YOUR<br />MACHINE</span></div>
        </div>
        <div className="local-copy">
          <h2>Your notes are<br /><span className="serif-italic">just files.</span></h2>
          <p>Nodus works directly with a folder of Markdown files. No proprietary database between you and your writing. Open your notes in another editor, back them up your way, and keep control of the place your ideas live.</p>
          <div className="file-example"><div className="file-example-top"><span><Folder size={14} /> my-workspace</span><span>YOUR FILES</span></div><div className="file-row"><FileText size={15} /><span>Ideas.md</span><span className="file-ext">.md</span></div><div className="file-row"><FileText size={15} /><span>Reading notes.md</span><span className="file-ext">.md</span></div><div className="file-row"><FileText size={15} /><span>Daily</span><span className="file-ext">/ folder</span></div></div>
        </div>
      </section>

      <section className="closing" id="start">
        <div className="wrap closing-inner">
          <div className="closing-mark"><Image src="/nodus-mark.svg" alt="" width={44} height={44} /></div>
          <p className="section-kicker">Early days. Solid foundations.</p>
          <h2>Make room for<br /><span className="serif-italic">the next connection.</span></h2>
          <p className="closing-copy">Nodus is under active development. The local-first core is taking shape, one thoughtful feature at a time.</p>
          <a className="button button-light" href={INSTALLER_URL}>Download Nodus for Windows <ArrowDownRight size={16} /></a>
          <p className="download-meta">Free · Windows 10/11 · No account required</p>
          <p className="download-meta"><a href={CHECKSUM_URL}>Verify checksum</a> · <a href={RELEASE_NOTES_URL} target="_blank" rel="noreferrer">Release notes</a></p>
          <div className="closing-foot"><span>Built for your thoughts, by Nodus.</span><span>Markdown in · connections out</span></div>
        </div>
      </section>

      <footer className="site-footer wrap"><Logo footer /><span>© 2026 Nodus</span><a href="#top">Back to top ↑</a><span className="footer-note"><Sparkles size={13} /> Your knowledge, interconnected.</span></footer>
    </main>
  )
}
