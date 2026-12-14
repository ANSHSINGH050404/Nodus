# Local storage and privacy

Your workspace stores notes and attachments as ordinary files. Nodus does not
provide an account service or hosted note storage. The app does not upload note
contents to an analytics or AI service.

## Data outside your workspace

Nodus stores session state in `Nodus/state.json` under the OS configuration
directory. It includes workspace paths, recent workspaces, open notes, cursor
positions, and view settings. Markdown template extensions live alongside it
under `Nodus/extensions/`.

Saved-note history and recovery drafts live under `Nodus` in the OS local-data
directory. Recovery storage can contain unsaved or deleted text. Removing a note
does not erase all of its history or recovery copies. Use Recovery and Trash to
review recovery entries. Keep any recovery data you need before removing local
application data.

Windows normally uses `%APPDATA%\Nodus` for configuration and
`%LOCALAPPDATA%\Nodus` for local data. macOS uses
`~/Library/Application Support/Nodus`. Linux follows the configuration and
data directories supplied by the operating system. Workspace locks also live
outside the workspace and release automatically when the process exits.

These files and explicit workspace backups are not encrypted by Nodus. Device
encryption and file permissions protect sensitive content. Local recovery is
not a backup against drive failure. Store backups on a separate disk or device.
Backup snapshots exclude Git metadata and credentials in `.git`.

## Network requests

Update checks contact GitHub Releases on startup and periodically while the app
is open. GitHub receives connection metadata such as your IP address and the
Nodus user agent. Update downloads use GitHub download infrastructure.

Optional Git sync uses your Git remote and existing credentials. Your Git
provider receives whatever repository data you push. Opening web or mail links
hands them to the default system application.

## Reports and diagnostics

Nothing automatically sends diagnostics to the maintainer. Review logs and
screenshots before sharing them. GitHub issues are public. Remove note contents,
workspace paths, personal information, and credentials. Follow
[the security policy](../SECURITY.md) for private vulnerability reports.

The new local diagnostics file is `Nodus/diagnostics/app.jsonl` under the OS
local-data directory. It records version, OS, architecture, timestamp, and event
type. At 256 KiB it rotates to `app.previous.jsonl`. It excludes note text,
workspace paths, and panic payloads. Open it through **Open local diagnostics
folder** in the command palette and review it before sharing.
