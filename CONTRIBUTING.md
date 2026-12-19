# Contributing to Rustomium

Thanks for your interest in Rustomium! This guide covers setting up the
toolchain, building both the headless CLI and the native GUI, understanding the
crate architecture, and submitting a high-quality pull request.

By participating, you agree to follow our [Code of Conduct](CODE_OF_CONDUCT.md).
For security issues, please follow [SECURITY.md](SECURITY.md) instead of opening
a public issue.

## Prerequisites

Rustomium targets **Rust edition 2024**, so you need Rust **1.85 or newer**
(stable is recommended). Install Rust with [rustup](https://rustup.rs/):

```bash
rustup toolchain install stable --component rustfmt clippy
rustup default stable
```

Verify your setup:

```bash
rustc --version
cargo --version
cargo fmt --version
cargo clippy --version
```

Git is required to clone the repository.

## Building and Testing

Rustomium builds **headless by default**. The native desktop GUI is gated behind
the optional `gui` feature so that tests, CI linting, and headless automation do
not require desktop WebView development libraries.

### Headless build (default, all platforms)

```bash
# Build the whole workspace
cargo build --workspace

# Run every unit, integration, and doc test
cargo test --workspace

# Lint every target and deny warnings (matches CI)
cargo clippy --workspace --all-targets -- -D warnings

# Check formatting
cargo fmt --all -- --check
```

You can exercise the headless CLI without a GUI window:

```bash
cargo run -p rustomium-app -- --headless https://example.com
cargo run -p rustomium-app -- --headless --incognito https://example.com
cargo run -p rustomium-app -- --check-shield https://doubleclick.net/ad.js
cargo run -p rustomium-app -- --cdp-eval '{"id":1,"method":"Browser.getVersion"}'
cargo run -p rustomium-app -- --dump-shell > shell.html
cargo run -p rustomium-app -- --export-bookmarks
```

### Native GUI build (`--features gui`)

The desktop shell uses [`tao`](https://crates.io/crates/tao) and
[`wry`](https://crates.io/crates/wry) to embed the platform WebView.

```bash
cargo build -p rustomium-app --features gui
cargo run -p rustomium-app --features gui -- https://example.com
```

#### Linux prerequisites

On Debian/Ubuntu (or derivatives), install the WebKitGTK and GTK development
packages:

```bash
sudo apt-get update
sudo apt-get install -y \
  libwebkit2gtk-4.1-dev \
  libgtk-3-dev \
  libayatana-appindicator3-dev \
  librsvg2-dev
```

On Fedora:

```bash
sudo dnf install webkit2gtk4.1-devel gtk3-devel libappindicator-gtk3-devel librsvg2-devel
```

On Arch Linux:

```bash
sudo pacman -S webkit2gtk-4.1 gtk3 libayatana-appindicator librsvg
```

#### Windows prerequisites

The GUI uses the system **WebView2** runtime (Edge WebView). It is preinstalled
on current Windows 10 and Windows 11 systems; if it is missing, install the
Evergreen WebView2 Runtime from Microsoft. No extra SDK is needed to build with
the MSVC toolchain.

#### macOS prerequisites

No extra packages are needed: the GUI uses the system **WKWebView** (WebKit)
framework included with macOS and Xcode command line tools.

### GUI feature check (matches CI)

```bash
cargo check -p rustomium-app --features gui
```

## Workspace Architecture Overview

Rustomium separates **web rendering** (a real platform WebView) from **browser
intelligence** (100% safe Rust). See [ARCHITECTURE.md](ARCHITECTURE.md) for the
diagram.

| Crate | Responsibility |
| --- | --- |
| `crates/rustomium-core` | Strongly typed IDs, `OmniboxResolver` (URL vs. search), `BrowserSettings`, `ProfileConfig` (standard/incognito), `BrowserEvent`, shared errors. |
| `crates/rustomium-storage` | Bundled SQLite (`rusqlite`, WAL) for history, bookmarks, downloads, and sessions; per-profile persistence and `:memory:` Incognito. |
| `crates/rustomium-shield` | Regex-free Rust ad/tracker blocker (hosts rules, EasyList `||domain^`, `@@` exceptions), UTM/tracking parameter stripping, HTTPS upgrade, per-site stats and allowlists. |
| `crates/rustomium-tabs` | Tab lifecycle, workspaces, split view, `Ctrl+Shift+T` closed-tab stack, and the smart RAM auto-suspender (exempts active, split, pinned, muted/audible tabs). |
| `crates/rustomium-net` | Async `reqwest` client (rustls) integrated with `rustomium-shield` pre-flight blocking plus a streaming `DownloadManager`. |
| `crates/rustomium-extensions` | `// ==UserScript==` metadata parser (`@match`, `@exclude`, `@run-at`), matching engine, custom CSS/JS injection bundler. |
| `crates/rustomium-ai` | AI sidebar backend for local Ollama (`/api/chat`) and OpenAI-compatible (`/v1/chat/completions`) APIs with UTF-8-safe context truncation. |
| `crates/rustomium-cdp` | Chrome DevTools Protocol JSON-RPC types, `CdpBackend` trait, and `CdpDispatcher` (`Browser`, `Target`, `Page`, `Runtime`, `DOM`, `Network`). |
| `crates/rustomium-ui` | Self-contained HTML/CSS/JS browser chrome shell (zero external CDNs), horizontal/vertical tabs, workspaces, `Ctrl+K` command palette, panels, and typed JSON IPC. |
| `crates/rustomium-app` | `AppController` unifying all crates, native `tao`/`wry` GUI behind `--features gui`, and the `--headless` CLI. |

## Coding Standards

- **No `unsafe` code.** The workspace sets `unsafe_code = "forbid"` in
  `[workspace.lints.rust]`; every crate inherits it. Do not weaken or remove
  this lint.
- **Clippy clean.** Workspace lints enable `clippy::all` and `clippy::pedantic`
  as warnings. CI runs with `-D warnings`, so run clippy locally before pushing.
  Prefer fixing a lint over adding `#[allow(...)]`; when an allowance is
  genuinely required, use `#[expect(..., reason = "...")]` so stale allowances
  are caught.
- **Formatting.** `rustfmt.toml` defines the project style (edition 2024, max
  width 100). Run `cargo fmt --all` before committing.
- **Errors and boundaries.** Use `thiserror` for library errors and `anyhow` in
  the application layer. Validate URLs, paths, JSON IPC, rule files, and other
  untrusted input; never panic on malformed user input.
- **Tests.** Add focused unit tests beside the code and integration tests under
  `crates/*/tests/` where appropriate. Pure deterministic APIs are preferred so
  behavior stays easy to test.
- **Documentation.** Public items need doc comments; keep `README.md`,
  `ARCHITECTURE.md`, and `docs/` in sync when behavior changes.
- **UI assets.** `crates/rustomium-ui/assets/shell.html` must remain
  self-contained: no external URLs, CDNs, `fetch`, or remote scripts. Preserve
  accessibility attributes (`role`, `aria-*`, `focus-visible`,
  `prefers-reduced-motion`) and typed IPC compatibility.

## Pull Request Guidelines

1. **Open an issue first** for large changes or new features so the approach can
   be discussed before you invest significant time.
2. **Fork and branch** from `main`. Keep each pull request focused on one
   logical change and avoid unrelated refactors.
3. **Use clear commit messages** in imperative mood (for example,
   `tabs: suspend idle background tabs after threshold`).
4. **Add or update tests** for behavior changes and bug fixes. A bug fix should
   include a regression test.
5. **Run the full local verification suite:**

   ```bash
   cargo fmt --all -- --check
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   ```

   If you touched GUI code or `rustomium-ui`, also run:

   ```bash
   cargo check -p rustomium-app --features gui
   ```

6. **Fill out the pull request template**, including a summary, linked issues,
   testing evidence, and screenshots or recordings for visible UI changes.
7. **Keep changes safe and scoped.** Do not modify `Cargo.toml` workspace
   settings, license terms, or the `unsafe_code = "forbid"` lint without prior
   maintainer agreement.
8. **Sign-off / licensing.** By contributing, you agree that your contributions
   are licensed under the project's dual license, `MIT OR Apache-2.0`, and that
   you have the right to submit them.

## Review Process

Maintainers aim to review pull requests within a few business days. CI must pass
on Linux, Windows, and macOS (lint/test matrix, GUI build check, and formatting)
before a pull request is merged. Reviewers may request changes for correctness,
safety, performance, accessibility, or maintainability. Be responsive to
feedback and squash/rebase as requested.

## Community

- Use GitHub Issues for bug reports and feature requests (templates are in
  `.github/ISSUE_TEMPLATE/`).
- Use GitHub Discussions or issue threads for design questions.
- Report security vulnerabilities privately per [SECURITY.md](SECURITY.md).
- Follow the [Code of Conduct](CODE_OF_CONDUCT.md) in every interaction.

Thank you for helping make Rustomium faster, safer, and more private!
