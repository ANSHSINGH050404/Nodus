# Markdown files are the source of truth; the index lives in memory

Nodus is local-first, so a workspace must remain readable without Nodus and
must not depend on a cache to be complete. We store notes as plain Markdown
files and keep link and search indexes in memory, rebuilt in the background
when a workspace opens and updated incrementally on save. SQLite FTS5 was
rejected for v1 because it introduces cache invalidation, a second source of
truth, and a schema migration surface before the product has earned it. The
in-memory design is sized for 10,000 notes / ~100 MB of text; a persistent
index is the next step if real vaults exceed that, not a v1 requirement.

## Consequences

- Opening a large workspace costs a background scan; the UI shows progress
  instead of blocking.
- External edits are picked up by re-reading files, not by trusting a cache.
- Search and backlinks are rebuilt deterministically from disk, so deleting the
  app's config never loses knowledge.
