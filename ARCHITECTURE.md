# Rustomium Architecture

Rustomium separates **web content rendering** (delegated to a native high-compatibility WebView via `wry`/`tao`) from **browser intelligence, memory management, networking, storage, privacy, extensions, AI, and UI orchestration** (100% safe Rust, `#![forbid(unsafe_code)]`).

```text
┌────────────────────────────────────────────────────────────────────┐
│                    rustomium-app (GUI + CLI)                       │
│   tao Window + wry Chrome Shell WebView + Tab Content WebViews     │
└───────────────────────────────┬────────────────────────────────────┘
                                │ Typed JSON IPC (rustomium-ui)
     ┌──────────────────────────┼──────────────────────────┐
     ▼                          ▼                          ▼
rustomium-tabs           rustomium-shield           rustomium-storage
(Workspaces, Split,      (Ad/Tracker Blocker,       (SQLite: History,
 RAM Auto-Suspend)        HTTPS Upgrade)             Bookmarks, Sessions,
                                                     Downloads, Profiles)
     │                          │                          │
     ▼                          ▼                          ▼
rustomium-extensions      rustomium-net              rustomium-ai
(Userscripts & CSS)      (Proxy/Download Mgr)       (Ollama / OpenAI)
                                │
                                ▼
                          rustomium-cdp
                   (DevTools JSON-RPC Bridge)
```

## Why This Architecture Wins
1. **Every modern website works immediately** (YouTube, Gmail, GitHub, WebGL, PWAs) without spending 10 years rewriting Blink/V8.
2. **Rust eliminates Chrome's biggest pain points**: aggressive RAM tab hibernation, zero-overhead native adblock/privacy shield, instant cold start, bundled SQLite with clean multi-profile/incognito isolation, and built-in userscripts + AI sidebar.
3. **Incrementally verifiable**: core crates expose pure deterministic APIs suitable for differential testing with `rust-anything`.
