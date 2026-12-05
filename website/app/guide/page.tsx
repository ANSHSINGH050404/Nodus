import Link from 'next/link'
import HelpNav from '../help-nav'

export const metadata = { title: 'Getting started, recovery and compatibility | Nodus', alternates: { canonical: '/guide' } }

export default function GuidePage() {
  return <main className="guide-page" id="main-content">
    <Link className="brand" href="/">← Nodus home</Link>
    <h1>Your first connected notes.</h1>
    <p>Start with a copy of a small workspace while you learn the app. Keep a separate backup of important notes and attachments.</p>
    <h2>Install and write</h2>
    <ol><li><Link href="/download">Download the package for your platform</Link>. Use its checksum link to compare the SHA-256 hash before opening it.</li>
      <li>Install and launch Nodus. Create a workspace or choose an existing Markdown folder. Review its path before confirming.</li>
      <li>Create a note called Project and another called Ideas. In Project, write <code>[[Ideas]]</code> to connect them.</li>
      <li>Use Ctrl/Cmd+S to save. Autosave also runs after typing pauses. Use Ctrl/Cmd+P to switch notes and Ctrl/Cmd+Shift+F to search.</li>
      <li>Open the command palette with Ctrl/Cmd+Shift+P to explore backlinks, daily notes, workspace health, and recovery.</li></ol>
    <h2>Recover a draft or deletion</h2>
    <p>Open <strong>Recovery and Trash</strong> from the command palette. Preview an unsaved draft alongside current disk contents, then restore a separate recovered note. Deleted entries can be restored without overwriting a new file at the original path. Review the recovered contents before removing recovery entries.</p>
    <p>For an earlier saved version, open the active note’s history from the command palette. Recovery and history live on this device. For drive failure or device loss, back up both your workspace and any recovery data you need onto another device or disk.</p>
    <h2>Compatibility and limits</h2>
    <ul><li>Notes are UTF-8 Markdown. Common headings, lists, tasks, tables, WikiLinks, images, callouts, and local math are supported.</li>
      <li>Reading preview is bounded to the first 500 source lines. Source editing preserves the full file. Raw HTML is displayed as text.</li>
      <li>Live Preview is an inline editing mode, not a block WYSIWYG editor.</li>
      <li>Nodus does not run Obsidian plugins or provide a native mobile app or hosted sync. Template extensions are data-only Markdown.</li>
      <li>Before moving notes between folders, check relative Markdown and image links. Incoming WikiLinks and relative paths need review after renames and moves.</li>
      <li>Git sync requires Git, a configured remote, credentials, and committed local changes. It pulls with rebase and pushes; it does not stage or commit for you. Resolve Git conflicts before continuing.</li>
      <li>Linux packages are built on Ubuntu 22.04 (x86-64, glibc 2.35 or newer); see the included runtime requirements file.</li></ul>
    <h2>Update safely</h2>
    <p>Users on 0.2.0 or 0.2.1 need to download and install a newer package manually once because those versions have a broken update transport. Windows 0.2.2 supports verified in-app downloads and restart for later updates. macOS and Linux use manual installation. Save your work and keep a backup before updating.</p>
    <HelpNav />
  </main>
}
