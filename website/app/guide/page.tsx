import Link from 'next/link'
import { RELEASE_VERSION } from '../release'
import HelpNav from '../help-nav'

export const metadata = { title: 'Getting started, recovery and compatibility | Nodus', alternates: { canonical: '/guide' } }

export default function GuidePage() {
  return <main className="guide-page" id="main-content">
    <Link className="brand" href="/">← Nodus home</Link>
    <h1>Your first connected notes.</h1>
    <p>No account is needed. Create a workspace for new notes, or open a folder of existing Markdown notes. Keep a separate backup of important notes and attachments.</p>
    <h2>Install on your platform</h2>
    <p><Link href="/download">Download the package for your platform</Link>. Each platform lists its available version and requirements. Use its checksum link to compare the SHA-256 hash before opening it.</p>
    <h3 id="install-windows">Windows</h3>
    <p>Open the downloaded <code>Nodus-Setup-*.exe</code> from Downloads and follow Setup. Leave <strong>Launch Nodus</strong> selected at the end, or open Nodus from the Start menu. The current Windows installer is unsigned and may show an unknown-publisher warning; verify the checksum before installing. Read the <a href="https://learn.microsoft.com/windows/apps/package-and-deploy/smartscreen-reputation">Microsoft guidance for SmartScreen warnings</a> if Windows blocks the installer.</p>
    <h3 id="install-macos">macOS</h3>
    <p>Open the downloaded DMG, drag <strong>Nodus</strong> into <strong>Applications</strong>, then launch Nodus from Applications. If you chose the ZIP instead, extract it and move Nodus.app into Applications first. Eject the disk image after copying the app.</p>
    <p>The current macOS {RELEASE_VERSION} package is ad-hoc signed without a verified Developer ID or Apple notarization and may be blocked by macOS. Check the download source, version, and checksum. If you choose to trust the app, follow the <a href="https://support.apple.com/en-us/102445">Apple instructions for opening an app from an unidentified developer</a>. Keep system security protections enabled. See <Link href="/support">Support</Link> if you are unsure.</p>
    <h3 id="install-linux">Linux</h3>
    <p>Extract the tar.gz archive. Open a terminal in the extracted <strong>Nodus</strong> folder and run <code>./nodus</code>. The package requires x86-64 Linux with glibc 2.35 or newer, a graphical X11 or Wayland session, and a working Vulkan graphics driver.</p>
    <p>If it does not launch, read <code>README.txt</code> in that folder for runtime dependency installation, then run <code>./nodus</code> from the terminal to see the error. <code>runtime-requirements.txt</code> lists the package&apos;s required libraries. Keep both files when <Link href="/support">reporting a problem</Link>.</p>
    <h2 id="first-note">Create and save your first note</h2>
    <p>Use Ctrl on Windows and Linux, and Cmd on macOS, for the shortcuts below.</p>
    <ol>
      <li>On the welcome screen, choose <strong>Create Workspace</strong> to start fresh: select a parent folder, enter a workspace name, and review the new folder&apos;s path before confirming <strong>Create Workspace</strong>. To use existing Markdown notes, choose <strong>Open Workspace</strong>, select their folder, review the path and note count, then confirm <strong>Open Workspace</strong>.</li>
      <li>Choose <strong>New Note</strong> or press Ctrl/Cmd+N, enter <strong>Project</strong>, and confirm. Select <strong>Source</strong> or <strong>Live Preview</strong> to write; <strong>Reading</strong> is read-only.</li>
      <li>Type a sentence. Autosave saves after typing pauses; Ctrl/Cmd+S saves immediately. Check the save status before closing. Your note is a Markdown file in the workspace folder you selected.</li>
      <li>Create another note named <strong>Ideas</strong>. Use Ctrl/Cmd+P to return to Project, write <code>[[Ideas]]</code>, and save to connect them. Use Ctrl/Cmd+Shift+F to search your notes.</li>
      <li>Close and reopen Nodus to return to your workspace and saved notes. Use Ctrl/Cmd+Shift+P to open the command palette for backlinks, daily notes, workspace health, and recovery.</li>
    </ol>
    <h2>Enable a built-in plugin</h2>
    <p>Choose <strong>Plugin marketplace</strong> in the left rail or command palette. Select <strong>View details</strong>, then <strong>Install on this device</strong>. Choose <strong>Enable here</strong> and review workspace access. You can disable a plugin for one workspace or uninstall it everywhere on this device under <strong>Installed</strong>.</p>
    <p>Word Count and Writing Prompt appear above the editor. Calendar uses your Daily Notes settings. Tasks, Kanban, and Advanced Templates require <strong>Enable edits here</strong> before changing your note. Changes use normal undo and autosave. Note tools work on editable notes up to 80 KiB outside split mode.</p>
    <h2>Recover a draft or deletion</h2>
    <p>Open <strong>Recovery and Trash</strong> from the command palette. Preview an unsaved draft alongside current disk contents, then restore a separate recovered note. Deleted entries can be restored without overwriting a new file at the original path. Review the recovered contents before removing recovery entries.</p>
    <p>For an earlier saved version, open the active note’s history from the command palette. Recovery and history live on this device. For drive failure or device loss, back up both your workspace and any recovery data you need onto another device or disk.</p>
    <h2>Compatibility and limits</h2>
    <ul><li>Notes are UTF-8 Markdown. Common headings, lists, tasks, tables, WikiLinks, images, callouts, and local math are supported.</li>
      <li>Reading preview loads the first 500 source lines at a time; use Load more to append the next chunk. Source editing preserves the full file. Raw HTML is displayed as text.</li>
      <li>Live Preview is an inline editing mode, not a block WYSIWYG editor.</li>
      <li>Nodus does not run Obsidian plugins or provide a native mobile app or hosted sync. Template extensions are data-only Markdown.</li>
      <li>Before moving notes between folders, check relative Markdown and image links. Incoming WikiLinks and relative paths need review after renames and moves.</li>
      <li>Git sync requires Git, a configured remote, credentials, and committed local changes. It pulls with rebase and pushes; it does not stage or commit for you. Resolve Git conflicts before continuing.</li>
      <li>Linux packages are built on Ubuntu 22.04 (x86-64, glibc 2.35 or newer); see the included runtime requirements file.</li></ul>
    <h2>Update safely</h2>
    <p>Users on 0.2.0 or 0.2.1 need to download and install a newer package manually once because those versions have a broken update transport. Current versions support verified in-app downloads and restart-to-update on Windows, macOS, and Linux when the app folder is writable; if it is not writable, download the new package from the release page instead. Save your work and keep a backup before updating.</p>
    <HelpNav />
  </main>
}
