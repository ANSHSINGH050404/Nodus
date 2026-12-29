import Link from 'next/link'
import { RELEASE_NOTES_URL, RELEASE_VERSION } from '../release'

export const metadata = { title: 'Changelog | Nodus', alternates: { canonical: '/changelog' } }

export default function ChangelogPage() {
  return (
    <main className="download-page">
      <Link className="brand" href="/">← Nodus home</Link>
      <h1>What’s new in <em>Nodus.</em></h1>
      <article>
        <h2>Version {RELEASE_VERSION}</h2>
        <section className="download-row">
          <h3>Safer saves and more reliable editing</h3>
          <ul>
            <li>Note saves recheck workspace paths and their ancestors, and linked workspace folders resolve safely.</li>
            <li>Renaming or moving a note preserves its Version History, with rollback if the operation fails.</li>
            <li>External reload keeps the cursor collapsed. Find selection scopes stay aligned through edits and undo, and IME input uses the correct text offsets.</li>
            <li>Boolean search opens the matching branch. Long-note reading preserves single-column table rows, reference links across chunks, and hidden frontmatter.</li>
            <li>Updated Linux desktop integration dependencies to fix a D-Bus denial-of-service issue.</li>
          </ul>
          <p>Windows is unsigned. The universal macOS app is ad-hoc signed without Apple notarization. Linux requires glibc 2.35 or newer. See the <Link href="/guide">installation guide</Link> and verify the SHA-256 checksum for your download.</p>
        </section>
        <h2>Version 0.4.14</h2>
        <section className="download-row">
          <h3>A calmer workspace and refreshed branding</h3>
          <ul>
            <li>Charcoal-green and warm-paper surfaces with Mint and Forest accents, while Classic and imported themes retain their palettes.</li>
            <li>A connected-node N logo across the desktop icons, website, favicon, and social preview, with bundled Lora display headings alongside Inter interface text.</li>
            <li>Workspace identity, Search notes, and New note in the sidebar, plus a scrollable settings layout with section navigation and a compact-window view.</li>
            <li>A Reading note-context panel combining a clickable outline and backlinks, controlled by the existing backlinks shortcut. Narrow windows keep the discovery strip, and focus mode restores the prior layout.</li>
            <li>A light website with expandable interactive workspace, link, search, and graph previews.</li>
          </ul>
          <p>Windows is unsigned. The universal macOS app is ad-hoc signed without Apple notarization. Linux requires glibc 2.35 or newer. See the <Link href="/guide">installation guide</Link> and verify the SHA-256 checksum for your download.</p>
        </section>
        <h2>Version 0.4.13</h2>
        <section className="download-row">
          <h3>Writing, linking, and capture improvements</h3>
          <ul>
            <li>Select text with the selection toolbar or editor menu, insert Markdown links, and reopen closed tabs. Switch editing modes without losing your place, and double-click a Reading block to edit its source.</li>
            <li>Complete WikiLinks and headings as you type, create linked notes, and extract selected text into a new note. Paste or drop images into Attachments with a keyboard-accessible picker.</li>
            <li>Use slash commands on an empty line for Markdown structures and local templates. Background Quick Capture saves notes with descriptive filenames and returns focus to the current note.</li>
          </ul>
          <p>Windows is unsigned. The universal macOS app is ad-hoc signed without Apple notarization. Linux requires glibc 2.35 or newer. See the <Link href="/guide">installation guide</Link> and verify the SHA-256 checksum for your download.</p>
        </section>
        <h2>Version 0.4.10</h2>
        <section className="download-row">
          <h3>Built-in plugins with clearer settings</h3>
          <ul>
            <li>Calendar works with no note open, including creating the first daily note in a workspace.</li>
            <li>Configure character counts and the writing-prompt rotation directly, replacing simulated plugin updates, rollback, and version pinning. Existing display preferences and workspace access settings are preserved.</li>
            <li>Template input and task/board pagination persist when the plugin marketplace opens or closes. Note-specific inputs reset when switching notes, while editing still requires explicit permission.</li>
            <li>Word Count works in reading mode and for the focused note in split mode, counting the whole note rather than an invisible source-mode selection.</li>
          </ul>
          <p>Windows is unsigned. The universal macOS app is ad-hoc signed without Apple notarization. Linux requires glibc 2.35 or newer. See the <Link href="/guide">installation guide</Link> and verify the SHA-256 checksum for your download.</p>
        </section>
        <h2>Version 0.4.8</h2>
        <section className="download-row">
          <h3>A clearer place to resume writing</h3>
          <ul>
            <li>The empty workspace is centered, with New note, Open a note, and Templates together and up to four recent notes beneath.</li>
            <li>Unused document controls stay hidden until a note is open, while note counts and command hints stay at the bottom.</li>
            <li>Actions wrap and the empty view scrolls in smaller windows. Folder labels and active-note text are easier to distinguish.</li>
            <li>The empty Templates panel offers direct actions to create or open a note.</li>
          </ul>
          <p>Windows is unsigned. The universal macOS app is ad-hoc signed without Apple notarization. Linux requires glibc 2.35 or newer. See the <Link href="/guide">installation guide</Link> and verify the SHA-256 checksum for your download.</p>
        </section>
        <h2>Version 0.4.7</h2>
        <section className="download-row">
          <h3>Smoother writing and recent-note navigation</h3>
          <ul>
            <li>Ordinary autosave and note loading run in the background. Closing notes and quitting still wait for saved changes.</li>
            <li>Reading mode renders the visible part of long notes and remembers your reading position. Use Load more reading content in the command palette to continue with the keyboard.</li>
            <li>The quick switcher caches results and shows recent notes first. Press Ctrl/Cmd+P then Enter to return to the previous note.</li>
            <li>Files and Search stay prominent, with Tags, Graph, Bookmarks, and Plugins in the Tools menu. New sessions start with backlinks closed; saved preferences are preserved.</li>
          </ul>
          <p>Windows is unsigned. The universal macOS app is ad-hoc signed without Apple notarization. Linux requires glibc 2.35 or newer. See the <Link href="/guide">installation guide</Link> and verify the SHA-256 checksum for your download.</p>
        </section>
        <h2>Version 0.4.6</h2>
        <section className="download-row">
          <h3>Reading view and split panes</h3>
          <ul>
            <li>Press Ctrl/Cmd+F in Reading view to find text with highlighted matches, a match count, and Next/Previous navigation. Replace stays unavailable and never changes the note.</li>
            <li>Use Load more to append the next 500-line chunk without losing your place. Reading tables honor Markdown column alignment, and each note remembers its own Reading scroll position across restarts.</li>
            <li>Split panes now have their own tab strips and active tabs, with pane-local close, keyboard tab switching, and a Move tab to other pane action. Drag the divider or use the keyboard to resize panes, and restore equal sizes with Home or double-click.</li>
          </ul>
          <p>Windows is unsigned. The universal macOS app is ad-hoc signed without Apple notarization. Linux requires glibc 2.35 or newer. See the <Link href="/guide">installation guide</Link> and verify the SHA-256 checksum for your download.</p>
        </section>
        <h2>Version 0.4.4</h2>
        <section className="download-row">
          <h3>In-app updates for Linux and macOS</h3>
          <ul>
            <li>Download update now works inside Nodus on Windows, macOS, and Linux. The package must pass SHA-256 verification before Restart to update becomes available, and Nodus saves your notes and workspace state first.</li>
            <li>On macOS and Linux, a staged script waits for Nodus to exit, swaps in the new app — the Linux binary and package files, or the whole Nodus.app bundle — and relaunches it. If the swap fails, the previous app is restored and the failure is logged.</li>
            <li>In-app installation replaces the app where it runs, so the install folder must be writable. Otherwise, or when no package exists for your architecture, Nodus opens the release page for a manual download.</li>
          </ul>
          <p>Windows is unsigned. The universal macOS app is ad-hoc signed without Apple notarization. Linux requires glibc 2.35 or newer. See the <Link href="/guide">installation guide</Link> and verify the SHA-256 checksum for your download.</p>
        </section>
        <h2>Version 0.4.3</h2>
        <section className="download-row">
          <h3>Reading note embeds and frontmatter aliases</h3>
          <ul>
            <li>Reading view renders read-only <code>![[Note]]</code> and <code>![[Note#Heading]]</code> embeds with an Open note action. Nested embeds are capped at eight levels, and cycles, missing notes, duplicate titles, and missing headings show fallback text.</li>
            <li>Embedded task checkboxes are display-only, while links and images inside an embed resolve relative to the embedded note. Embedded frontmatter stays hidden, and viewing an embed does not modify any file.</li>
            <li>WikiLinks resolve through exact paths, paths without extensions, case-insensitive titles, then simple frontmatter <code>aliases</code> (including the legacy <code>alias</code>). Ambiguous aliases use the existing duplicate-name chooser.</li>
            <li>Editing, removing, or renaming a note keeps backlinks consistent while preserving original frontmatter alias text verbatim. Workspace health no longer reports resolved note embeds as missing attachments.</li>
          </ul>
          <p>Windows is unsigned. The universal macOS app is ad-hoc signed without Apple notarization. Linux requires glibc 2.35 or newer. See the <Link href="/guide">installation guide</Link> and verify the SHA-256 checksum for your download.</p>
        </section>
        <h2>Version 0.4.2</h2>
        <section className="download-row">
          <h3>Nodus appearance, Focus mode, and core fixes</h3>
          <ul>
            <li>The Nodus theme is now the default, with Champagne Gold in dark mode and Bronze in light mode, alongside the Classic palettes and OpenCode Rune themes.</li>
            <li>Focus mode (Ctrl/Cmd+Shift+D) hides the surrounding chrome, restores your previous layout on exit, and opens the sidebar as a temporary overlay. Notes sit in a borderless panel flush with the window shell in every writing mode.</li>
            <li>Removed the browser-style back and forward buttons; navigation history stays in the command palette and shortcuts. Resolved shortcut conflicts for Graph, Theme, Replace, and history navigation.</li>
            <li>Fixed undo across cursor moves and coalesced forward deletes, CRLF boundaries for End and Enter, Enter before list content, Greek sigma matching in Find, and Unicode search snippet mapping.</li>
            <li>Fixed quoted search phrases, Unicode and nested inline tags, frontmatter tag comments, dangling WikiLink openers in inline code, unclosed horizontal rules, and frontmatter property edits.</li>
          </ul>
          <p>Windows is unsigned. The universal macOS app is ad-hoc signed without Apple notarization. Linux requires glibc 2.35 or newer. See the <Link href="/guide">installation guide</Link> and verify the SHA-256 checksum for your download.</p>
        </section>
        <h2>Version 0.4.1</h2>
        <section className="download-row">
          <h3>OpenCode Rune themes and bundled fonts</h3>
          <ul>
            <li>Nodus ships the 47 built-in OpenCode Rune themes next to the seven Classic palettes. Hover or move through the list with the arrow keys to preview a theme, press Enter to keep it, or Escape to cancel.</li>
            <li>New profiles start with OpenCode Dark. A saved System, Light, or Dark scheme survives the upgrade, and Classic palettes keep their original colors.</li>
            <li>Inter is bundled for interface text and Markdown prose, and OpenMono for source mode and code, so the app needs no system font. Defaults are a 696 px column, 14 px prose, and 13 px code, and Reset typography restores them without changing colors.</li>
            <li>Fenced code is colored per token in source mode, live preview, and reading mode.</li>
            <li>The sidebar refresh action spins while a rescan is in flight.</li>
          </ul>
          <p>Windows is unsigned. The universal macOS app is ad-hoc signed without Apple notarization. Linux requires glibc 2.35 or newer. See the <Link href="/guide">installation guide</Link> and verify the SHA-256 checksum for your download.</p>
        </section>
        <h2>Version 0.4.0</h2>
        <section className="download-row">
          <h3>A living graph</h3>
          <ul>
            <li>Notes drift around the deterministic force layout, painted on a canvas with curved links, heat around the traced note, and a stable label budget for dense areas.</li>
            <li>Hover a note to trace its links and click to open it. Drag a note to pin it for the session.</li>
            <li>Toggle Motion and Sound in the graph header. Sound is off by default and never blocks the graph when audio fails.</li>
            <li>Toasts fade and rise in, fade out, and dismiss when clicked.</li>
          </ul>
          <p>Windows is unsigned. The universal macOS app is ad-hoc signed without Apple notarization. Linux requires glibc 2.35 or newer. See the <Link href="/guide">installation guide</Link> and verify the SHA-256 checksum for your download.</p>
        </section>
        <h2>Version 0.3.0</h2>
        <section className="download-row">
          <h3>Six built-in plugins</h3>
          <p>Open the Plugin marketplace from the left rail. Install a plugin on this device, then review access before enabling it in a workspace. All six work offline.</p>
          <ul>
            <li>Count words in a note or selection and cycle through writing prompts.</li>
            <li>Open daily notes from Calendar, check off tasks, or move Markdown bullets between Kanban columns.</li>
            <li>Preview and apply templates with a name, date, year, and time.</li>
            <li>Keep the cursor on a valid character boundary when a file changes outside Nodus.</li>
          </ul>
          <p>Windows is unsigned. The universal macOS app is ad-hoc signed without Apple notarization. Linux requires glibc 2.35 or newer. See the <Link href="/guide">installation guide</Link> and verify the SHA-256 checksum for your download.</p>
        </section>
        <h2>Version 0.2.12</h2>
        <section className="download-row">
          <h3>Safer saves and Markdown imports</h3>
          <ul>
            <li>If an open note disappears from disk, saving or closing it keeps a separate recovery copy. Nodus warns you if it cannot save recovery or session data.</li>
            <li>When edits conflict, choosing the disk version keeps your local edits in history.</li>
            <li>Drop Markdown files or folders into a workspace to review them before copying. Nodus skips existing notes and folders that overlap the workspace.</li>
            <li>Reading mode preserves deeply nested list and table content as literal text at the nesting limit.</li>
          </ul>
          <p>The Windows installer is unsigned. The universal macOS app is ad-hoc signed without Apple notarization. Linux requires glibc 2.35 or newer. See the <Link href="/guide">installation guide</Link> and verify the SHA-256 checksum for your download.</p>
        </section>
        <h2>Version 0.2.11</h2>
        <section className="download-row">
          <h3>Graph and navigation corrections</h3>
          <ul>
            <li>A compact navigation rail with full-label tooltips, and more room for the active note path.</li>
            <li>The graph has its own active tab. Closing it returns to the note instead of closing a background note.</li>
            <li>Selecting a note through tabs, the explorer, Quick Switcher, or workspace search returns to note content.</li>
            <li>Unlinked notes spread across the canvas rather than forming a large perimeter ring. Overview labels are quieter; zoom or focus a note to reveal more.</li>
            <li>Compact graph controls show the current Local or Global selection clearly.</li>
          </ul>
          <p>Windows is unsigned with maintainer approval. The universal macOS app is ad-hoc signed without Apple notarization. Linux requires glibc 2.35 or newer. See the <Link href="/guide">installation guide</Link> and verify package checksums.</p>
        </section>
        <h2>Version 0.2.10</h2>
        <section className="download-row">
          <h3>A clearer workspace and safer editing</h3>
          <ul>
            <li>Consistent light and dark themes, native typography, labeled navigation, and clearer writing modes.</li>
            <li>An adaptive explorer, scrollable tabs and search results, and useful empty states.</li>
            <li>A broader command palette with shortcut hints, ranked Quick Switcher matches, and note creation from search.</li>
            <li>F6 enters control navigation. Tab and Shift+Tab traverse shared controls with visible focus; dialog navigation stays inside the dialog, and Escape returns to writing.</li>
            <li>More reliable input composition and autosave, revision-checked rename and move operations, and preserved local Markdown links.</li>
            <li>Workspace refresh runs off the UI thread, protects stale results, and retains deleted open notes in recovery storage.</li>
          </ul>
          <p>Windows x64 is unsigned with maintainer approval. The universal macOS app is ad-hoc signed without Apple notarization. Linux x86-64 requires glibc 2.35 or newer. Review the <Link href="/guide">installation guide</Link> and verify the package checksum before installing.</p>
        </section>
        <h2>Version 0.2.9</h2>
        <section className="download-row">
          <h3>A smoother start and safer closing</h3>
          <ul>
            <li>Pending edits are saved before a window closes. Save failures and conflicts keep the window open for review.</li>
            <li>Application quit attempts to save every open note, even when another note cannot be saved.</li>
            <li>New notes open in a writable mode with the editor focused, including when the previous note was in Reading mode.</li>
            <li>Website downloads lead to the correct platform package, with installation, workspace creation, and first-note guidance.</li>
          </ul>
          <p>This release includes Windows x64, universal macOS, and Linux x86-64 (Ubuntu 22.04+, glibc 2.35+). The Windows installer is unsigned with maintainer approval. The macOS app is ad-hoc signed without Apple notarization and may be blocked on first launch. Review the <Link href="/guide">installation guide</Link> before installing.</p>
          <p>Windows users on 0.2.2 or newer can update from inside Nodus. Users on 0.2.0 or 0.2.1 need a manual installation once. macOS and Linux updates use manual installation.</p>
        </section>
        <h2>Version 0.2.8</h2>
        <section className="download-row">
          <h3>Find, themes, and a calmer Settings page</h3>
          <ul>
            <li>Find and replace in the active note with highlighted matches, wrapping next/previous navigation, and Replace All as a single undo step.</li>
            <li>Search the command palette, with the same keyboard and pointer interaction as Quick Switcher.</li>
            <li>Choose System, Nodus, or Light themes. System follows the operating system appearance, and typography settings control font size, line height, and editor width across Source, Live Preview, and Reading.</li>
            <li>Nodus restores the cursor and scroll position for each open note when you reopen the workspace.</li>
            <li>Settings uses a wider two-column layout with a fixed header and footer, so its sections and update controls fit at the default window size.</li>
            <li>Split panes use the active and next open note, and the focused pane receives newly opened notes.</li>
          </ul>
          <p>This release includes Windows x64 (unsigned with maintainer approval) and Linux x86-64 (Ubuntu 22.04+, glibc 2.35+). Windows users on 0.2.2 or newer can update from inside Nodus. Users on 0.2.0 or 0.2.1 need a manual installation once.</p>
        </section>
        <h2>Version 0.2.7</h2>
        <section className="download-row">
          <h3>A new mark for Nodus</h3>
          <ul>
            <li>Nodus has a new app icon. The Nodus Continuum mark now appears across Windows and Linux packages, the in-app brand mark, and the website.</li>
            <li>The website ships matching favicon, Apple touch icon, and app icon assets.</li>
          </ul>
          <p>This release includes Windows x64 (unsigned with maintainer approval) and Linux x86-64 (Ubuntu 22.04+, glibc 2.35+). Windows users on 0.2.2 or newer can update from inside Nodus. Users on 0.2.0 or 0.2.1 need a manual installation once.</p>
        </section>
        <h2>Version 0.2.6</h2>
        <section className="download-row">
          <h3>Compact sidebar and focused actions</h3>
          <ul>
            <li>The sidebar now uses a slim activity rail for Files, Search, Tags, and Graph at the top, with Bookmarks and Settings at the bottom.</li>
            <li>The header uses compact icon controls and direct buttons for Source, Live Preview, and Reading modes.</li>
            <li>File and folder actions appear on hover or right-click instead of a persistent selection bar.</li>
            <li>The file filter toggles open and closed and returns keyboard focus to the editor when dismissed.</li>
          </ul>
          <p>This release includes Windows x64 (unsigned with maintainer approval) and Linux x86-64 (Ubuntu 22.04+, glibc 2.35+). Windows users on 0.2.2 or newer can update from inside Nodus. Users on 0.2.0 or 0.2.1 need a manual installation once.</p>
        </section>
        <h2>Version 0.2.5</h2>
        <section className="download-row">
          <h3>Safer workspaces and reliable navigation</h3>
          <ul>
            <li>Open quick-switcher results by click or keyboard, with paths to distinguish notes that share a title.</li>
            <li>Guard workspaces against simultaneous writers and detect external changes before replacing saved text.</li>
            <li>Create verified workspace backups and restore them into a separate folder.</li>
            <li>Keep local diagnostic information and reach bug reporting from the command palette.</li>
          </ul>
          <p>This Windows release is unsigned and may show an unknown-publisher warning. Users on 0.2.2 or newer can check for updates in Nodus, download the verified installer, and restart to install. Users on 0.2.0 or 0.2.1 need a manual installation once.</p>
        </section>
        <h2>Version 0.2.4</h2>
        <section className="download-row">
          <h3>Resume your thinking</h3>
          <ul>
            <li>Return to saved working notes with decisions, open questions, and next steps backed by exact source lines.</li>
            <li>Include unsaved WikiLinks and backlinks across working notes, then restore tabs without losing current edits.</li>
            <li>Build context in the background, refresh when notes change, and exclude completed tasks and their nested content.</li>
            <li>Windows starts without opening an extra terminal window, including background Git commands.</li>
          </ul>
          <p>Windows users on 0.2.2 or 0.2.3 can check for updates in Nodus, download, then restart to install. Users on 0.2.0 or 0.2.1 need a manual installation once.</p>
        </section>
        <h2>Version 0.2.3</h2>
        <section className="download-row">
          <h3>Make your workspace your own</h3>
          <ul>
            <li>Settings with persistent themes, editor font size, shortcuts, recovery, and updates.</li>
            <li>Bookmarks for notes, folders, and saved searches.</li>
            <li>Preview note renames and moves before updating incoming WikiLinks.</li>
            <li>Hover over note links in Reading mode to see a preview.</li>
            <li>Back up notes and attachments, verify their integrity, and restore a separate recovered workspace.</li>
            <li>Edit simple frontmatter properties while preserving unrelated source content.</li>
            <li>Editor keyboard focus and word deletion fixes.</li>
          </ul>
          <p>Windows 0.2.2 users can download this update from inside Nodus. Users on 0.2.0 or 0.2.1 need to download and install the latest version manually once.</p>
        </section>
        <h2>Version 0.2.2</h2>
        <p className="download-version">Recovery, connected notes, and daily workflows · Windows and macOS</p>
        <section className="download-row">
          <h3>Your notes, easier to recover and connect</h3>
          <ul>
            <li>Recover unsaved drafts and restore deleted notes from Nodus Recovery and Trash.</li>
            <li>Search the open workspace with tag, folder, title, and phrase filters.</li>
            <li>Open backlinks at their source and turn unlinked mentions into WikiLinks with a destination preview.</li>
            <li>Browse daily notes by calendar, configure a daily template, and complete tasks in their original Markdown.</li>
            <li>A settling graph layout, draggable notes, pointer-centered zoom, and theme fixes.</li>
          </ul>
          <p>Users of 0.2.0 and 0.2.1 need to download and install 0.2.2 once. Their older update checker cannot fetch this fix. Windows 0.2.2 enables verified in-app downloads for future releases; macOS updates use the download page.</p>
        </section>
        <h2>Version 0.2.1</h2>
        <p className="download-version">Published December 3, 2026 · Windows and macOS</p>
        <section className="download-row">
          <h3>Graph and Markdown improvements</h3>
          <ul>
            <li>Graph layout fits the window and avoids piling notes against the edges.</li>
            <li>Eased graph opening and finer wheel zoom.</li>
            <li>Reading mode supports foldable callouts and local inline/display math.</li>
            <li>Editable reading tasks with undo and autosave, plus WikiLink navigation.</li>
            <li>Improved folder activation, explorer filters, and advanced search.</li>
          </ul>
        </section>
        <h2>Version 0.2.0</h2>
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
        <p className="download-version">Windows, macOS, and Linux packages are version {RELEASE_VERSION}.</p>
        <p className="download-version"><Link href="/download">Download Nodus</Link> · <a href={RELEASE_NOTES_URL}>Full release notes on GitHub</a></p>
      </article>
    </main>
  )
}
