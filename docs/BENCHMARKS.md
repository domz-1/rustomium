# Rustomium — Measured Benchmarks & Performance

All numbers below were measured directly on Linux (`x86_64`) using `--release` builds (`cargo build --release -p rustomium-app --features gui --bin rustomium-app --example bench`).

Reproduce on your own machine:
```bash
cargo run --release -p rustomium-app --example bench
```

---

## 1. Binary & Install Footprint vs Google Chrome

| Metric | Google Chrome (`/opt/google/chrome`) | Rustomium (`rustomium-app --features gui`) | Ratio |
| --- | --- | --- | --- |
| **On-Disk Footprint** | `416 MB` | **`9.1 MB`** | **~45.7× smaller** |

*(Rustomium leverages the OS native WebView runtime while keeping the entire browser intelligence, UI shell, Shield, Storage, Tabs, Extensions, AI, and CDP in a single 9.1 MB safe Rust binary.)*

---

## 2. Cold Headless Startup & Peak RSS Memory

Measured via `/usr/bin/time -f "elapsed_s=%e maxrss_kb=%M"`:
```bash
/usr/bin/time -f "rustomium_elapsed_s=%e maxrss_kb=%M" \
  ./target/release/rustomium-app --headless --incognito https://example.com > /dev/null
```

| Metric | Rustomium (`--headless --incognito`) |
| --- | --- |
| **Cold Startup + State Dump** | **`0.10 s` (`100 ms`)** |
| **Peak RSS Memory** | **`38,900 KB` (`~38.0 MB`)** |

---

## 3. Core Subsystem Throughput (`examples/bench.rs`)

| Subsystem | Workload | Measured Time | Throughput / Result |
| --- | --- | --- | --- |
| **`rustomium-shield`** | 100,000 URL evaluations (EasyList + UTM strip + HTTPS upgrade) | `137.76 ms` | **`725,878 req/s`** |
| **`rustomium-core` (`OmniboxResolver`)** | 100,000 Omnibox URL/search resolutions | `119.46 ms` | **`837,082 ops/s`** |
| **`rustomium-storage` (SQLite)** | 1,000 history visit inserts (`:memory:`) | `49.18 ms` | **`~20,333 inserts/s`** |
| **`rustomium-storage` (SQLite)** | 1,000 history search queries (`LIKE`, limit 10) | `408.04 ms` | **`2,451 queries/s`** |
| **`rustomium-tabs`** | Open & navigate 200 tabs | `585.09 µs` | **`~341,828 tabs/s`** |
| **`rustomium-tabs` (RAM Saver)** | Idle hibernation sweep over 200 tabs (199 suspended) | **`2.71 µs`** | **Est. `15,920 MB` saved** |
