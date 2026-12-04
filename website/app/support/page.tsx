import Link from 'next/link'
import HelpNav from '../help-nav'
import { GITHUB_URL } from '../release'

export const metadata = { title: 'Support and report a problem | Nodus', alternates: { canonical: '/support' } }

export default function SupportPage() {
  return <main className="guide-page" id="main-content">
    <Link className="brand" href="/">← Nodus home</Link>
    <h1>Get help with Nodus.</h1>
    <p>Nodus is under active development. For installation, recovery, and compatibility, start with the <Link href="/guide">getting-started guide</Link>.</p>
    <h2>Report a problem</h2>
    <p><a href={`${GITHUB_URL}/issues/new?template=bug_report.yml`}>Open a bug report on GitHub</a>. Include your Nodus version, operating system, what you did, what you expected, and what happened. A small synthetic Markdown example is more useful than a private workspace.</p>
    <p>You need a GitHub account to submit an issue. <a href={`${GITHUB_URL}/issues`}>Browse existing reports</a> first to find known problems and workarounds.</p>
    <h2>If a note seems missing</h2>
    <p>Keep the workspace and local recovery data. Avoid repeatedly replacing files. Open Recovery and Trash from the command palette and compare a draft with the file on disk. Recovery restores a separate note so you can inspect it safely.</p>
    <h2>Security problems</h2>
    <p><a href={`${GITHUB_URL}/security/advisories/new`}>Report a vulnerability privately through GitHub</a>. Do not publish exploit details or credentials in an issue. If private reporting is unavailable, follow the repository’s Security policy.</p>
    <HelpNav />
  </main>
}
