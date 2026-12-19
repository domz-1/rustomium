# Rustium

A modular, Chromium-inspired web browser engine written in Rust, designed to be built and verified incrementally (including differential checks via [`rust-anything`](https://github.com/erkamyaman/rust-anything)).

## Workspace Crates

| Crate | Chromium Analog | Purpose |
| --- | --- | --- |
| `rustium-url` | `//url` | URL parsing, validation, and relative resolution |
| `rustium-net` | `//net` | HTTP/HTTPS, `file://`, and `data:` fetching with headers & errors |
| `rustium-dom` | `//third_party/blink/.../dom` | Arena-like DOM tree and HTML5 parsing |
| `rustium-css` | `//third_party/blink/.../css` | CSS parsing, selector matching, and computed style cascade |
| `rustium-layout` | `//third_party/blink/.../layout` | Layout tree & geometry calculation (block/inline/flex via `taffy`) |
| `rustium-paint` | `//cc` / `//third_party/skia` | Display list generation and CPU rasterization (`tiny-skia`) |
| `rustium-js` | `//v8` | JavaScript execution engine (`boa_engine`) with DOM hooks |
| `rustium-cdp` | `//content/browser/devtools` | Chrome DevTools Protocol (CDP) JSON-RPC types & dispatcher |
| `rustium-browser` | `//chrome` | Binary providing GUI (`winit` + `softbuffer`) and `--headless` CLI |

## Quick Start

```bash
# Run workspace tests
cargo test --workspace

# Render a URL or local HTML file in headless mode
cargo run -p rustium-browser -- --headless --dump-dom https://example.com

# Launch the desktop window
cargo run -p rustium-browser -- https://example.com
```

## Verification with `rust-anything`

Every core crate exposes clean, deterministic entry points so inputs and outputs can be recorded and differentially checked against Chromium/reference fixtures using `rust-anything`.
