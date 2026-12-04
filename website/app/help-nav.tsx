import Link from 'next/link'

export default function HelpNav() {
  return <nav className="help-nav" aria-label="Help and information">
    <Link href="/guide">Getting started</Link>
    <Link href="/support">Support</Link>
    <Link href="/privacy">Privacy</Link>
    <Link href="/download">Downloads</Link>
  </nav>
}
