## Summary

<!-- What changed, why, and which issue it addresses. Use "Fixes #123" when applicable. -->

## Testing

<!-- Commands run, platforms tested, and any manual UI checks. -->

## Checklist

- [ ] `cargo fmt --check` passes.
- [ ] `cargo clippy --locked --all-targets -- -D warnings` passes.
- [ ] `cargo test --locked --all-targets` passes.
- [ ] Core changes are UI-free and unit-tested; UI changes were verified with `cargo run`.
- [ ] Workspace access uses `workspace` APIs, and no Nodus metadata is written into a workspace.
- [ ] Unknown Markdown and frontmatter are preserved.
- [ ] Website checks were run if `website/` changed.
- [ ] No secrets, private notes, or personal paths are included.
