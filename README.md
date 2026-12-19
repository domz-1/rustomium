<p align="center">
  <img src="assets/rustomium-logo.png" alt="Rustomium Logo" width="220" />
</p>

# Rustomium

**Rustomium** is a fast, modern, privacy-first Chrome alternative built in Rust (`#![forbid(unsafe_code)]` across the entire workspace) using a **Smart Hybrid Architecture**:
- **100% Modern Web Compatibility Day 1** via native embedded WebView (`tao` + `wry` / WebKitGTK / WebView2 / WKWebView).
- **Pure Rust Browser Core** for everything Chrome struggles with: smart RAM tab hibernation, sub-millisecond ad & tracker blocking, bundled SQLite persistence with multi-profile & Incognito isolation, Userscripts/CSS injection, built-in AI Sidebar (Ollama + OpenAI-compatible), Chrome DevTools Protocol (CDP) bridge, and a sleek Horizontal/Vertical tab UI with `Ctrl+K` Command Palette.

---

## Workspace Crates (10 Crates · 257 Passing Tests · 0 Clippy Warnings)

| Crate | Responsibility | Verified Tests |
| --- | --- | --- |
| [`rustomium-core`](crates/rustomium-core) | Strongly-typed IDs, smart `OmniboxResolver`, `BrowserSettings`, `ProfileConfig` (Standard & Incognito), `BrowserEvent` | 38 unit tests |
| [`rustomium-shield`](crates/rustomium-shield) | Regex-free Rust Ad & Tracker Blocker (EasyList `\|\|domain^`, hosts rules, `@@` exceptions), UTM stripping, HTTPS upgrade, per-site stats | 28 unit + 1 doctest |
| [`rustomium-storage`](crates/rustomium-storage) | Bundled SQLite (`rusqlite` WAL) for History, Bookmarks (JSON import/export), Downloads, Sessions + `:memory:` Incognito mode | 20 unit tests |
| [`rustomium-extensions`](crates/rustomium-extensions) | `// ==UserScript==` metadata parser (`@match`, `@exclude`, `@run-at`) + custom CSS/JS injection bundler | 25 unit + 1 doctest |
| [`rustomium-tabs`](crates/rustomium-tabs) | Tab lifecycle, Workspaces, Split View, `Ctrl+Shift+T` closed stack, and **Smart RAM Auto-Suspender** (exempts active, split, pinned & audible tabs) | 31 unit tests |
| [`rustomium-net`](crates/rustomium-net) | Async `reqwest` client integrated with `rustomium-shield` pre-flight blocking + streaming `DownloadManager` | 18 unit tests |
| [`rustomium-ai`](crates/rustomium-ai) | AI Sidebar backend for local **Ollama** (`/api/chat`) and **OpenAI-compatible** (`/v1/chat/completions`) with UTF-8 safe context truncation | 22 unit tests |
| [`rustomium-cdp`](crates/rustomium-cdp) | Chrome DevTools Protocol JSON-RPC types, `CdpBackend` trait, and `CdpDispatcher` (`Browser`, `Target`, `Page`, `Runtime`, `DOM`, `Network`) | 19 unit + 1 doctest |
| [`rustomium-ui`](crates/rustomium-ui) | Self-contained HTML/CSS/JS chrome shell (Zero external CDNs), Horizontal/Vertical tabs, Workspaces, `Ctrl+K` Command Palette, AI/Bookmarks/History/Downloads/Extensions/Settings panels, typed IPC | 34 unit tests |
| [`rustomium-app`](crates/rustomium-app) | `AppController` unifying all 9 crates, native `tao`/`wry` desktop GUI (`--features gui`), and `--headless` CLI | 17 integration + 2 CLI tests |

---

## Quick Start

### 1. Run All Tests & Lints
```bash
cargo test --workspace
cargo clippy --workspace --all-targets
```

### 2. Launch the Native Desktop Browser (`gui` feature)
Requires GTK / WebKitGTK development headers on Linux (`webkit2gtk-4.1`, `gtk+-3.0`):
```bash
cargo run -p rustomium-app --features gui -- https://example.com
```

### 3. Headless CLI & Diagnostic Commands
```bash
# Headless navigation & JSON state snapshot
cargo run -p rustomium-app -- --headless https://example.com

# Incognito mode (in-memory SQLite, zero disk persistence)
cargo run -p rustomium-app -- --headless --incognito https://example.com

# Test Rustomium Shield against a URL
cargo run -p rustomium-app -- --check-shield https://doubleclick.net/ad.js

# Execute a live CDP JSON-RPC command against AppController
cargo run -p rustomium-app -- --cdp-eval '{"id":1,"method":"Browser.getVersion"}'

# Dump the rendered self-contained chrome shell HTML
cargo run -p rustomium-app -- --dump-shell > shell.html

# Export profile bookmarks as JSON
cargo run -p rustomium-app -- --export-bookmarks
```

---

## Architecture, Comparison & Open Source

- **[Chrome vs Rustomium — Giant Feature Comparison](docs/COMPARISON.md)**: Full 12-category comparison covering Chrome parity, RAM hibernation, Shield, AI Sidebar, Workspaces, and Security.
- **[ARCHITECTURE.md](ARCHITECTURE.md)**: Layered pipeline diagram and design principles.
- **[CONTRIBUTING.md](CONTRIBUTING.md)** · **[CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md)** · **[SECURITY.md](SECURITY.md)**: Open source contribution & security guidelines.
- **Downloads (All OSes)**: Pre-built binaries for **Linux** (`.deb` & `.tar.gz`), **Windows** (`.zip`), and **macOS** (Intel & Apple Silicon `.tar.gz`) are published automatically on [GitHub Releases](https://github.com/domz-1/rustomium/releases).

## License

Dual-licensed under [MIT](LICENSE-MIT) OR [Apache-2.0](LICENSE-APACHE).
