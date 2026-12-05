# Nodus 0.2.5

Windows x64 is published as a normal, unsigned release with maintainer approval.
Windows may show a SmartScreen warning. The installer and its SHA-256 checksum
are available from the v0.2.5 release. Windows 0.2.2+ can update in-app.
macOS remains at 0.2.4 and experimental Linux at 0.2.0.

- Quick Switcher supports clicks, arrow navigation, and folder paths for notes
  with the same title.
- Workspace locks prevent concurrent Nodus writers under the same OS user.
  Content checks detect external edits even when timestamps are unchanged.
- Workspace switches preserve edits made while another workspace loads.
  Background writes retain their workspace lock until completion.
- Recovery preserves a new draft when its original file was deleted externally.
- Workspace backups verify file contents and restore into a separate folder.
  Backups from 0.2.3 and 0.2.4 remain supported. Restore previews compare missing
  and changed files with the current workspace.
- Sidebar search runs in the background. Shared snapshots avoid copying the
  complete index on the UI thread when dispatching a search.
- The command palette provides bug reporting and bounded local diagnostics.
  Diagnostic events exclude note contents and workspace paths.
- Settings, bookmarks, note properties, rename previews, and Resume my thinking
  from previous releases are preserved.

Users on 0.2.0 or 0.2.1 still need one manual installation because those clients
cannot fetch updater fixes. Back up important workspaces before upgrading.

Downloads are available only after their platform release checks have passed.
Older Linux downloads remain experimental until a replacement package is verified.
