# Rustium Architecture

Rustium mirrors Chromium's layered separation as a Rust Cargo workspace with `#![forbid(unsafe_code)]` enforced at the workspace root.

## Rendering Pipeline

```text
URL input
  └─▶ rustium-url      (parse & resolve URLs)
        └─▶ rustium-net      (fetch bytes, status, MIME type, headers)
              └─▶ rustium-dom      (parse HTML5 into DOM tree)
                    ├─▶ rustium-js       (execute scripts with DOM hooks)
                    └─▶ rustium-css      (extract stylesheets, match selectors, cascade)
                          └─▶ rustium-layout   (compute box geometry)
                                └─▶ rustium-paint    (build display list, rasterize RGBA buffer)
                                      └─▶ rustium-browser  (display in winit window or dump headless)
```

## DevTools & Verification

- `rustium-cdp` defines JSON-RPC message types and a command dispatcher compatible with core CDP domains (`Page`, `DOM`, `Runtime`, `Network`).
- `rust-anything` can target individual crates (`rustium-url`, `rustium-dom`, `rustium-css`, `rustium-layout`, `rustium-net`) to verify parity against reference Chromium outputs.

## Design Rules

1. **Zero `unsafe` by default** (`unsafe_code = "forbid"` in workspace lints).
2. **Deterministic core crates**: parsing, cascade, layout, and paint are pure functions from input to output so golden & differential tests stay fast and reproducible.
3. **Swappable backends**: crates wrap well-tested ecosystem foundations (`url`, `reqwest`, `html5ever`, `cssparser`, `taffy`, `tiny-skia`, `boa_engine`) behind clean Rustium APIs so any layer can later be rewritten or optimized independently.
