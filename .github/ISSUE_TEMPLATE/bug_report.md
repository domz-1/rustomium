---
name: Bug report
about: Report a crash, regression, rendering issue, or incorrect behavior in Rustomium
title: "[Bug]: "
labels: ["bug", "needs-triage"]
assignees: []
---

## Description

A clear and concise description of the bug.

## Steps to Reproduce

1. Build/run Rustomium with: `cargo run -p rustomium-app --features gui` (or `-- --headless`)
2. Navigate to / perform: ...
3. Trigger: ...
4. Observe: ...

**Reproduction rate:** always / often / sometimes / once

## Expected Behavior

What you expected to happen.

## Actual Behavior

What actually happened. Include full error messages, panics, or screenshots.

## Environment

- **Rustomium version / commit:** (for example `0.1.0` or `b1fc465`)
- **Operating system and version:** (for example Ubuntu 24.04, Windows 11 23H2, macOS 15.2)
- **Architecture:** x86_64 / aarch64 / other
- **Build mode:** GUI (`--features gui`) / headless CLI / tests
- **WebView backend:** WebKitGTK 4.1 / WebView2 / WKWebView
- **Rust version:** output of `rustc --version`
- **Installation method:** built from source / release tarball / `.deb` / other

## Logs and Diagnostics

Run with verbose tracing and paste relevant output:

```bash
RUST_LOG=debug cargo run -p rustomium-app --features gui -- https://example.com
```

For shield/blocking issues, also include:

```bash
cargo run -p rustomium-app -- --check-shield "<the failing URL>"
```

For headless state issues:

```bash
cargo run -p rustomium-app -- --headless "<the failing URL>"
```

```text
<paste logs here>
```

## Additional Context

- Does it reproduce in a fresh/Incognito profile? (`--incognito`)
- Does it reproduce with the shield disabled?
- Any userscripts, custom CSS, or AI provider configured?
- Related issues or pull requests:

## Checklist

- [ ] I searched existing issues and did not find a duplicate.
- [ ] I reproduced this on the latest `main` or latest release.
- [ ] I removed credentials, tokens, personal data, and third-party private information from this report.
- [ ] This is not a security vulnerability (those go through [SECURITY.md](../SECURITY.md)).
