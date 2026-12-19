# Security Policy

## Supported Versions

Rustomium is pre-1.0 software. Security fixes are applied to the latest release
on the `main` branch and to the most recent `0.1.x` release line.

| Version | Supported |
| --- | --- |
| `0.1.x` (latest) | Yes |
| Older releases | No |

## Reporting a Vulnerability

**Please do not open public GitHub issues, pull requests, or discussions for
security vulnerabilities.**

Report vulnerabilities privately through GitHub's private vulnerability
reporting for this repository:

<https://github.com/domz-1/rustomium/security/advisories/new>

If GitHub private reporting is unavailable, contact the maintainer
[@domz-1](https://github.com/domz-1) privately to arrange a secure channel.

Please include as much of the following as possible:

- A clear description of the vulnerability and its potential impact.
- Affected version, commit SHA, or release tag.
- Operating system, platform, and whether the GUI (`--features gui`) or
  headless CLI was used.
- Minimal reproduction steps or a proof-of-concept (do not include real user
  data, credentials, or third-party targets).
- Any suggested mitigations or fixes.

### What to Expect

- **Acknowledgement:** within 3 business days.
- **Initial assessment:** within 7 business days, including severity and a
  remediation plan.
- **Updates:** at least every 14 days while the report is open.
- **Credit:** we will credit reporters in the advisory and release notes unless
  you ask to remain anonymous.

Please give us a reasonable opportunity to release a fix before any public
disclosure. We follow coordinated disclosure and will publish a GitHub Security
Advisory once a patched release is available.

## Scope

In scope:

- The Rust workspace crates under `crates/`.
- The embedded browser chrome shell under `crates/rustomium-ui/assets/`.
- The build, CI, and release configuration under `.github/`.
- The ad/tracker blocking engine (`rustomium-shield`), HTTPS upgrade logic,
  userscript/CSS injection (`rustomium-extensions`), SQLite storage
  (`rustomium-storage`), network/download layer (`rustomium-net`), AI client
  (`rustomium-ai`), CDP bridge (`rustomium-cdp`), and the desktop/CLI
  application (`rustomium-app`).

Out of scope:

- Vulnerabilities in the platform WebView itself (WebKitGTK, WebView2, or
  WKWebView) or in the operating system; please report those to the respective
  upstream projects. If Rustomium's integration makes an upstream issue worse,
  we still want to hear about it.
- Vulnerabilities in third-party websites visited with Rustomium.
- Issues that require a compromised local machine, a malicious browser
  extension installed with full privileges, or running untrusted builds.

## Memory-Safety Guarantee

Rustomium's browser core is written in safe Rust. The workspace enforces:

```toml
[workspace.lints.rust]
unsafe_code = "forbid"
```

Every workspace crate inherits `[lints] workspace = true`, so `unsafe` blocks,
`unsafe fn`, and `unsafe impl` are rejected by the compiler across the entire
workspace. CI additionally runs:

```bash
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

on Linux, Windows, and macOS. Any proposed change that requires `unsafe` code
will not be accepted; report any attempt to bypass or weaken this guarantee as
a security issue.

## Security Design Notes

- **Ad/tracker shield:** regex-free, bounded rule parsing with per-site
  allowlists and HTTPS upgrading that exempts local hosts (`localhost`,
  `127.0.0.1`, `::1`, `.local`, `.internal`).
- **Storage isolation:** persistent profiles use a separate bundled SQLite
  database per profile; Incognito uses an in-memory SQLite database only, with
  no disk persistence and no closed-tab history retention.
- **UI shell isolation:** the chrome shell is self-contained, ships zero
  external CDN/network references, escapes injected state for inline script
  context, and communicates with Rust through a typed JSON IPC protocol.
- **AI sidebar:** cloud API keys are read from environment variables named in
  configuration and are not stored in the profile database. Local Ollama
  endpoints are supported for fully offline use.
- **Dependencies:** the network stack uses `rustls` rather than OpenSSL by
  default, and SQLite is compiled from the bundled source (`rusqlite` bundled).
