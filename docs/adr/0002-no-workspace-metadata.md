# Workspaces carry no Nodus metadata

A workspace is a plain folder of Markdown and attachments. Nodus writes its own
state — last workspace, tabs, recents, panel sizes, window geometry — to the
operating system's config directory, never into the workspace. The alternative,
an in-workspace `.nodus/` folder, would make per-workspace settings and caches
easy but would surprise users, pollute git repositories, and create a second
thing to sync. Portability and trust are worth more than convenience in v1.

## Consequences

- A workspace can be committed, copied, or opened by another Markdown tool
  without cleanup.
- Per-workspace settings, if they arrive later, must be opt-in and documented.
- Session state is keyed by workspace path in the user's config directory.
