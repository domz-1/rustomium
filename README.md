<div align="center">

<img src="assets/rustomium-logo.png" alt="Rustomium Logo" width="180" />

# Rustomium

**A fast, privacy-first Chrome alternative built in Rust.**

*Full modern web compatibility Day 1, Chrome Material You UI, built-in Rust Ad/Tracker Shield, real RAM tab hibernation, Workspaces, Userscripts, and AI Sidebar — with `#![forbid(unsafe_code)]`.*

[![CI](https://github.com/domz-1/rustomium/actions/workflows/ci.yml/badge.svg)](https://github.com/domz-1/rustomium/actions/workflows/ci.yml)
[![Release](https://github.com/domz-1/rustomium/actions/workflows/release.yml/badge.svg)](https://github.com/domz-1/rustomium/actions/workflows/release.yml)
[![GitHub Release](https://img.shields.io/github/v/release/domz-1/rustomium?include_prereleases&label=download)](https://github.com/domz-1/rustomium/releases/latest)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](LICENSE-MIT)
[![Rust: Safe](https://img.shields.io/badge/rust-forbid(unsafe__code)-orange.svg)](Cargo.toml)
[![Platforms](https://img.shields.io/badge/platforms-Linux%20%7C%20Windows%20%7C%20macOS-lightgrey.svg)](https://github.com/domz-1/rustomium/releases)

<table>
<tr>
<td width="33%" valign="top">

**Chrome Material You UI**  
Rounded Chrome Refresh tabs, pill Omnibox, Bookmarks Bar, `Ctrl+F` Find, Zoom, DevTools, Reader Mode, and New Tab Page.  
[Compare with Chrome →](docs/COMPARISON.md)

</td>
<td width="33%" valign="top">

**Rust Shield & RAM Saver**  
Regex-free EasyList ad/tracker blocker, HTTPS upgrade, UTM stripping, and **real WebView hibernation** to slash RAM usage.  
[See Architecture →](ARCHITECTURE.md)

</td>
<td width="33%" valign="top">

**Workspaces, AI & Userscripts**  
Vertical/Horizontal tab toggle, Split View, `Ctrl+K` Command Palette, Ollama/OpenAI AI Sidebar, and `==UserScript==` engine.  
[Download for Any OS →](https://github.com/domz-1/rustomium/releases/latest)

</td>
</tr>
</table>

[Download (All OSes)](#download--install) · [Chrome vs Rustomium](#chrome-vs-rustomium) · [Quick Start](#quick-start) · [Workspace Crates](#workspace-crates) · [Architecture](ARCHITECTURE.md) · [Contributing](CONTRIBUTING.md)

</div>

---

## Download & Install

Pre-built binaries for **Linux**, **Windows**, and **macOS** are published automatically on [GitHub Releases](https://github.com/domz-1/rustomium/releases/latest):

| Platform | Architecture | Package |
| --- | --- | --- |
| **Linux** | `x86_64` | `rustomium-v*-linux-x86_64.deb` · `rustomium-v*-linux-x86_64.tar.gz` |
| **Windows** | `x86_64` | `rustomium-v*-windows-x86_64.zip` |
| **macOS (Apple Silicon)** | `aarch64` | `rustomium-v*-macos-aarch64.tar.gz` |
| **macOS (Intel)** | `x86_64` | `rustomium-v*-macos-x86_64.tar.gz` |

### Build from Source

```bash
git clone https://github.com/domz-1/rustomium.git
cd rustomium

# Launch native desktop browser (requires WebKitGTK dev headers on Linux)
cargo run --release -p rustomium-app --features gui -- https://example.com
```

> [!TIP]
> On Debian/Ubuntu Linux, install GUI dependencies first:
> `sudo apt-get install -y libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev`

---

## Chrome vs Rustomium

Rustomium gives you **every daily-driver Chrome feature** plus native Rust superpowers. Read the full 12-category breakdown in [`docs/COMPARISON.md`](docs/COMPARISON.md).

| Feature | Google Chrome | Rustomium |
| --- | --- | --- |
| **Core Language & Memory Safety** | C++ (~35M+ LOC) | **100% Safe Rust** (`#![forbid(unsafe_code)]`) |
| **Modern Web Compatibility** | Blink + V8 | **Native WebView (`wry`/`tao`)** — YouTube, Gmail, SPAs work Day 1 |
| **Chrome Material You UI** | Default | **Included** (Horizontal tabs, Omnibox, Bookmarks Bar, `⋮` Menu, NTP) |
| **Vertical Tabs & Workspaces** | Not built-in | **Built-in** (Instant toggle + Split View) |
| **RAM Tab Hibernation** | Basic Memory Saver | **Real WebView destruction + instant restore** |
| **Ad & Tracker Blocking** | Limited Manifest V3 | **Built-in Rust EasyList Shield + UTM Stripper + HTTPS Upgrade** |
| **Command Palette (`Ctrl+K`)** | Not built-in | **Built-in** |
| **Built-in AI Sidebar** | Cloud-only Gemini | **Local Ollama + any OpenAI-compatible API** |
| **Userscripts & Custom CSS** | Needs 3rd-party extension | **Built-in `==UserScript==` & CSS injector** |
| **Passwords, History, Bookmarks, Incognito** | Yes | **Bundled SQLite (`WAL`) + `:memory:` Incognito** |
| **DevTools & CDP Automation** | Yes | **DevTools + `rustomium-cdp` JSON-RPC bridge** |

---

## Measured Performance (`--release`)

Reproducible with `cargo run --release -p rustomium-app --example bench` (see [`docs/BENCHMARKS.md`](docs/BENCHMARKS.md)):

| Metric | Measured Result |
| --- | --- |
| **Binary Footprint** | **`9.1 MB`** (vs `416 MB` Google Chrome on Linux — **~45.7× smaller**) |
| **Cold Headless Startup** | **`0.10 s` (`100 ms`)** · Peak RSS **`~38.0 MB`** |
| **Shield Ad/Tracker Eval** | **`725,878 req/s`** (`100,000` URLs in `137.76 ms`) |
| **Omnibox Resolution** | **`837,082 ops/s`** (`100,000` queries in `119.46 ms`) |
| **200-Tab RAM Hibernation Sweep** | **`2.71 µs`** (suspends `199` idle tabs) |

---

## Quick Start

```bash
# Run all workspace tests & clippy lints
cargo test --workspace
cargo clippy --workspace --all-targets

# Headless CLI & diagnostics
cargo run -p rustomium-app -- --headless https://example.com
cargo run -p rustomium-app -- --headless --incognito https://example.com
cargo run -p rustomium-app -- --check-shield https://doubleclick.net/ad.js
cargo run -p rustomium-app -- --cdp-eval '{"id":1,"method":"Browser.getVersion"}'
```

---

## Workspace Crates

| Crate | Responsibility |
| --- | --- |
| [`rustomium-core`](crates/rustomium-core) | Strongly-typed IDs, smart `OmniboxResolver`, `BrowserSettings`, `ProfileConfig` (Standard & Incognito), `BrowserEvent` |
| [`rustomium-shield`](crates/rustomium-shield) | Regex-free Rust Ad & Tracker Blocker (EasyList `\|\|domain^`, hosts rules, `@@` exceptions), UTM stripping, HTTPS upgrade |
| [`rustomium-storage`](crates/rustomium-storage) | Bundled SQLite (`rusqlite` WAL) for History, Bookmarks, Downloads, Sessions, Passwords & Autofill + `:memory:` Incognito |
| [`rustomium-extensions`](crates/rustomium-extensions) | `// ==UserScript==` metadata parser (`@match`, `@exclude`, `@run-at`) + custom CSS/JS injection bundler |
| [`rustomium-tabs`](crates/rustomium-tabs) | Tab lifecycle, Workspaces, Split View, `Ctrl+Shift+T` closed stack, and Smart RAM Auto-Suspender |
| [`rustomium-net`](crates/rustomium-net) | Async `reqwest` client integrated with `rustomium-shield` pre-flight blocking + streaming `DownloadManager` |
| [`rustomium-ai`](crates/rustomium-ai) | AI Sidebar backend for local **Ollama** and **OpenAI-compatible** APIs with UTF-8 safe context truncation |
| [`rustomium-cdp`](crates/rustomium-cdp) | Chrome DevTools Protocol JSON-RPC types, `CdpBackend` trait, and `CdpDispatcher` |
| [`rustomium-ui`](crates/rustomium-ui) | Self-contained Chrome Material You + Vertical/Workspaces shell (`shell.html`, zero external CDNs) & typed IPC |
| [`rustomium-app`](crates/rustomium-app) | `AppController` unifying all 9 crates, Multi-WebView desktop GUI (`--features gui`), and `--headless` CLI |

---

## Contributing & Open Source

Contributions are warmly welcome! Please read:
- [CONTRIBUTING.md](CONTRIBUTING.md) for setup, coding standards, and pull request workflow.
- [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md) and [SECURITY.md](SECURITY.md).
- Dual-licensed under [MIT](LICENSE-MIT) OR [Apache-2.0](LICENSE-APACHE).
