# Rustomium

**Rustomium** is a fast, modern, privacy-first Chrome alternative built in Rust using a **Smart Hybrid Architecture**:
- **100% Modern Web Compatibility Day 1** via native embedded WebView (`wry` / `tao`, with pluggable engine backend for CEF/Servo).
- **Pure Rust Performance & Memory Efficiency** for every browser subsystem: smart RAM tab hibernation, sub-millisecond ad/tracker shield, SQLite-backed history/bookmarks/downloads/sessions/profiles, userscripts/CSS injection, built-in AI sidebar, Chrome DevTools Protocol (CDP) bridge, and sleek horizontal/vertical tab UI with `Ctrl+K` Command Palette.

## Workspace Crates

| Crate | Responsibility |
| --- | --- |
| `rustomium-core` | Shared types, Omnibox/URL resolver, Settings, Profiles, Incognito mode, Events |
| `rustomium-storage` | Bundled SQLite store for History, Bookmarks, Downloads, Sessions & Per-Profile isolation |
| `rustomium-shield` | Ultra-fast Rust Ad & Tracker Blocker (EasyList/hosts rules, per-site stats, HTTPS upgrade) |
| `rustomium-tabs` | Tab Manager, Workspaces, Split View, and Smart RAM Auto-Suspender (LRU idle hibernation) |
| `rustomium-net` | Async Rust HTTP client, local proxy/interceptor hooks, and resumable Download Manager |
| `rustomium-extensions` | Lightweight Userscripts (`==UserScript==` `@match`) & custom CSS injector |
| `rustomium-ai` | Built-in AI Sidebar backend (Ollama local + OpenAI-compatible cloud APIs) |
| `rustomium-cdp` | Chrome DevTools Protocol (CDP) JSON-RPC types & local dispatcher |
| `rustomium-ui` | Modern Browser Chrome UI (Horizontal/Vertical tabs, Workspaces, Omnibox, `Ctrl+K`, AI Sidebar) + typed IPC |
| `rustomium-app` | Desktop GUI (`--features gui`) & Headless CLI (`rustomium`) |

## Quick Start

```bash
# Run all workspace tests
cargo test --workspace

# Run headless CLI / inspect mode
cargo run -p rustomium-app -- --headless https://example.com

# Launch native desktop browser window
cargo run -p rustomium-app --features gui -- https://example.com
```
