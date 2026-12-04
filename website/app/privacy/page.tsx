import Link from 'next/link'
import HelpNav from '../help-nav'

export const metadata = { title: 'Privacy and local storage | Nodus', alternates: { canonical: '/privacy' } }

export default function PrivacyPage() {
  return <main className="guide-page" id="main-content">
    <Link className="brand" href="/">← Nodus home</Link>
    <h1>Your notes stay with you.</h1>
    <p>Nodus is a local-first desktop app. It has no account service or hosted note storage. The app does not send your note contents to an analytics or AI service.</p>
    <h2>Files and recovery copies</h2>
    <p>Your workspace contains ordinary Markdown notes and attachments. Session preferences live in the operating system’s Nodus configuration directory. Note history, unsaved drafts, and recoverable deleted entries are also stored locally outside the workspace, under Nodus in the operating system’s application-data directory.</p>
    <p>Recovery copies can contain sensitive or deleted text. Removing a workspace file does not remove every recovery copy. Manage recovery entries through Recovery and Trash. These local copies are not encrypted by Nodus and are not an off-device backup. Use device encryption and a separate backup for sensitive work.</p>
    <h2>When the desktop app connects</h2>
    <ul><li>Update checks contact GitHub Releases at startup and periodically while open. GitHub receives connection information such as your IP address and the Nodus user agent.</li>
      <li>Downloading an update contacts GitHub’s download infrastructure. Windows checks the package’s SHA-256 checksum before installation.</li>
      <li>Optional Git sync uses the remote and credentials you configured in Git. Your selected Git provider receives the repository data you push.</li>
      <li>Opening an external web or mail link hands it to your system’s default application.</li></ul>
    <h2>This website</h2>
    <p>The site has no application analytics or advertising tracker configured. It stores your optional sound preference in browser local storage under <code>nodus-sound</code>. Clear site data in your browser to remove it. Audio is synthesized in your browser.</p>
    <p>The hosting and download providers process requests to serve pages and files and may retain operational logs. Fonts are served as part of the website. GitHub links and downloads take you to GitHub.</p>
    <h2>Reports you choose to share</h2>
    <p>GitHub issues are public. Remove private note contents, workspace paths, credentials, and personal information before attaching logs or screenshots. Use the private security-reporting link on the support page for security problems.</p>
    <HelpNav />
  </main>
}
