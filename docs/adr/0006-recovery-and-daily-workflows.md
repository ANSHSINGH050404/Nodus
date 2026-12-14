# Recovery and daily workflows

Status: accepted for 0.2.2.

Nodus retains local history, crash drafts, and deleted entries outside the Markdown workspace. Recovery creates a separate note when current disk content may differ. Retained trash is removed only by an explicit user action. This costs local storage but avoids timed data loss and silent overwrites.

Search is scoped to the open workspace. Backlinks show source context; unlinked mention conversion requires an explicit destination when titles are ambiguous and rejects stale source text.

Daily notes default to Daily/YYYY-MM-DD.md. Users may configure their folder and template. Calendar navigation opens the selected date. The daily task view projects incomplete tasks from daily notes; checking one updates the original Markdown task after validating its source.

0.2.2 ships Windows and macOS packages after verification. Published 0.2.0 and 0.2.1 have a broken update transport and require one manual installation. Windows 0.2.2 includes verified download and restart support for later updates. macOS continues through release downloads.
