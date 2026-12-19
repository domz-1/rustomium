<div align="center">

<img src="assets/rustomium-logo.png" alt="Rustomium Logo" width="200" />

# Rustomium

**A fast, privacy-first Chrome alternative built in 100% safe Rust.**

*Day-1 modern web compatibility via native WebViews, Chrome Material You UI, a 725k req/s Rust Ad/Tracker Shield, real RAM tab hibernation, Workspaces, Userscripts, and an offline-first AI Sidebar — all in a `9.1 MB` binary with `#![forbid(unsafe_code)]`.*

[![CI](https://github.com/domz-1/rustomium/actions/workflows/ci.yml/badge.svg)](https://github.com/domz-1/rustomium/actions/workflows/ci.yml)
[![Release](https://github.com/domz-1/rustomium/actions/workflows/release.yml/badge.svg)](https://github.com/domz-1/rustomium/actions/workflows/release.yml)
[![GitHub Release](https://img.shields.io/github/v/release/domz-1/rustomium?include_prereleases&label=download)](https://github.com/domz-1/rustomium/releases/latest)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](LICENSE-MIT)
[![Rust: Safe](https://img.shields.io/badge/rust-forbid(unsafe__code)-orange.svg)](Cargo.toml)
[![Platforms](https://img.shields.io/badge/platforms-Linux%20%7C%20Windows%20%7C%20macOS-lightgrey.svg)](https://github.com/domz-1/rustomium/releases)
[![Workspace Crates](https://img.shields.io/badge/crates-10%20crates-2ea44f.svg)](#architecture--10-crate-workspace-map)

<table>
<tr>
<td width="33%" valign="top">

**Chrome Material You UI**  
Rounded Chrome Refresh tabs, pill Omnibox, Bookmarks Bar, `Ctrl+F` Find, Zoom (`Ctrl+Scroll`), DevTools (`F12`), Reader Mode, and New Tab Page.  
[Compare with Chrome →](#chrome-vs-rustomium)

</td>
<td width="33%" valign="top">

**Pure Rust Shield & RAM Saver**  
`725k req/s` regex-free EasyList ad/tracker blocker, automatic HTTPS upgrade, UTM stripper, and **real WebView hibernation** to slash RAM usage.  
[View Benchmarks →](#measured-performance--benchmarks)

</td>
<td width="33%" valign="top">

**Workspaces, AI & Userscripts**  
Vertical/Horizontal tab toggle, Split View, `Ctrl+K` Command Palette, local Ollama / OpenAI AI Sidebar, and native `==UserScript==` engine.  
[Explore Features →](#full-feature-deep-dive)

</td>
</tr>
</table>

[Why Rustomium?](#why-rustomium) · [Download & Install](#download--install-all-oses) · [Features](#full-feature-deep-dive) · [Shortcuts](#keyboard-shortcuts-reference) · [Chrome vs Rustomium](#chrome-vs-rustomium) · [Benchmarks](#measured-performance--benchmarks) · [CLI & Headless](#cli--headless-mode-reference) · [Architecture](#architecture--10-crate-workspace-map) · [Contributing](#security-privacy--open-source-contributing)

</div>

---

## Why Rustomium?

Building a modern browser usually forces a painful trade-off:

- **Bloated C++ giants (Chrome / Chromium):** `~416 MB` on disk, tens of millions of lines of C++, aggressive background RAM consumption, telemetry, and Manifest V3 limits on content blocking.
- **From-scratch toy engines:** Years away from rendering YouTube, Gmail, GitHub, Figma, or modern WebGL/SPA apps reliably.

Rustomium solves this with a **Smart Hybrid Architecture**:

1. **100% Day-1 Web Compatibility via Native WebViews (`wry` / `tao`)** — Rendering is delegated to the OS's battle-tested engine (**WebKitGTK 4.1** on Linux, **WebView2 / Blink** on Windows, **WKWebView** on macOS), so real websites work immediately without a 10-year engine rewrite.
2. **100% Safe Rust Browser Intelligence (`#![forbid(unsafe_code)]`)** — Everything that makes a browser fast, private, and ergonomic lives in 10 clean, deterministic Rust crates: tab & workspace orchestration, real RAM hibernation, regex-free EasyList shielding, bundled SQLite WAL storage, userscript injection, local/cloud AI, and CDP automation.
3. **Zero Bloat, Zero External CDNs** — The entire browser core + self-contained Chrome Material You shell ships as a single **`9.1 MB`** release binary with zero telemetry and zero external network dependencies in the UI.

---

## Download & Install (All OSes)

Pre-built binaries and SHA-256 checksums for **Linux**, **Windows**, and **macOS** are published automatically on [GitHub Releases](https://github.com/domz-1/rustomium/releases/latest).

| Platform | Architecture | Package | Install / Run |
| --- | --- | --- | --- |
| **Linux (Debian / Ubuntu)** | `x86_64` | `rustomium-v*-linux-x86_64.deb` | `sudo dpkg -i rustomium-v*-linux-x86_64.deb` |
| **Linux (Universal)** | `x86_64` | `rustomium-v*-linux-x86_64.tar.gz` | `tar -xzf rustomium-*.tar.gz && ./rustomium-app` |
| **Windows** | `x86_64` | `rustomium-v*-windows-x86_64.zip` | Unzip and run `rustomium-app.exe` (uses built-in Edge WebView2) |
| **macOS (Apple Silicon)** | `aarch64` | `rustomium-v*-macos-aarch64.tar.gz` | `tar -xzf rustomium-*.tar.gz && ./rustomium-app` |
| **macOS (Intel)** | `x86_64` | `rustomium-v*-macos-x86_64.tar.gz` | `tar -xzf rustomium-*.tar.gz && ./rustomium-app` |

### Debian / Ubuntu `.deb` Quick Install

```bash
# Download the latest .deb from GitHub Releases, then:
sudo dpkg -i rustomium-v*-linux-x86_64.deb
sudo apt-get install -f   # resolves WebKitGTK runtime dependencies if needed
rustomium-app https://example.com
```

### Build from Source

Requires Rust (Edition 2024 toolchain via [rustup](https://rustup.rs/)).

```bash
git clone https://github.com/domz-1/rustomium.git
cd rustomium

# Run the native desktop browser (GUI)
cargo run --release -p rustomium-app --features gui -- https://example.com

# Or run headless CLI / tests without GUI dependencies
cargo test --workspace
cargo run --release -p rustomium-app -- --headless https://example.com
```

> [!TIP]
> **Linux GUI build prerequisites (Debian / Ubuntu):**
> ```bash
> sudo apt-get update && sudo apt-get install -y \
>   libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev
> ```

---

## Full Feature Deep Dive

### Chrome Material You UI & Daily-Driver Parity
- **Multi-WebView Tab Isolation:** Dedicated native content WebView per active tab, cleanly separated from the self-contained Chrome Material You shell (`shell.html`, zero external CDN fetches).
- **Complete Chrome Toolbar & Controls:** Back/Forward/Reload history stacks, pill Omnibox with live suggestions (open tabs, history, bookmarks), toggleable **Bookmarks Bar** (`Ctrl+Shift+B`), `⋮` Chrome menu, **Find in Page** (`Ctrl+F`), **Zoom** (`Ctrl++`/`-`/`0` & `Ctrl+Scroll`), **Reader Mode**, **Print** (`Ctrl+P`), **Save Page** (`Ctrl+S`), **DevTools** (`F12`), and a **New Tab Page** (`rustomium://newtab`).
- **Themes & Accessibility:** Light, Dark, and System theme modes (`ThemeMode`), `prefers-reduced-motion` support, and full ARIA landmarks (`role="tablist"`, `aria-selected`, keyboard focus rings).

### Real RAM Hibernation (`rustomium-tabs`)
- **True WebView Teardown & Instant Restore:** Idle background tabs transition to `Suspended { suspended_at }` (default `15` minutes, configurable or `0` to disable), tearing down idle WebView memory and seamlessly reloading when reactivated.
- **Smart Default Exemptions:** Active tabs, tabs in Split View, pinned tabs, and audible tabs are **never** suspended.
- **Live RAM Badge:** The shell displays active vs. suspended counts and estimated RAM savings (`80 MB` heuristic per suspended tab), plus one-click manual tab hibernation.

### Pure Rust Privacy Shield (`rustomium-shield` & `rustomium-net`)
- **Regex-Free EasyList Engine (`725k req/s`):** Compiles domain anchors (`||domain^`), hosts rules (`0.0.0.0 domain`), path substrings, and `@@` exception rules into `HashSet` lookups — zero regex backtracking, zero ReDoS risk.
- **Automatic HTTPS Upgrade:** Upgrades `http://` to `https://` by default while exempting local development hosts (`localhost`, `127.0.0.1`, `::1`, `.local`, `.internal`).
- **Tracking Parameter Stripper:** Automatically strips `utm_*` and common click-ID trackers (`fbclid`, `gclid`, `dclid`, `msclkid`, `mc_cid`, `mc_eid`, `igshid`, `yclid`, etc.) without breaking query order or fragments.
- **Per-Site Allowlist & Live Counter:** Toggle Shield per site and view real-time blocked/upgraded/stripped counters directly in the toolbar.

### Workspaces, Vertical Tabs & Split View
- **First-Class Workspaces:** Organize browsing by context (Work, Research, Personal) with per-workspace active tabs, tab movement between workspaces, and instant switching.
- **Horizontal ↔ Vertical Tabs:** Flip between classic Chrome horizontal tabs and a sleek vertical tab sidebar in one click or via `Ctrl+K`.
- **Split View & Undo Close:** Built-in side-by-side split model (clamped `[0.2, 0.8]` ratio with automatic cleanup) and a 50-entry non-incognito `Ctrl+Shift+T` closed-tab stack.

### Smart Omnibox (`rustomium-core`)
- Classifies explicit URLs, bare hostnames, `localhost`, IPv4/IPv6 literals, and search queries at `837k ops/s`.
- Supports **Google**, **DuckDuckGo**, **Kagi**, or any **Custom** search engine URL template, with unified autocomplete across open tabs, SQLite history, and bookmarks.

### Storage, Profiles, Incognito, Passwords & Autofill (`rustomium-storage`)
- **Bundled SQLite (`WAL` Mode):** Zero external database setup; stores History, Bookmarks (with JSON export/import), Downloads, Sessions, Passwords & Autofill data in isolated per-profile databases (`--profile <name>`).
- **True In-Memory Incognito (`--incognito`):** Backed by `Connection::open_in_memory()` — zero disk writes, excluded from session persistence and the `Ctrl+Shift+T` closed-tab stack.

### Built-in AI Sidebar (`rustomium-ai`)
Provider-agnostic, privacy-first AI actions (`summarize_page`, `extract_key_points`, `translate_page`, `chat_with_page`) with UTF-8-safe context truncation (8,000-character default cap). Works **100% offline with local Ollama** or with any **OpenAI-compatible API**:

```bash
# Local Ollama (default: http://127.0.0.1:11434, model: llama3.2)
ollama pull llama3.2
ollama serve

# Or point to any OpenAI-compatible API via environment variable (never stored in SQLite)
export OPENAI_API_KEY="sk-..."
```

### Native Userscripts & Custom CSS (`rustomium-extensions`)
Drop standard `==UserScript==` files or custom CSS into your extensions directory — no Tampermonkey required. Supports `@match`, `@exclude`, `<all_urls>`, and `@run-at` (`document-start`, `document-end`, `document-idle`):

```javascript
// ==UserScript==
// @name        Clean Hacker News Reader
// @match       https://news.ycombinator.com/*
// @exclude     https://news.ycombinator.com/submit
// @run-at      document-end
// ==/UserScript==
(() => {
  document.body.style.maxWidth = '920px';
  document.body.style.margin = '0 auto';
})();
```

### Chrome DevTools Protocol Bridge (`rustomium-cdp`)
Typed JSON-RPC dispatcher supporting `Browser`, `Target`, `Page`, `Runtime`, `DOM`, and `Network` commands directly from the CLI or automation tooling:

```bash
# Query browser version via CDP JSON-RPC
rustomium-app --cdp-eval '{"id":1,"method":"Browser.getVersion"}'

# Navigate and inspect live state in headless mode
rustomium-app --headless --cdp-eval '{"id":2,"method":"Page.navigate","params":{"url":"https://rust-lang.org"}}'
```

---

## Keyboard Shortcuts Reference

| Shortcut (Linux / Windows) | Shortcut (macOS) | Action |
| --- | --- | --- |
| `Ctrl+T` | `Cmd+T` | Open a new tab |
| `Ctrl+W` | `Cmd+W` | Close active tab |
| `Ctrl+Shift+T` | `Cmd+Shift+T` | Reopen last closed tab (up to 50 tabs) |
| `Ctrl+L` | `Cmd+L` | Focus & select the Omnibox |
| `Ctrl+K` | `Cmd+K` | Open Command Palette (search tabs, workspaces & commands) |
| `Ctrl+F` | `Cmd+F` | Open Find in Page bar (`Enter` next, `Shift+Enter` prev) |
| `Ctrl++` / `Ctrl+=` | `Cmd++` / `Cmd+=` | Zoom in |
| `Ctrl+-` | `Cmd+-` | Zoom out |
| `Ctrl+0` | `Cmd+0` | Reset page zoom to `100%` |
| `Ctrl+Scroll` | `Cmd+Scroll` | Smooth zoom in/out inside content WebViews |
| `Ctrl+Shift+B` | `Cmd+Shift+B` | Toggle Bookmarks Bar |
| `Ctrl+D` | `Cmd+D` | Bookmark / unbookmark active page |
| `Ctrl+P` | `Cmd+P` | Print active page |
| `Ctrl+S` | `Cmd+S` | Save active page |
| `F12` or `Ctrl+Shift+I` | `F12` or `Cmd+Shift+I` | Toggle Developer Tools |
| `Esc` | `Esc` | Dismiss Command Palette, Find Bar, menus, or side panels |

---

## Chrome vs Rustomium

Rustomium delivers daily-driver Chrome ergonomics plus native Rust superpowers. For an honest, 12-category engineering comparison (including where Chrome still leads), read [`docs/COMPARISON.md`](docs/COMPARISON.md).

| Feature | Google Chrome | Rustomium |
| --- | --- | --- |
| **Core Language & Memory Safety** | C++ (`~35M+` LOC) | **100% Safe Rust** (`#![forbid(unsafe_code)]`, 10 crates) |
| **On-Disk Footprint (Linux)** | `416 MB` | **`9.1 MB`** (**~45.7× smaller**) |
| **Modern Web Compatibility** | Blink + V8 | **Native WebView (`wry`/`tao`)** — YouTube, Gmail, SPAs work Day 1 |
| **Chrome Material You UI** | Default | **Built-in** (Tabs, Omnibox, Bookmarks Bar, `Ctrl+F`, Zoom, `⋮` Menu, NTP) |
| **Vertical Tabs & Workspaces** | Not built-in | **Built-in** (Instant toggle + Split View) |
| **RAM Tab Hibernation** | Memory Saver | **Real WebView teardown + instant restore** (exempts active/split/pinned/audible) |
| **Ad & Tracker Blocking** | Extension-only (MV3 limits) | **On by default**: `725k req/s` Rust EasyList Shield + UTM Stripper + HTTPS Upgrade |
| **Command Palette (`Ctrl+K`)** | Not built-in | **Built-in** (fuzzy search across tabs, workspaces & commands) |
| **Built-in AI Sidebar** | Cloud-only Gemini | **Local Ollama (offline) + any OpenAI-compatible API** |
| **Userscripts & Custom CSS** | Needs 3rd-party extension | **Built-in `==UserScript==` & CSS injector** |
| **Storage, Profiles & Incognito** | SQLite + LevelDB + Sync | **Bundled SQLite (`WAL`)** per profile + **true `:memory:` Incognito** |
| **DevTools & Automation** | DevTools + full CDP | **DevTools (`F12`) + `rustomium-cdp` JSON-RPC bridge & `--headless` CLI** |
| **Telemetry & Licensing** | Proprietary, usage metrics | **Zero telemetry** · Dual-licensed **MIT OR Apache-2.0** |

---

## Measured Performance & Benchmarks

All numbers below were measured on Linux (`x86_64`) using `--release` builds. Full methodology is documented in [`docs/BENCHMARKS.md`](docs/BENCHMARKS.md).

| Benchmark / Metric | Measured Result | Comparison / Notes |
| --- | --- | --- |
| **Release Binary Size (`--features gui`)** | **`9.1 MB`** | vs `416 MB` Google Chrome — **~45.7× smaller** |
| **Cold Headless Startup (`--headless --incognito`)** | **`0.10 s` (`100 ms`)** | Peak RSS: **`~38.0 MB`** (`38,900 KB`) |
| **Shield Ad/Tracker Evaluation** | **`725,878 req/s`** | `100,000` URLs (EasyList + UTM + HTTPS) in `137.76 ms` |
| **Omnibox Query Resolution** | **`837,082 ops/s`** | `100,000` URL/search resolutions in `119.46 ms` |
| **SQLite History Inserts (`:memory:`)** | **`~20,333 inserts/s`** | `1,000` visit upserts in `49.18 ms` |
| **SQLite History Search (`LIKE`, limit 10)** | **`2,451 queries/s`** | `1,000` search queries in `408.04 ms` |
| **Tab Lifecycle Open & Navigate** | **`~341,828 tabs/s`** | `200` tabs opened & navigated in `585.09 µs` |
| **200-Tab RAM Hibernation Sweep** | **`2.71 µs`** | Suspends `199` idle tabs (est. `15,920 MB` saved) |

Reproduce these benchmarks on your own machine:

```bash
cargo run --release -p rustomium-app --example bench
```

---

## CLI & Headless Mode Reference

Every flag in `rustomium-app` works out of the box in both GUI and headless/CI environments:

| Flag | Description |
| --- | --- |
| `[URL]` | Optional positional initial URL or search query |
| `--headless` | Run without opening a GUI window and print a JSON state/navigation summary |
| `--incognito` | Launch an ephemeral in-memory `:memory:` profile with zero disk persistence |
| `--profile <NAME>` | Open a named persistent profile (default: `default`) |
| `--check-shield <URL>` | Evaluate a URL against `rustomium-shield` and print JSON decision + stats |
| `--cdp-eval <JSON>` | Execute a single CDP JSON-RPC request against the live `AppController` |
| `--dump-shell` | Print the rendered, self-contained HTML chrome shell to stdout |
| `--export-bookmarks` | Export the active profile's bookmarks as JSON |

### Concrete CLI Examples

```bash
# Launch native GUI with a dedicated work profile
rustomium-app --profile work https://github.com

# Run headless incognito and dump JSON browser state
rustomium-app --headless --incognito https://example.com

# Test the Rust Shield against an ad/tracker URL
rustomium-app --check-shield "https://doubleclick.net/ad.js?utm_source=test"

# Execute a Chrome DevTools Protocol command
rustomium-app --cdp-eval '{"id":1,"method":"Browser.getVersion"}'

# Export bookmarks for backup or scripting
rustomium-app --profile work --export-bookmarks > bookmarks.json

# Inspect the self-contained Material You HTML shell
rustomium-app --dump-shell > shell-preview.html
```

---

## Architecture & 10-Crate Workspace Map

See [`ARCHITECTURE.md`](ARCHITECTURE.md) for the full architectural rationale.

```mermaid
flowchart TD
    App["rustomium-app (GUI + CLI)<br/>tao Window + wry Shell & Tab WebViews"]
    UI["rustomium-ui<br/>Typed JSON IPC & Material You Shell"]
    Core["rustomium-core<br/>IDs, Omnibox, Settings, Profiles"]
    Tabs["rustomium-tabs<br/>Workspaces, Split View, RAM Auto-Suspend"]
    Shield["rustomium-shield<br/>EasyList Blocker, HTTPS Upgrade, UTM Stripper"]
    Storage["rustomium-storage<br/>Bundled SQLite WAL + :memory: Incognito"]
    Ext["rustomium-extensions<br/>==UserScript== & Custom CSS Injector"]
    Net["rustomium-net<br/>Async reqwest + Shield + DownloadManager"]
    AI["rustomium-ai<br/>Local Ollama & OpenAI-Compatible Sidebar"]
    CDP["rustomium-cdp<br/>DevTools JSON-RPC Dispatcher"]

    App --> UI
    App --> Core
    UI --> Tabs
    UI --> Shield
    UI --> Storage
    Tabs --> Ext
    Shield --> Net
    Storage --> AI
    App --> CDP
```

| Crate | Responsibility |
| --- | --- |
| [`rustomium-core`](crates/rustomium-core) | Strongly-typed IDs, `OmniboxResolver`, `BrowserSettings`, `ProfileConfig` (Standard & Incognito), and `BrowserEvent` |
| [`rustomium-shield`](crates/rustomium-shield) | Regex-free Rust Ad & Tracker Blocker (EasyList `\|\|domain^`, hosts rules, `@@` exceptions), UTM stripping, and HTTPS upgrade |
| [`rustomium-storage`](crates/rustomium-storage) | Bundled SQLite (`rusqlite` WAL) for History, Bookmarks, Downloads, Sessions, Passwords & Autofill + `:memory:` Incognito |
| [`rustomium-extensions`](crates/rustomium-extensions) | `// ==UserScript==` metadata parser (`@match`, `@exclude`, `@run-at`) and custom CSS/JS injection bundler |
| [`rustomium-tabs`](crates/rustomium-tabs) | Tab lifecycle state machine, Workspaces, Split View, 50-entry `Ctrl+Shift+T` stack, and Smart RAM Auto-Suspender |
| [`rustomium-net`](crates/rustomium-net) | Async `reqwest` (`rustls-tls`) client integrated with `rustomium-shield` pre-flight blocking and streaming `DownloadManager` |
| [`rustomium-ai`](crates/rustomium-ai) | AI Sidebar backend for local **Ollama** and **OpenAI-compatible** APIs with UTF-8-safe context truncation |
| [`rustomium-cdp`](crates/rustomium-cdp) | Chrome DevTools Protocol JSON-RPC types, `CdpBackend` trait, and `CdpDispatcher` |
| [`rustomium-ui`](crates/rustomium-ui) | Self-contained Chrome Material You + Vertical/Workspaces shell (`shell.html`, zero external CDNs) and typed IPC |
| [`rustomium-app`](crates/rustomium-app) | `AppController` unifying all 9 crates, Multi-WebView desktop GUI (`--features gui`), and `--headless` CLI |

---

## Security, Privacy & Open Source Contributing

- **Memory-Safe by Construction:** Every crate in the workspace inherits `[workspace.lints.rust] unsafe_code = "forbid"` alongside `clippy::all` and `clippy::pedantic` enforced in CI.
- **Zero Telemetry:** Rustomium contains no analytics, crash-reporting phone-home, or external CDN calls. Local Ollama keeps AI prompts 100% on-device.
- **Contributing:** Pull requests, bug reports, and feature discussions are warmly welcome!
  - Read [`CONTRIBUTING.md`](CONTRIBUTING.md) for local setup, formatting, clippy, and test guidelines.
  - Review our [`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md) and [`SECURITY.md`](SECURITY.md) vulnerability disclosure policy.
- **License:** Dual-licensed under [`MIT`](LICENSE-MIT) OR [`Apache-2.0`](LICENSE-APACHE), at your option.
