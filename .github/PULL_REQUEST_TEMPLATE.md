## Summary

<!-- What does this pull request change, and why? Keep it to a few sentences. -->

## Related Issues

<!-- Link issues with "Closes #123" or "Relates to #456". -->

## Type of Change

- [ ] Bug fix (non-breaking change that fixes an issue)
- [ ] New feature (non-breaking change that adds functionality)
- [ ] Breaking change (fix or feature that changes existing behavior/APIs)
- [ ] Performance improvement
- [ ] Privacy/security hardening
- [ ] Refactor (no functional change)
- [ ] Documentation/build/CI only
- [ ] Dependency update

## Affected Crates

- [ ] `rustomium-core`
- [ ] `rustomium-storage`
- [ ] `rustomium-shield`
- [ ] `rustomium-tabs`
- [ ] `rustomium-net`
- [ ] `rustomium-extensions`
- [ ] `rustomium-ai`
- [ ] `rustomium-cdp`
- [ ] `rustomium-ui`
- [ ] `rustomium-app`
- [ ] Workspace/CI/docs only

## Implementation Notes

<!-- Key design decisions, trade-offs, edge cases, and anything reviewers should focus on. -->

## Testing

Describe the tests you added or updated and the commands you ran.

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo check -p rustomium-app --features gui   # if GUI/UI code changed
```

- [ ] I added or updated tests for the changed behavior.
- [ ] I ran the full test suite locally.
- [ ] I ran clippy with `-D warnings`.
- [ ] I ran the formatter check.
- [ ] I verified the GUI feature still compiles (if applicable).

## Screenshots / Recordings

<!-- Required for visible UI changes. Include before/after where useful. -->

## Safety and Quality Checklist

- [ ] No `unsafe` code was introduced; the workspace `unsafe_code = "forbid"` lint is untouched.
- [ ] Untrusted input (URLs, paths, JSON IPC, rules, userscripts) is validated and errors are handled without panics.
- [ ] Incognito paths remain memory-only and do not write to disk.
- [ ] The UI shell remains self-contained (no external URLs, CDNs, `fetch`, or remote scripts).
- [ ] Accessibility attributes and keyboard navigation were preserved for UI changes.
- [ ] Public APIs and user-facing behavior are documented.
- [ ] No unrelated changes or generated artifacts are included.
- [ ] I agree my contribution is licensed under `MIT OR Apache-2.0`.

## Additional Context

<!-- Anything else reviewers should know. -->
