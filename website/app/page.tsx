import Image from 'next/image'
export const metadata = { alternates: { canonical: '/' } }
import {
  ArrowDownRight,
  ArrowUpRight,
  FileText,
  Folder,
  FolderOpen,
  LockKeyhole,
  WifiOff,
} from 'lucide-react'
import FooterWord from './footer-word'
import GraphCard from './graph-card'
import GraphField from './graph-field'
import LinkCard from './link-card'
import ProductStage from './product-stage'
import QuickSwitcher from './quick-switcher'
import SiteHeader from './site-header'
import SoundInvite from './sound-invite'
import {
  CHECKSUM_URL,
  GITHUB_URL,
  INSTALLER_URL,
  INSTALLER_FILENAME,
  PLATFORM_DOWNLOADS,
  RELEASE_NOTES_URL,
  RELEASE_VERSION,
  WINDOWS_PREVIEW,
} from './release'

const promises = [
  {
    icon: FolderOpen,
    title: 'Plain Markdown',
    copy: 'Every note is a file you can read, move, or back up with anything.',
  },
  {
    icon: WifiOff,
    title: 'Works offline',
    copy: 'No account, no sync service, no connection required to think.',
  },
  {
    icon: LockKeyhole,
    title: 'Yours to keep',
    copy: 'Point Nodus at any folder. Leave whenever you like. Nothing is held hostage.',
  },
]

function FooterMark() {
  return (
    <a className="footer-brand" href="#top" aria-label="Nodus home">
      <Image src="/nodus-mark.svg" alt="" width={26} height={26} />
      <span>nodus</span>
    </a>
  )
}

export default function Home() {
  return (
    <main id="top">
      <SiteHeader />

      <section className="hero" aria-labelledby="hero-title">
        <div className="hero-copy">
          <div className="hero-eyebrow">
            <span className="status">
              <span className="status-dot" aria-hidden="true" />
              V{RELEASE_VERSION} — AVAILABLE NOW
            </span>
            <span className="eyebrow-rule" aria-hidden="true" />
            <span>WINDOWS 10 / 11 · X64</span>
          </div>

          <h1 id="hero-title">
            <span className="hero-line">Write it down.</span>
            <span className="hero-line hero-line-second">
              Watch it <em>connect.</em>
            </span>
          </h1>

          <p className="hero-lede">
            Nodus is a local-first notebook for thoughts that refuse to stay in one
            place. Plain Markdown, honest links, and a map you build just by writing.
          </p>

          <div className="hero-actions">
            <a className="button button-primary" href={INSTALLER_URL}>
              <span>Download for Windows</span>
              <ArrowDownRight size={16} aria-hidden="true" />
            </a>
            <a className="button button-quiet" href="#workspace">
              <span>Explore the workspace</span>
              <ArrowDownRight size={15} aria-hidden="true" />
            </a>
          </div>

          <div className="hero-under">
            <span className="hero-meta">FREE · NO ACCOUNT · WINDOWS X64</span>
            <SoundInvite />
          </div>
        </div>

        <div className="hero-visual">
          <GraphField />
        </div>

        <div className="hero-foot">
          <a className="scroll-cue" href="#workspace">
            <span className="scroll-track" aria-hidden="true">
              <i />
            </span>
            <span>Scroll to explore</span>
          </a>
          <span className="hero-coord">SAMPLE VAULT / FIELD NOTES</span>
          <span className="hero-coord">NODUS · EST. 2026</span>
        </div>
      </section>

      <div className="ticker" aria-hidden="true">
        <div className="ticker-track">
          {[0, 1].map((set) => (
            <div className="ticker-set" key={set}>
              <span>PLAIN MARKDOWN</span>
              <i>✦</i>
              <span>WIKILINKS</span>
              <i>✦</i>
              <span>BACKLINKS</span>
              <i>✦</i>
              <span>QUICK SWITCHER</span>
              <i>✦</i>
              <span>LOCAL GRAPH</span>
              <i>✦</i>
              <span>WORKS OFFLINE</span>
              <i>✦</i>
              <span>NO ACCOUNT</span>
              <i>✦</i>
              <span>YOUR FILES</span>
              <i>✦</i>
            </div>
          ))}
        </div>
      </div>

      <section className="workspace-section" id="workspace">
        <div className="section-wrap">
          <div className="section-label">
            <span className="label-index">01</span>
            <span>THE WORKSPACE</span>
          </div>

          <div className="section-head-row">
            <h2>
              A desk for thoughts
              <br />
              that <em>refuse to sit still.</em>
            </h2>
            <div className="section-aside">
              <p>
                Open a note. Follow a link. Watch the backlinks gather. Nodus keeps
                the writing in front and the structure underneath.
              </p>
              <span className="aside-note">A NOTE IN MOTION / IDEAS.MD</span>
            </div>
          </div>

          <div className="stage-shell">
            <div className="stage-caption">
              <span className="stage-live">
                <i aria-hidden="true" />
                LIVE WORKSPACE
              </span>
              <div className="stage-legend" aria-hidden="true">
                <span>WRITE</span>
                <span>LINK</span>
                <span>FIND</span>
                <span>MAP</span>
              </div>
            </div>
            <ProductStage />
            <div className="stage-foot">
              <span>FIELD NOTES / IDEAS.MD</span>
              <span>SAVED LOCALLY · JUST NOW</span>
            </div>
          </div>
        </div>
      </section>

      <section className="instruments-section" id="instruments">
        <div className="section-wrap">
          <div className="section-label">
            <span className="label-index">02</span>
            <span>INSTRUMENTS</span>
          </div>

          <div className="section-head-row">
            <h2>
              Small tools.
              <br />
              <em>A longer train of thought.</em>
            </h2>
            <div className="section-aside">
              <p>
                Nothing here needs a manual. The quick switcher is a keystroke, the
                graph is a glance, and links are just words with somewhere to go.
              </p>
            </div>
          </div>

          <div className="bento">
            <article className="bento-card card-switcher">
              <div className="card-top">
                <span className="card-index">01</span>
                <span className="card-kicker">FIND</span>
              </div>
              <div className="card-copy">
                <h3>The quick switcher.</h3>
                <p>
                  Find a note by the half-remembered phrase. Two letters and a hunch
                  are enough. Try it — the palette is live.
                </p>
              </div>
              <QuickSwitcher />
            </article>

            <article className="bento-card card-links">
              <div className="card-top">
                <span className="card-index">02</span>
                <span className="card-kicker">LINK</span>
              </div>
              <div className="card-copy">
                <h3>Links that read like writing.</h3>
                <p>
                  Write <code>[[The art of noticing]]</code> and Nodus turns it into
                  a thread. Hover the link.
                </p>
              </div>
              <LinkCard />
            </article>

            <article className="bento-card card-backlinks">
              <div className="card-top">
                <span className="card-index">03</span>
                <span className="card-kicker">RETURN</span>
              </div>
              <div className="card-copy">
                <h3>Nothing gets lost in the margins.</h3>
                <p>
                  Every mention leaves a trail back. Backlinks show you where an idea
                  has already been thinking.
                </p>
              </div>

              <div className="backlinks-demo">
                <div className="backlink-note">
                  <span className="backlink-note-label">IDEAS WORTH FOLLOWING</span>
                  <p>
                    They connect to what we’ve read, questions we’re carrying, and{' '}
                    <mark>conversations that stay with us.</mark>
                  </p>
                </div>
                <div className="mention-list">
                  <div className="mention-head">
                    <span>LINKED MENTIONS</span>
                    <span>03 NOTES</span>
                  </div>
                  {[
                    ['The art of noticing', 'Small details, kept close, become material.'],
                    ['Reading notes', 'Lines underlined, and the thoughts they left behind.'],
                    ['On writing', 'Thinking with the door closed, then open.'],
                  ].map(([title, quote], index) => (
                    <div className="mention-row" key={title}>
                      <span className="mention-number">0{index + 1}</span>
                      <div>
                        <strong>{title}</strong>
                        <span>“{quote}”</span>
                      </div>
                      <span className="mention-count">{index + 2}</span>
                    </div>
                  ))}
                </div>
              </div>
            </article>

            <article className="bento-card card-graph">
              <div className="card-top">
                <span className="card-index">04</span>
                <span className="card-kicker">SEE</span>
              </div>
              <div className="card-copy">
                <h3>See the shape of your thinking.</h3>
                <p>
                  The graph is not a dashboard. It’s the map your notes drew while
                  you were busy writing.
                </p>
              </div>
              <GraphCard />
              <div className="graph-card-foot">
                <span>24 NOTES</span>
                <span>48 LINKS</span>
                <span>ONE WORKSPACE</span>
              </div>
            </article>
          </div>
        </div>
      </section>

      <section className="local-section" id="local-first">
        <div className="section-wrap">
          <div className="section-label">
            <span className="label-index">03</span>
            <span>LOCAL BY NATURE</span>
          </div>

          <div className="local-grid">
            <div className="local-copy">
              <h2>
                No cloud.
                <br />
                No lock-in.
                <br />
                <em>Just files.</em>
              </h2>
              <p>
                Nodus works directly with a folder of Markdown files. No proprietary
                database between you and your writing. Open your notes in another
                editor, back them up your way, and keep control of the place your
                ideas live.
              </p>

              <ul className="promise-list">
                {promises.map(({ icon: Icon, title, copy }) => (
                  <li key={title}>
                    <span className="promise-icon">
                      <Icon size={17} strokeWidth={1.5} aria-hidden="true" />
                    </span>
                    <div>
                      <strong>{title}</strong>
                      <span>{copy}</span>
                    </div>
                  </li>
                ))}
              </ul>
            </div>

            <div className="vault-demo">
              <div className="vault-bar">
                <span className="traffic" aria-hidden="true">
                  <i />
                  <i />
                  <i />
                </span>
                <span className="vault-name">field-notes</span>
                <span className="vault-badge">LOCAL</span>
              </div>

              <div className="vault-columns">
                <div className="vault-files">
                  <span className="vault-files-label">VAULT</span>
                  <div className="tree-row tree-root">
                    <Folder size={14} aria-hidden="true" />
                    <span>field-notes</span>
                    <span>24</span>
                  </div>
                  <div className="tree-row is-active">
                    <FileText size={14} aria-hidden="true" />
                    <span>Ideas.md</span>
                    <span>2.4 KB</span>
                  </div>
                  <div className="tree-row">
                    <FileText size={14} aria-hidden="true" />
                    <span>Reading notes.md</span>
                    <span>1.8 KB</span>
                  </div>
                  <div className="tree-row">
                    <FileText size={14} aria-hidden="true" />
                    <span>The art of noticing.md</span>
                    <span>3.1 KB</span>
                  </div>
                  <div className="tree-row">
                    <Folder size={14} aria-hidden="true" />
                    <span>Daily</span>
                    <span>07</span>
                  </div>
                  <div className="tree-row">
                    <FileText size={14} aria-hidden="true" />
                    <span>Graph view.md</span>
                    <span>0.9 KB</span>
                  </div>
                  <div className="vault-files-note">Everything above is a plain file.</div>
                </div>

                <div className="vault-file-view">
                  <div className="file-view-bar">
                    <span>Ideas.md</span>
                    <span>MARKDOWN</span>
                  </div>
                  <pre>
                    <span className="code-line">
                      <i>01</i>---
                    </span>
                    <span className="code-line">
                      <i>02</i>title: Ideas worth following
                    </span>
                    <span className="code-line">
                      <i>03</i>tags: [ideas, notes]
                    </span>
                    <span className="code-line">
                      <i>04</i>---
                    </span>
                    <span className="code-line">
                      <i>05</i>
                    </span>
                    <span className="code-line">
                      <i>06</i>The best ideas rarely arrive alone.
                    </span>
                    <span className="code-line">
                      <i>07</i>
                    </span>
                    <span className="code-line">
                      <i>08</i>They connect to what we’ve read, the
                    </span>
                    <span className="code-line">
                      <i>09</i>questions we carry, and the conversations
                    </span>
                    <span className="code-line">
                      <i>10</i>that stay with us.
                    </span>
                    <span className="code-line">
                      <i>11</i>
                    </span>
                    <span className="code-line">
                      <i>12</i>[<span className="tok-link">[The art of noticing</span>]]
                    </span>
                    <span className="code-line">
                      <i>13</i>[<span className="tok-link">[Small systems, big change</span>]]
                    </span>
                  </pre>
                </div>
              </div>

              <div className="vault-foot">
                <span>
                  <i className="status-dot" aria-hidden="true" /> All changes saved
                </span>
                <span>NO DATABASE · NO ACCOUNT</span>
              </div>
            </div>
          </div>
        </div>
      </section>

      <section className="closing" id="start">
        <div className="closing-orbits" aria-hidden="true">
          <span className="orbit orbit-one" />
          <span className="orbit orbit-two" />
          <span className="orbit orbit-three" />
          <i className="orbit-node node-one" />
          <i className="orbit-node node-two" />
          <i className="orbit-node node-three" />
        </div>

        <div className="section-wrap closing-inner">
          <div className="section-label is-centered">
            <span className="label-index">04</span>
            <span>BEGIN</span>
          </div>
          <h2>
            Make room for{' '}
            <br />
            <em>the next connection.</em>
          </h2>
          <p className="closing-copy">
            Nodus is under active development. The local-first core is taking shape,
            one thoughtful feature at a time.
          </p>
          <a className="button button-primary button-large" href={INSTALLER_URL}>
            <span>Download Nodus for Windows</span>
            <ArrowDownRight size={17} aria-hidden="true" />
          </a>
          <div className="closing-meta">
            <span>
              V{RELEASE_VERSION} · FREE · WINDOWS 10/11 X64 · NO ACCOUNT
            </span>
            <span>
              <a href={CHECKSUM_URL}>Verify checksum</a>
              <i>·</i>
              <a href="/changelog">
                Changelog <ArrowUpRight size={11} aria-hidden="true" />
              </a>
            </span>
          </div>
          <div className="install-guide" aria-labelledby="install-title">
            <p className="install-note">
              <a href={WINDOWS_PREVIEW.notesUrl}>Try the unsigned Windows {WINDOWS_PREVIEW.version} preview</a>.
              {' '}This prerelease is a manual download and may show an unknown-publisher warning.
            </p>
            <h3 id="install-title">From download to your first note</h3>
            <ol>
              <li>Save <code>{INSTALLER_FILENAME}</code> to your computer.</li>
              <li>Open it from Downloads and follow the setup steps.</li>
              <li>Launch Nodus and choose Open Workspace to select your notes folder.</li>
            </ol>
            <p className="install-note">
              The Windows installer is unsigned. Windows may show an unknown
              publisher warning. Check the checksum before opening the file.
            </p>
            <div className="platform-downloads">
              {PLATFORM_DOWNLOADS.map((download) => (
                <div key={download.platform}>
                  <h4>{download.platform}</h4>
                  <p>{download.architecture}</p>
                  <div className="platform-links">
                    <a href={download.url}>Download {download.platform}</a>
                    <a href={download.checksumUrl}>SHA-256</a>
                  </div>
                  <p>{download.instructions}</p>
                </div>
              ))}
            </div>
            <a href={`${RELEASE_NOTES_URL}#assets`}>
              All release files and installation notes
              <ArrowUpRight size={12} aria-hidden="true" />
            </a>
          </div>
          <div className="closing-signoff" aria-hidden="true">
            <span>MARKDOWN IN</span>
            <span className="signoff-rule" />
            <span>CONNECTIONS OUT</span>
          </div>
        </div>
      </section>

      <footer className="site-footer">
        <div className="section-wrap footer-inner">
          <div className="footer-intro">
            <FooterMark />
            <p>Your knowledge, interconnected.</p>
          </div>
          <nav className="footer-nav" aria-label="Footer">
            <a href="/guide">Getting started</a>
            <a href="/support">Support</a>
            <a href="/privacy">Privacy</a>
            <a href="#workspace">Workspace</a>
            <a href="#instruments">Instruments</a>
            <a href="#local-first">Local-first</a>
            <a href={GITHUB_URL} target="_blank" rel="noreferrer">
              GitHub <ArrowUpRight size={11} aria-hidden="true" />
            </a>
            <a href="/changelog">
              Changelog <ArrowUpRight size={11} aria-hidden="true" />
            </a>
          </nav>
          <div className="footer-legal">
            <span>© 2026 Nodus</span>
            <span>Built for focus. Runs on your machine.</span>
          </div>
        </div>
        <FooterWord />
      </footer>
    </main>
  )
}
