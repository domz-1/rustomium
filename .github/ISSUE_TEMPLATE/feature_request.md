---
name: Feature request
about: Suggest a capability, UX improvement, or performance/privacy enhancement for Rustomium
title: "[Feature]: "
labels: ["enhancement", "needs-triage"]
assignees: []
---

## Problem / Motivation

What problem are you trying to solve? Describe the user need rather than only
the proposed implementation.

- Who benefits (casual users, power users, developers, privacy-focused users)?
- What is painful or missing today?
- How does Chrome or another browser handle this?

## Proposed Solution

Describe the behavior or feature you would like to see. Include:

- Expected UI/UX (mockups, sketches, or keyboard shortcuts are welcome).
- Which area(s) it touches: core / storage / shield / tabs / net / extensions / AI / CDP / UI / app.
- Whether it should be on by default, opt-in, or configurable.
- Any new dependencies or platform-specific requirements.

## Alternatives Considered

Other approaches, workarounds, or existing browser features that could solve
the problem.

## Scope and Constraints

Please keep these project constraints in mind:

- The browser core is safe Rust with `unsafe_code = "forbid"`; proposals must not
  require `unsafe`.
- The UI shell must remain self-contained with zero external CDN/network
  references.
- Incognito mode must not persist data to disk.
- Cross-platform behavior (Linux/WebKitGTK, Windows/WebView2, macOS/WKWebView)
  should be considered.
- Chrome Web Store CRX support is not a 0.1 goal; userscript/CSS compatibility
  is the current extension path.

## Additional Context

Links, references, related issues, prior art, or examples from other browsers.

## Checklist

- [ ] I searched existing issues and discussions for a similar request.
- [ ] This request respects the project's safety, privacy, and cross-platform constraints.
- [ ] I am willing to help test or implement this feature (optional).
