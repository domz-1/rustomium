# Google Chrome vs. Rustomium

A detailed, side-by-side comparison of **Google Chrome** (desktop stable channel,
2026) and **Rustomium** (`0.1.0`, commit snapshot of this repository) across 12
categories: architecture, rendering, tabs, memory, privacy, UX parity,
productivity, extensions, AI, storage, automation, and distribution/licensing.

> **How to read this document**
>
> - **Chrome** refers to Google Chrome's desktop browser (Windows, macOS, Linux).
>   Chrome ships frequent stable updates, so specific UI labels and policies can
>   change between releases; this comparison focuses on capabilities and
>   architecture rather than version-specific menu paths.
> - **Rustomium** refers to the `0.1.0` workspace in this repository as it
>   actually exists today, not to a hypothetical future version.
> - Status labels used for Rustomium: **Built-in** (implemented and tested in
>   code), **Partial** (core logic exists but UI/platform wiring or edge
>   coverage is incomplete), **Roadmap** (not implemented in `0.1.0`).
> - Both browsers are evaluated on the same axes. Where Chrome is better, this
>   document says so; where Rustomium has a genuine architectural advantage, it
>   explains why and what the trade-off is.

---

## Executive Summary

| # | Category | Google Chrome | Rustomium `0.1.0` | Edge |
| --- | --- | --- | --- | --- |
| 1 | Core architecture & memory safety | C++ Blink/V8 + multi-process sandbox; mature hardening, not memory-safe by construction | 100% safe Rust browser core (`unsafe_code = "forbid"`), platform WebView for rendering | Chrome on process-hardening maturity; Rustomium on core language safety |
| 2 | Web compatibility & rendering | Own Blink/V8 engine; highest compatibility & predictable cross-OS rendering | Native WebView (`wry`/`tao`): WebView2, WebKitGTK 4.1, WKWebView; modern sites work, engine varies by OS | **Chrome** |
| 3 | Tabs, workspaces, split view | Tab groups, tab search, profiles, windows; no first-class workspaces/split view | Workspaces, split-view model, pin/mute/audible, duplicate/move, 50-entry undo close | **Rustomium** (concept), Chrome on ecosystem maturity |
| 4 | RAM & auto-hibernation | Memory Saver with configurable modes and site exceptions; measured discard | 15-min idle auto-suspend, exempts active/split/pinned/audible, ~80 MB/tab estimate | Rough tie; Chrome has real memory metrics, Rustomium has smarter default exemptions |
| 5 | Privacy, ad/tracker blocking, HTTPS | No built-in content blocker; extensions/Safe Browsing; HTTPS-First optional | On-by-default regex-free shield (37 domain anchors + 7 path rules), param stripping, HTTPS upgrade, per-site stats/allowlist | **Rustomium** out of the box; Chrome with uBlock Origin-class extensions is comparable |
| 6 | UI & Chrome UX parity | Mature: tabs, omnibox, bookmarks bar, `Ctrl+F`, zoom, DevTools, customizable NTP | Tabs/omnibox/side panels/command palette built; bookmarks panel; no `Ctrl+F`, zoom, DevTools UI, or full bookmarks bar yet | **Chrome** |
| 7 | Productivity & power tools | No desktop command palette; Reading List/Reading Mode limited; rich shortcuts | `Ctrl+K` command palette, `Ctrl+L`/`Ctrl+T`/`Ctrl+Shift+T`; no reader mode yet | **Rustomium** on palette; Chrome on breadth |
| 8 | Extensions & userscripts | Full Chrome Web Store, Manifest V3 APIs, enterprise policies | Userscripts (`@match`/`@exclude`/`@run-at`) + custom CSS/JS injection; no CRX/Web Store/chrome.* APIs | **Chrome** |
| 9 | Built-in AI sidebar | Gemini integration in Chrome (cloud, Google account, sign-in) | Provider-agnostic client for local Ollama and OpenAI-compatible APIs; summarize/key-points/translate/chat; UI wiring partial | **Rustomium** on privacy/local-first design; Chrome on polish/integration |
| 10 | Storage, profiles, incognito, passwords/autofill | SQLite + LevelDB profiles, sync, Google Password Manager, passkeys, autofill, payment/address | Bundled SQLite WAL per profile; true in-memory Incognito; bookmarks JSON import/export; **no passwords/autofill/sync** | **Chrome** |
| 11 | Automation & CDP | Full CDP over WebSocket, DevTools, Puppeteer/Playwright, headless shell | Typed CDP dispatcher subset (Browser/Target/Page/Runtime/DOM/Network), CLI `--cdp-eval` and `--headless` | **Chrome** |
| 12 | Distribution & open source | Signed installers for all major OSes, auto-update, enterprise MSI/PKG, proprietary license | GitHub Actions builds Linux `.tar.gz` + `.deb`, Windows `.zip`, macOS Intel + Apple Silicon `.tar.gz`, SHA256 sums; MIT OR Apache-2.0 | **Rustomium** on openness/licensing; Chrome on distribution maturity |

---

## 1. Core Architecture & Memory Safety (`#![forbid(unsafe_code)]` Rust vs C++)

### Side-by-side

| Dimension | Google Chrome | Rustomium |
| --- | --- | --- |
| Primary implementation language | C++ (Blink, V8, GPU, network service), with some Rust components and platform code | **Rust (edition 2024)** for all 10 workspace crates; rendering delegated to the platform WebView |
| Memory-safety model | Not memory-safe by construction; mitigated with process sandboxing, Site Isolation, PartitionAlloc, MiraclePtr, CFI, ASLR/DEP, fuzzing, and a dedicated security team | Compiler-enforced: `[workspace.lints.rust] unsafe_code = "forbid"` and every crate inherits `[lints] workspace = true`; `unsafe` blocks/functions/impls do not compile |
| Process architecture | Multi-process: browser, renderer (per site/process), GPU, network service, utility processes; sandboxed renderers | Single native app process hosting the shell + platform WebView; WebView process architecture is managed by WebKit/WebView2, not by Rustomium |
| Attack surface controlled by the browser project | Entire engine: Blink, V8, Skia, networking, IPC, GPU stack | Browser-intelligence crates + embedded shell; **the WebView engine itself remains a platform C/C++ component** (WebKit/WebView2) outside Rustomium's `forbid(unsafe_code)` boundary |
| Deterministic core | Tightly coupled to browser runtime | Pure deterministic APIs in `rustomium-core`, `rustomium-shield`, `rustomium-tabs`, `rustomium-storage`, `rustomium-extensions`, `rustomium-cdp`, `rustomium-ai`, `rustomium-ui` |
| Lint and test gates | Large internal test/fuzz infrastructure | `cargo test --workspace` (10 crates, 257 tests reported in README), `cargo clippy --workspace --all-targets -- -D warnings` with `clippy::all` + `clippy::pedantic`, plus `cargo fmt --all -- --check` in CI |
| Crash/undefined-behavior class from app code | Memory corruption bugs are a historical and ongoing risk class in large C++ codebases | Eliminated in Rustomium's own crates by the Rust type system and the `unsafe_code = "forbid"` lint |
| Supply chain / dependency posture | Massive C++ monorepo and third-party dependencies | Small Rust workspace; bundled SQLite (`rusqlite`), `rustls` TLS in `reqwest`, explicit crate boundaries |

### Analysis

**Where Chrome is strong.** Chrome's architecture is the product of nearly two
decades of adversarial engineering. Its multi-process site isolation puts
renderers in sandboxes, so a memory-corruption bug in one renderer is contained
by OS-level separation and a tightly scoped IPC surface. Chrome also invests
heavily in C++ hardening (PartitionAlloc, MiraclePtr, CFI, stack protections)
and continuous fuzzing. A safe-Rust core does **not** make Rustomium immune to
engine vulnerabilities: on Linux Rustomium embeds WebKitGTK, on Windows WebView2
(Chromium/Blink), and on macOS WKWebView (WebKit), and those engines are written
in C++ and process untrusted web content.

**Where Rustomium is strong.** Everything Rustomium itself owns — URL and
omnibox parsing, the ad/tracker engine, tab state machine, SQLite persistence,
userscript parsing/matching, AI prompt handling, CDP JSON-RPC handling, and the
embedded HTML/CSS/JS shell — is compiled under `#![forbid(unsafe_code)]`. There
is no `unsafe` escape hatch in the workspace: a contributor cannot introduce a
use-after-free or buffer overflow in Rustomium's Rust code by accident, and CI
enforces that guarantee. The shell is self-contained with zero external CDN or
network references, and its injected JSON state is escaped for inline-script
context, reducing injection risk. The codebase is small enough (10 crates, 257
tests) for a new contributor to audit end to end — a stark contrast to Chrome.

**Trade-off.** Rustomium trades control of the rendering engine for safety and
development speed. It does not own the sandbox boundary of the engine, cannot
apply Chrome-style site isolation to its own process model, and inherits
whichever engine hardening the host platform ships. Conversely, it avoids
Chrome's enormous C++ attack surface in browser-owned subsystems.

**Verdict:** Rustomium has the stronger **memory-safety guarantee over its own
code**; Chrome has the stronger **defense-in-depth architecture around web
content** because it controls and sandboxes the full engine.

---

## 2. Web Compatibility & Rendering Engine

### Side-by-side

| Dimension | Google Chrome | Rustomium |
| --- | --- | --- |
| Rendering engine | Blink (own fork of WebCore) | Platform WebView via `wry` 0.47 + `tao` 0.30: **WebView2** (Chromium/Blink) on Windows, **WebKitGTK 4.1** on Linux, **WKWebView** (WebKit) on macOS |
| JavaScript engine | V8 | Platform engine: V8 in WebView2; JavaScriptCore in WebKitGTK/WKWebView |
| Consistency across OSes | Identical engine and version across Windows/macOS/Linux | Three different engines with different release cadences and feature sets; rendering and JS behavior can differ by OS |
| Standards support | Market-leading; Google is a top contributor to web standards and ships features early | Good on modern sites through the platform WebViews, but "Chrome-only" behaviors and bleeding-edge APIs may lag or differ on Linux/macOS |
| Media & DRM | Widevine CDM built in; proprietary codecs integrated | Depends on platform WebView and installed GStreamer/DRM plugins; wide DRM coverage is not guaranteed, especially on Linux |
| PWAs / install / notifications | Full PWA install, Web Push, File System Access, shortcuts | Browser-level PWA install/Web Push orchestration not implemented in `0.1.0`; site capabilities depend on platform WebView |
| Hardware APIs | WebGL/WebGPU, WebUSB, WebBluetooth, WebSerial, WebHID, MIDI, etc., with permission UI | Only what the host WebView exposes and what Rustomium wires up; no permission-prompt UI yet |
| Per-tab content in the GUI | Separate renderer content view per tab | `rustomium-app` 0.1 ships the native window + embedded chrome shell and IPC controller; full per-tab content WebView embedding/lifecycle is the main remaining GUI integration milestone |
| Custom engine replacement path | N/A (owns engine) | Clean abstraction allows future CEF/Servo swap without rewriting core crates |

### Analysis

**Why Rustomium delegates rendering.** Rebuilding Blink and V8 from scratch is a
multi-decade, thousands-of-engineers effort. Rustomium's "Smart Hybrid
Architecture" deliberately avoids that: it uses `tao`/`wry` to embed the OS
WebView so that modern sites (Gmail, GitHub, YouTube, WebGL, complex SPAs) are
rendered by a real, maintained engine from day one. This is the pragmatic choice
for a new browser.

**The honest caveat.** "Day-1 compatibility" is not the same as "identical to
Chrome on every OS." On Windows, WebView2 is Chromium-based and is close to
Chrome; on macOS, WKWebView tracks Safari; on Linux, WebKitGTK tracks WebKit.
A site that depends on a Chrome-only API, a specific Widevine DRM configuration,
Chrome enterprise policies, or a browser-extension-injected DOM will behave
differently. Additionally, as of `0.1.0`, the desktop GUI shell and controller
exist, but the full per-tab content WebView layer described in
[`ARCHITECTURE.md`](../ARCHITECTURE.md) is still being wired up — the headless
CLI, controller, navigation/shield state, and shell rendering are functional and
tested, while full interactive page rendering in tabs is an integration
milestone.

**Where Chrome wins decisively.** Predictable cross-platform rendering, DRM
streaming, PWA/Web Push, hardware APIs, accessibility parity, and the
performance of a purpose-built compositor.

**Verdict:** **Chrome.** Rustomium has a credible compatibility strategy and a
clean path to improve it, but it cannot claim Chrome-level rendering consistency
or media/DRM completeness yet.

---

## 3. Tab Management, Workspaces & Split View

### Side-by-side

| Feature | Google Chrome | Rustomium (`rustomium-tabs`, `rustomium-ui`) |
| --- | --- | --- |
| Basic tabs (new/close/activate/reorder) | Built-in, mature | Built-in state machine in `TabManager`; tab strip in horizontal and vertical layouts |
| Workspaces | No first-class workspaces (profiles, windows, and tab groups are the closest equivalent) | **Built-in**: create, rename, delete (refuses deleting the last), switch per-workspace active tab, move tabs between workspaces, fallback workspace on delete |
| Split view | Not a standard desktop Chrome feature (side-by-side windows / tab groups instead) | **Built-in model**: `enable_split(primary, secondary, ratio)` validates distinct tabs in the same workspace, clamps ratio to `[0.2, 0.8]`, clears split on tab close/workspace switch/delete; GUI rendering is partial |
| Pinned tabs | Built-in | Built-in (`toggle_pin`), pinned tabs exempt from auto-suspend |
| Mute / audible state | Built-in (tab audio indicator, site mute) | Built-in (`toggle_mute`, `set_audible`); audible tabs exempt from auto-suspend |
| Duplicate tab | Built-in | Built-in (`duplicate_tab` copies URL, title, history, pin/mute state; copy is not audible) |
| Reopen closed tab (`Ctrl+Shift+T`) | Unlimited-ish session history | Bounded stack of the last **50** non-incognito closed tabs (`MAX_CLOSED_TAB_HISTORY`), preserving original tab index and workspace |
| Tab groups | Built-in with colors, names, collapse, saving | Not implemented (workspaces are the alternative) |
| Tab search / recent tabs | Built-in tab search and session restore | Session restore of saved tabs/workspaces/pinned/active state; command palette searches tabs/workspaces; no dedicated tab-search UI |
| Tab lifecycle states | Active, hidden, discarded/frozen | `Active`, `Background`, `Suspended { suspended_at }` |
| Incognito tabs | Separate profile window; closed tabs not restoreable | Incognito tabs flagged, excluded from closed-tab undo stack and session save |
| Keyboard shortcuts | Full Chrome shortcut set | Shell implements `Ctrl+K` palette, `Ctrl+L` omnibox, `Ctrl+T` new tab, `Ctrl+Shift+T` reopen |

### Analysis

**Where Rustomium wins conceptually.** Workspaces and split view are native
first-class concepts in the Rust core rather than bolted on with windows or
profiles. For power users who live in many contexts (Work / Research / Personal),
workspaces with per-workspace active tabs, colored icons, and one-command
switching are a real workflow upgrade. Split view enforces sensible invariants
(two distinct tabs in one workspace, clamped divider ratio, automatic cleanup
when a tab closes or leaves the workspace). The closed-tab stack is deliberately
bounded and explicitly excludes incognito tabs — a nice privacy detail.

**Where Chrome wins.** Chrome's tab implementation is battle-tested at extreme
scale: tab groups, collapsed groups, drag-and-drop across windows, tab search,
session restore across crashes, per-site memory indicators, tab freezing, and
accessibility behavior. Rustomium's UI shell renders tabs and workspace
switchers and exposes pin/mute/suspend/bookmark IPC, but the shell does not yet
render the split-view panes or full drag-and-drop tab reordering.

**Verdict:** **Rustomium** has the better tab/workspace **data model and
built-in concepts**; **Chrome** wins on tab UX maturity, groups, and session
restore robustness.

---

## 4. RAM Usage & Auto-Hibernation

### Side-by-side

| Dimension | Google Chrome | Rustomium (`rustomium-tabs`, `rustomium-app`) |
| --- | --- | --- |
| Memory-reduction mechanism | **Memory Saver** discards inactive tabs; tab freezing; site isolation keeps processes separate | **Smart RAM Auto-Suspender**: `suspend_idle_tabs(now_ts, idle_threshold_secs)` moves idle tabs to `Suspended { suspended_at }` |
| Default trigger | Memory Saver enabled with configurable modes (e.g., Balanced / Advanced/aggressive) depending on Chrome version | `auto_suspend_minutes = 15` by default; set to `0` to disable (`BrowserSettings::default`) |
| Exemptions | User can add always-on/never-discard sites; active tab and audio/important activity usually protected | Active tab, tabs in active split view, pinned tabs, audible tabs, and already-suspended tabs are **always** exempt |
| Per-tab memory estimate | Real process memory reported in Task Manager / Memory Saver UI | `ESTIMATED_SAVED_MB_PER_TAB = 80`; `ram_savings_summary()` returns `(active_count, suspended_count, estimated_saved_mb)` and the UI shows a RAM badge |
| User controls | Memory Saver modes, never-suspend site list, memory usage indicators, Task Manager | Settings timeout (minutes), manual per-tab suspend IPC (`SuspendTab`), resume on activate/navigation, badge in shell |
| Incognito interaction | Incognito windows have their own memory behavior | Incognito tabs use the same lifecycle; session is in-memory; closed incognito tabs never enter undo stack |
| Multi-process overhead | Higher baseline per renderer process, offset by site isolation security | Lower Rust core overhead; actual content memory depends on platform WebView and how many content views are live |
| Measurement honesty | Measured RSS/private memory per process | Estimate only (`80 MB × suspended count`), not a live RSS measurement |

### Analysis

**Rustomium's design.** The auto-suspender is a pure, deterministic state
transition in `TabManager`: given `now_ts` and a threshold, it scans tabs and
suspends those idle long enough while skipping the active tab, split panes,
pinned, audible, and already-suspended tabs. This logic is unit-tested and easy
to reason about. The default 15-minute timeout is sane, and the explicit
exemption rules avoid the classic failure mode of hibernating a tab that is
playing audio, pinned as a dashboard, or currently side-by-side. The UI exposes
a RAM badge and a manual suspend command, and `AppController::run_idle_suspension`
derives the threshold from `BrowserSettings`.

**Where Chrome is more capable.** Chrome's Memory Saver is backed by real
process memory accounting and can discard actual renderer processes; its Task
Manager shows measured memory per tab/extension/GPU process. Rustomium's "80 MB
saved per tab" is a constant heuristic used for summaries and the UI badge — it
is not measured from the OS, and the actual savings depend on what the platform
WebView frees when its content view is torn down. Also, Chrome's Memory Saver
accommodates page state restoration and site exceptions configured from a rich
settings UI; Rustomium currently persists settings as data but has no full
settings editor in the shell.

**Trade-offs.** Suspending a tab means discarding live page state; resuming
reloads it. Rustomium's exclusions (active, split, pinned, audible) reduce
surprises, and `auto_suspend_minutes = 0` gives an escape hatch. Chrome's
discarding similarly trades instant resume for lower memory, but with more
mature heuristics (form state, audio capture, WebRTC, downloads) learned from
years of production data.

**Verdict:** **Rough tie with different strengths.** Chrome measures real memory
and has a richer product surface; Rustomium has cleaner default exemptions and a
lightweight Rust implementation, but its savings number is an estimate and
memory heuristics will need real-world tuning.

---

## 5. Privacy, Ad/Tracker Blocking & HTTPS Upgrade

### Side-by-side

| Dimension | Google Chrome | Rustomium (`rustomium-shield`, `rustomium-net`) |
| --- | --- | --- |
| Built-in ad/tracker blocker | **No** default content blocker; users rely on extensions (MV3 limits some blocking capabilities) | **Yes, on by default** (`shield_enabled = true`) |
| Engine design | N/A (extension engines like uBlock Origin are separate) | **Regex-free Rust engine** (`ShieldEngine`): domain rules stored in `HashSet`s and matched one hash lookup per host label |
| Default rules | N/A | 37 curated domain anchor rules (`||doubleclick.net^`, analytics/tag managers, ad networks, telemetry) + 7 path substring rules (`/analytics.js`, `/gtag/js`, `/pixel.gif`, `/adsbygoogle.js`, `/pagead/`, `/tr?`, `/tr/`) |
| Supported rule syntax | N/A | EasyList-style `||domain^`, hosts-file domains/`0.0.0.0 domain`, plain domains (match subdomains), `@@` exceptions, path substrings; rule lists can be loaded from text |
| Unsupported rule syntax | N/A | No full EasyList parser (no cosmetic/element hiding rules, no `$` options, no wildcards/regex, no dynamic scriptlet injection) |
| Per-site allowlist | Via extension | `add_site_allowlist` / `remove_site_allowlist`; matched on page host and subdomains |
| Tracking parameter stripping | Not built-in | Strips `utm_*` prefix plus 13 default params (`fbclid`, `gclid`, `dclid`, `msclkid`, `mc_cid`, `mc_eid`, `igshid`, `yclid`, etc.), preserving raw encoding, order, and fragments |
| HTTPS upgrade | Optional HTTPS-First / HTTPS-Only mode | **On by default** (`https_only = true`); upgrades `http://` to `https://`, preserves URL shape/fragment, **exempts local hosts** (`localhost`, `127.0.0.1`, `::1`, `.local`, `.internal`) |
| Stats | Safe Browsing telemetry/settings; no built-in per-site block counter | Aggregate `ShieldStats` (blocked, upgraded, stripped) + per-site blocked map; surfaced in UI shield badge |
| Network integration | Built into Chromium network stack | `rustomium-net` async `reqwest` client (rustls TLS) with shared `Arc<Mutex<ShieldEngine>>`; every request checked before fetch; streaming `DownloadManager` |
| Safe Browsing / phishing | Google Safe Browsing, Enhanced Protection | Not implemented in `0.1.0` |
| Fingerprint / cookie hardening | Privacy Sandbox, third-party cookie controls (version-dependent), site data controls | Not implemented beyond shield/allowlist |
| Telemetry | Chrome sends usage/crash metrics depending on settings and region | No telemetry client exists in the codebase; all core logic is local |

### Analysis

**Rustomium's privacy stance is its clearest product differentiator.** The shield
is compiled into the browser, enabled by default, and evaluates requests in
microseconds-level Rust without regex backtracking. Because domain anchors live
in hash sets and matching walks parent domain labels, worst-case behavior is
predictable and there is no ReDoS class. Exceptions (`@@`), per-site allowlists,
tracking-parameter stripping, and HTTPS upgrading are all tested behaviors, and
local-network hosts are deliberately not upgraded so `http://localhost:3000` and
router admin pages keep working.

**Where Rustomium's shield is limited.** It is a curated, lightweight blocker,
not a full EasyList/uBlock Origin replacement. There are 44 built-in rules (37
domain + 7 path), no cosmetic filtering (so page whitespace/ads placed inline may
remain), no scriptlet injections, no `$third-party`/`$script` options, and no
automatic filter-list subscription/update service. Users need to bring their own
lists via `load_rule_list`/`load_from_dir` for broader coverage. Advanced privacy
features like Safe Browsing, cookie partitioning UI, fingerprint protection, and
per-site permission controls are not present in `0.1.0`. Because the GUI renders
content through the platform WebView, request interception for every subresource
also depends on the integration layer, not only on `rustomium-net`'s own fetches.

**Where Chrome is limited.** Chrome ships no built-in content blocker; users must
install extensions, and Manifest V3's declarative rules model constrains some
blocking techniques. Chrome's Safe Browsing and sandboxing are excellent for
malware/phishing, but advertising and cross-site tracking protection is not on by
default in the same way Rustomium's shield is.

**Verdict:** **Rustomium** wins out-of-the-box privacy, HTTPS upgrading, and
transparent local logic. **Chrome + best-in-class privacy extensions** can match
or exceed raw blocking coverage, and Chrome offers Safe Browsing and a mature
permissions model that Rustomium lacks.

---

## 6. UI & Chrome UX Parity (Tabs, Omnibox, Bookmarks Bar, `Ctrl+F`, Zoom, DevTools, New Tab Page)

### Side-by-side

| UX Surface | Google Chrome | Rustomium `0.1.0` | Status |
| --- | --- | --- | --- |
| **Tabs** | Horizontal top strip, tab groups, tab search, drag/reorder, pin, mute, audio indicator, close/reopen | Horizontal and vertical strips in self-contained HTML/CSS/JS shell; pin, mute, suspend, reopen closed; workspaces; accessible `role="tablist"`/`aria-selected`/focus-visible | **Built-in (core) / Partial (advanced UX)** |
| **Omnibox** | Rich autocomplete (history, bookmarks, searches, suggestions, site actions, keywords, Lens), search-engine management | `OmniboxResolver`: explicit URLs, bare hosts/IPs/localhost, search fallback; Google, DuckDuckGo, Kagi, Custom engines; percent-encoded queries; suggestions from open tabs/history/bookmarks with source labels | **Built-in (basic) / Partial (rich suggestions)** |
| **Bookmarks Bar** | Dedicated always-visible bookmarks bar (toggleable), folders, manager, import/export | Bookmarks **side panel** + `toggle_bookmark` IPC + SQLite add/remove/list/search + JSON export/import; no persistent bookmarks-bar strip in the shell | **Partial** |
| **`Ctrl+F` find-in-page** | Full find bar: match count, next/prev, highlight all, whole-word/case options | Not implemented in `shell.html` or IPC; no find-in-page API wired to WebView | **Roadmap** |
| **Zoom** | Per-origin zoom levels, `Ctrl+Plus/Minus/0`, fullscreen | Not implemented; no zoom IPC/host controls yet | **Roadmap** |
| **DevTools** | F12 DevTools UI, console, elements, network, sources, performance, memory, application, device emulation | CDP dispatcher subset and headless `--cdp-eval`; no F12 DevTools UI and no WebView inspector toggle in the native shell | **Partial (protocol) / Roadmap (UI)** |
| **New Tab Page** | Customizable NTP: Google search, shortcuts, cards, background, themes | `home_url` defaults to `rustomium://newtab`; shell shows a minimal page area/tip; no customizable NTP with shortcuts/cards | **Partial (placeholder)** |
| **Themes & layout** | Light/dark/system themes, Chrome Web Store themes, tab strip customization | Light/Dark/System via `ThemeMode`; CSS variables; horizontal/vertical layout; `prefers-reduced-motion` support | **Built-in (basic)** |
| **Back/forward/reload** | Built-in with long-press history, offline dino | Built-in shell buttons + IPC `GoBack`/`GoForward`/`Reload`; per-tab back/forward stacks | **Built-in** |
| **Side panels** | Bookmarks, Reading list, History, Customize Chrome, side panel extensions | Bookmarks, History, Downloads, Extensions, Settings, AI panels in shell with backdrop and ARIA | **Built-in (basic)** |
| **Downloads** | Download shelf/panel, pause/resume, open folder, safe browsing warnings | `rustomium-net::DownloadManager` streaming progress/cancel/complete/fail; SQLite records; Downloads panel; no pause/resume yet | **Built-in (core) / Partial (UI)** |
| **Address-bar security indicators** | HTTPS lock/tune, certificate viewer, site controls, permission prompts | Shield/RAM badges and HTTPS upgrade logic; no certificate/site-permission UI | **Partial** |

### Analysis

**Tabs and Omnibox are real, not mockups.** The shell is a self-contained HTML
document with no external CDN, `fetch`, or WebSocket references (enforced by
tests). It defines typed JSON IPC commands, injects state with safe escaping,
renders horizontal/vertical tabs, workspace switchers, suggestions with source
badges, and side panels. The Omnibox resolver handles the tricky classification
of explicit schemes, bare domains, `localhost`, IPv4/IPv6 literals, and search
queries, and supports custom search engines. That is solid Chrome-adjacent core
UX.

**The gaps are the everyday power features.** Chrome users expect `Ctrl+F` to
find text on any page, `Ctrl+Plus/Minus` to zoom, a bookmarks bar under the
toolbar, F12 DevTools, and a rich New Tab Page. None of those are wired in
Rustomium `0.1.0`. The bookmarks experience is a side panel with JSON
import/export rather than a full bookmark manager or bar. The "new tab page" is
a `rustomium://newtab` URL placeholder shown by the shell, not an actual
customizable page in a tab WebView. The shell also renders a single-page chrome
layout; rendering actual tab contents in separate WebViews is the next GUI
milestone.

**Where Rustomium already improves on Chrome.** Workspaces, vertical tabs, an
integrated privacy badge, an interactive RAM badge showing suspended tabs and
estimated savings, and an accessibility-conscious shell with `role` and `aria-*`
attributes are nice modern touches that Chrome either lacks or handles through
extensions/flags.

**Verdict:** **Chrome** wins on day-to-day UX parity by a wide margin. Rustomium
has a clean, tested shell foundation and better built-in workspace/panel
ergonomics, but must ship find-in-page, zoom, bookmarks bar, DevTools UI, NTP,
and full content-view wiring before it feels like a daily-driver Chrome
replacement.

---

## 7. Productivity & Power User Tools (`Ctrl+K` Command Palette, Reader Mode)

### Side-by-side

| Tool | Google Chrome | Rustomium |
| --- | --- | --- |
| `Ctrl+K` command palette | No built-in desktop command palette; `Ctrl+K` historically jumps to search/omnibox in some contexts | **Built-in**: `Ctrl+K` opens modal command palette; searches tabs, workspaces, and commands (`palette`, `palette-list`, arrow-key navigation, Enter to run, Esc to close) |
| Palette commands | N/A | Toggle Rustomium Shield, switch horizontal/vertical tabs, open AI sidebar, bookmarks, history, downloads, extensions, settings, new tab, reopen closed tab, jump to tabs/workspaces |
| Omnibox keyboard focus | `Ctrl+L` / `Alt+D` | `Ctrl+L` implemented; Escape closes suggestions; Arrow Up/Down navigates suggestions; Enter navigates |
| New tab / reopen closed | `Ctrl+T`, `Ctrl+Shift+T` | `Ctrl+T`, `Ctrl+Shift+T` implemented |
| Reader Mode | Desktop Chrome has Reading List and experimental Reading Mode; full distraction-free reader is not a universal desktop default | Not implemented in `0.1.0`; no reader extraction or typography settings | 
| Tab search | Built-in `Ctrl+Shift+A`-style search via tab strip dropdown | Command palette searches tabs/workspaces (not a dedicated tab-search overlay) |
| Session restore | Restores windows/tabs after crash/restart | Persists and restores non-incognito tabs with URL, title, workspace, pinned, and active flags in SQLite |
| Downloads manager | Built-in with pause/resume, open folder, search | `DownloadManager` + SQLite + Downloads panel; streaming download core in `rustomium-net`; no pause/resume UI |
| History/bookmarks search | Full history page with filters, bookmark manager | SQLite search/recent/delete/clear for history; bookmark list/search/folders; exposed via panels |
| Extensions/settings panels | Full `chrome://extensions`, `chrome://settings`, flags (`chrome://flags`) | Side panels for Extensions (userscript/CSS engine info) and Settings (shortcut reference/theme info); no full settings editor or flags page |
| Keyboard shortcut customization | `chrome://extensions/shortcuts` and system shortcuts | No shortcut customization UI in `0.1.0` |

### Analysis

**Rustomium's standout feature is the `Ctrl+K` command palette.** Instead of
burying actions in menus or `chrome://` pages, Rustomium puts tabs, workspaces,
and commands behind one keyboard-driven modal with fuzzy search, grouped
results, and keyboard navigation. For keyboard-centric users this is closer to
VS Code/Arc/Raycast than to Chrome, and the entire palette is test-covered in
`rustomium-ui`. The shortcut set (`Ctrl+K`, `Ctrl+L`, `Ctrl+T`, `Ctrl+Shift+T`)
is coherent and documented in the settings panel.

**Reader Mode and deep productivity remain missing.** There is no article
extraction, no reading list, no text-to-speech, no translate-integrated page
mode (translate exists only as an AI prompt), no per-site zoom memory, and no
full settings UI for changing search engine, AI provider, or suspension timeout
from the shell (settings are typed/serialized in `BrowserSettings` and used by
the controller; the shell settings panel currently shows shortcuts/theme
information rather than editable form controls). Chrome's Reading List and
experimental/Android reading features are more mature, and Chrome's history,
bookmark manager, downloads, and settings surfaces are vastly more complete.

**Verdict:** **Rustomium** wins on the command palette concept and keyboard-first
flow; **Chrome** wins on breadth of built-in productivity tools and polish.
Reader mode is a clear roadmap gap for Rustomium.

---

## 8. Extensions & Userscripts

### Side-by-side

| Dimension | Google Chrome | Rustomium (`rustomium-extensions`) |
| --- | --- | --- |
| Extension platform | Chrome Web Store; Manifest V3 with `chrome.*` APIs, service workers, content scripts, declarativeNetRequest, side panels, native messaging | **No CRX/Web Store support in `0.1.0`** (explicit non-goal in the design spec) |
| Userscripts | Not native (requires Tampermonkey/Violentmonkey extensions) | **Native**: parses `// ==UserScript==` metadata (`@name`, `@match`, `@exclude`, `@run-at`, etc.), extracts JS |
| Userscript matching | N/A | `MatchPattern` parser and matcher for `<all_urls>`, scheme/host/wildcard patterns; `@exclude` honored; `@run-at` phases: DocumentStart, DocumentEnd, DocumentIdle |
| Injection | Content scripts isolated world + page world options | `ExtensionRegistry::injections_for_url` bundles matching CSS and JS per phase; `build_injection_bundle` wraps JS in IIFEs; GUI `navigation_handler` evaluates the bundle on navigation |
| Custom CSS/JS | Extensions (`chrome.scripting` / content scripts) | First-class `install_custom_css` with per-site matching and CSS/JS source stored in registry |
| Registry management | `chrome://extensions`, enable/disable/remove, update checks, permissions | `ExtensionRegistry`: install userscript/CSS, enable/disable, remove, list/get, `load_from_dir`; in-memory registry (no persistent extension store yet) |
| Extension UI | Popups, options pages, action badges, context menus | No extension UI surfaces/popups |
| Network-level extension rules | declarativeNetRequest, webRequest (MV3-limited) | Shield engine handles blocking internally; extensions cannot register network rules yet |
| Distribution | Chrome Web Store with signing/review | Local userscript/CSS files loaded from directory or API; no marketplace or update channel |
| Sandboxing | Extension processes/isolated worlds, permission model | Injected directly into page via WebView `evaluate_script`; no isolated-world boundary or permission prompt in `0.1.0` |

### Analysis

**Rustomium's userscript engine is well-designed and genuinely useful.** Many
people install Tampermonkey just to run a handful of userscripts (site tweaks,
dark-mode patches, keyboard shortcuts, custom CSS). Rustomium builds that in
natively: a real metadata parser, glob matching, exclude rules, run-at phases,
and an injection bundle, all tested in the workspace. Combined with custom CSS,
this covers a large slice of personal browser customization without the overhead
or trust model of full extensions. The design spec explicitly defers full CRX
support, and the extension registry is structured to grow (enable/disable/remove
/load from directory).

**But this is not a Chrome extension replacement.** Chrome Web Store extensions
can add password managers, ad blockers, dev tools, Vue/React devtools, corporate
SSO helpers, translation tools, and deep browser integrations via privileged
APIs and service workers. Rustomium has no `chrome.*` API compatibility layer, no
Manifest V3 runtime, no extension popups/options UI, no declarative network
rules, no extension signing/store, and no isolated-world or permission sandbox
for injected scripts. Userscripts currently execute in the page context through
the WebView, so a malicious script is as powerful as any injected page script;
users must only load scripts they trust. Also, the registry is not yet persisted
to SQLite, so extensions are not restored across restarts in `0.1.0`.

**Verdict:** **Chrome** wins decisively for the extension ecosystem. **Rustomium**
wins for built-in, lightweight userscripts/custom CSS and has a credible
long-term path to a safer extension model. Treat Rustomium's current userscript
support as a power-user feature, not a Chrome Web Store substitute.

---

## 9. Built-in AI Sidebar (Local Ollama + Cloud OpenAI-compatible)

### Side-by-side

| Dimension | Google Chrome | Rustomium (`rustomium-ai`, `rustomium-ui`, `rustomium-core`) |
| --- | --- | --- |
| AI integration | Gemini in Chrome: "Help me write", summarize, tab compare, Lens, Gemini chat/side panel (availability varies by region/account/workspace; cloud-based) | **Provider-agnostic AI sidebar backend**: local **Ollama** (`/api/chat`) or any **OpenAI-compatible** `/v1/chat/completions` endpoint |
| Local / offline model | No (cloud Gemini) | **Yes**: defaults to `http://127.0.0.1:11434` model `llama3.2`; works fully offline with local Ollama |
| Cloud provider flexibility | Gemini only | Any OpenAI-compatible API (OpenAI, local vLLM/LM Studio gateways, etc.), configurable endpoint + model + API-key env var |
| Credential handling | Google account sign-in handled by Chrome/Google | An `api_key_env` setting names an environment variable; `AiClient::with_api_key` allows explicit override; no API key stored in SQLite schema |
| Core actions | Summarize, rewrite, compare tabs, ask Gemini, Lens | `summarize_page`, `extract_key_points`, `translate_page(target_lang)`, `chat_with_page(page, history, question)`; prompt builders in `rustomium-ai::prompt` |
| Page context handling | Extracts page content with Chrome's internal pipeline | `PageContext` + UTF-8-safe `truncate_context` (default max **8,000 characters**, appends `…`, never splits a multi-byte char), preserves chat history in chat prompts |
| Response streaming | Streaming UI | Non-streaming (`stream: false`) request/response with token usage parsing when provider reports it |
| UI | Gemini side panel with polished streaming, suggestions, images | Side panel in shell with actions: Summarize, Key points, Translate, Chat with page, text input; emits `AiPrompt` IPC |
| End-to-end wiring | Production | **Partial**: `AiClient` is complete and tested (including mock HTTP server tests); `UiCommand::AiPrompt` currently opens the AI panel and logs the action rather than invoking the async AI client and pushing a response; page-text extraction from the live WebView is not wired yet |
| Privacy | Sends page context to Google's cloud depending on feature use | Local Ollama path keeps page text on-device; cloud path sends only truncated excerpt (up to 8k chars) to the configured endpoint; no telemetry |

### Analysis

**Rustomium's AI design is privacy-first and hackable.** Instead of tying the
sidebar to one vendor, it models providers as a tagged enum
(`AiProviderConfig::Ollama { endpoint, model }` or
`OpenAiCompatible { endpoint, model, api_key_env }`). Creating a client, building
prompts, truncating page context safely, parsing Ollama and OpenAI-compatible
responses, and surfacing errors (`EmptyPrompt`, `MissingApiKey`, `Http`,
`ProviderError`, `InvalidResponse`) are implemented and unit/integration tested.
For privacy-sensitive users, pointing the sidebar at local Ollama is a genuine
advantage over Chrome's cloud Gemini integration, and using environment variables
for keys avoids persisting secrets in the profile database.

**Where Chrome wins today.** Chrome's Gemini features are shipped, streaming,
and tightly integrated with page understanding, browser features, tabs, and
Google services, with polished UI and no setup. Rustomium's `0.1.0` has the AI
backend and the sidebar UI shell, but the controller's `AiPrompt` handler is
still a stub: it opens the panel and logs, without running the async provider
call or extracting the active page's text from the WebView, and responses are
non-streaming. Ollama and OpenAI-compatible requests also require the user to
configure endpoint/model (defaults exist for Ollama) and, for cloud, export the
API key environment variable; there is no settings form for this yet.

**Verdict:** **Rustomium** wins on architecture, local-first privacy, and vendor
neutrality; **Chrome** wins on shipped integration and UX. Wiring `AiPrompt` to
`AiClient` + page text extraction and adding streaming are the obvious next
steps to close the gap.

---

## 10. Storage, Profiles, Incognito & Passwords/Autofill

### Side-by-side

| Dimension | Google Chrome | Rustomium (`rustomium-storage`, `rustomium-core`, `rustomium-app`) |
| --- | --- | --- |
| Storage engine | SQLite + LevelDB/other stores across profile directory; complex schema with sync metadata | **Bundled SQLite** (`rusqlite` with `bundled` feature), WAL mode, foreign keys, 5-second busy timeout, versioned migrations via `PRAGMA user_version` |
| Tables | History, bookmarks, cookies, passwords, autofill, sessions, extensions, etc. | `history` (unique URL, visit count, last visited, indexes), `bookmarks` (title, url, folder, created_at), `downloads` (progress/status), `session_tabs` (position, url, title, workspace, pinned, active) |
| History | Full history page, search, filtering by date/device, sync | `record_visit` (upsert + visit count), `search_history`, `recent_history(limit)`, `delete_history_url`, `clear_history` |
| Bookmarks | Bookmark manager, folders, bookmarks bar, sync, import/export HTML | Add/remove/list by folder/search, JSON export/import (import replaces existing and rejects malformed input); no HTML/Chrome import |
| Sessions | Crash restore, multiple windows, recently closed, tab groups saved | `save_session`/`load_session`/`clear_session` for non-incognito tabs with workspace/pinned/active; restored on startup; incognito never saved |
| Profiles | Named profiles, per-profile settings, guest mode, profile picker UI, sync per profile | Named profiles: `--profile <name>`; directory under `dirs::data_local_dir()/rustomium/profiles/<sanitized-name>/profile.sqlite3`; each profile gets its own SQLite DB and settings config |
| Incognito | Separate incognito window, isolated cookies/cache, no history, extensions disabled by default, window close clears | **True in-memory SQLite** (`Connection::open_in_memory`) when `--incognito`; `ProfileConfig::incognito()`; tabs flagged incognito, excluded from closed-tab stack and session persistence; zero disk writes by the store |
| Cookies & site data | Full cookie jar, site data controls, clear browsing data UI, third-party cookie policies | Not implemented; no cookie/site-data management layer |
| **Passwords** | Google Password Manager, built-in password generator, breach alerts, biometric/OS keychain integration, export | **Not implemented** (no credential schema, no password manager, no Autofill) |
| **Autofill** | Addresses, payment methods, identity cards, passwords, OTP, sync | **Not implemented** |
| **Passkeys / WebAuthn** | Built-in passkey manager synced via Google Password Manager | Not implemented |
| **Sync** | Chrome Sync (bookmarks, history, passwords, tabs, settings, extensions) via Google account | No sync; all data local to the profile directory |
| Backup/portability | Google Takeout, HTML bookmark export, profile folder | Bookmarks JSON export/import; SQLite file is portable but schema is Rustomium-specific; no cloud backup |

### Analysis

**Rustomium's storage core is clean and privacy-conscious.** Bundling SQLite
means no system SQLite dependency and consistent behavior across platforms.
Migrations are versioned and transactional (`PRAGMA user_version`), WAL improves
concurrency, and the schema covers the essentials: history, bookmarks, downloads,
and session tabs. Incognito is implemented correctly at the storage boundary:
the controller opens an in-memory SQLite database and skips session writes, so
incognito data cannot leak to disk through normal storage paths. The profile
model isolates each named profile into its own directory and database, and the
bookmark JSON import validates input and reports errors rather than corrupting
state.

**The big gap: credentials and autofill.** Modern Chrome is as much an identity
and password manager as a browser. Rustomium has no password vault, no autofill
for addresses/payments, no passkey/WebAuthn support, no cookie jar/site-data
management UI, and no sync. Those are hard, security-critical features (keychain
integration, encryption at rest, autofill heuristics, phishing protections) and
correctly were not rushed into `0.1.0`. Also, profile settings are modeled in
`BrowserSettings`, but there is no full settings persistence file/UI yet beyond
the profile database and defaults; profile management in the shell is basic.
Chrome's storage is also far more mature in schema evolution, corruption
recovery, and cross-device sync.

**Where Rustomium is arguably better.** No mandatory account, no cloud sync
unless the user builds it, transparent local SQLite files, and a true ephemeral
Incognito database at the storage layer. `--export-bookmarks` and JSON import
make bookmark data portable.

**Verdict:** **Chrome** wins by a wide margin on storage-adjacent product
features, especially passwords, autofill, passkeys, cookies/site data, and sync.
**Rustomium** has a solid, safe, local-first persistence foundation and a
correct Incognito design, but it is a privacy-first browser without an identity
manager — not yet a full Chrome replacement for login-heavy workflows.

---

## 11. Automation & DevTools Protocol (CDP)

### Side-by-side

| Dimension | Google Chrome | Rustomium (`rustomium-cdp`, `rustomium-app`) |
| --- | --- | --- |
| Protocol | Full Chrome DevTools Protocol across dozens of domains and hundreds of methods; WebSocket endpoint (`--remote-debugging-port`) and pipe | **Typed JSON-RPC subset** with `CdpDispatcher<B: CdpBackend>`; strict request/response/error types (`CdpRequest`, `CdpResponse`, `CdpEvent`, JSON-RPC error codes) |
| Supported domains | Browser, Target, Page, Runtime, DOM, Network, Emulation, Input, Debugger, Profiler, HeapProfiler, CSS, Log, Storage, Fetch, WebAudio, WebAuthn, LayerTree, etc. | `Browser.getVersion`, `Target.getTargets`, `Page.enable`, `Page.navigate`, `Runtime.enable`, `Runtime.evaluate`, `DOM.enable`, `DOM.getDocument`, `Network.enable`, `Network.disable` |
| Events | Rich event stream over WebSocket | Domain enable/disable state + queued `CdpEvent`s (e.g., `Page.frameNavigated`); `queued_events`/`drain_events` on dispatcher |
| Transport | WebSocket server, pipe, headless shell (`--headless`), `--remote-debugging-port` | In-process JSON string dispatch (`handle_json`) and CLI single-shot `--cdp-eval '<json>'` |
| Headless automation | Headless Chrome + CDP widely supported by Puppeteer, Playwright, Selenium, ChromeDriver | `rustomium --headless [URL]` prints JSON state/navigation summary; `--check-shield`, `--dump-shell`, `--export-bookmarks`; not a full headless browser runtime driving page content yet |
| Backend abstraction | N/A (internal implementation) | `CdpBackend` trait implemented for `AppController`; `MockCdpBackend` in `rustomium-cdp::domains` makes protocol behavior unit-testable without a browser |
| Error handling | Spec-defined JSON-RPC errors | `PARSE_ERROR`, `METHOD_NOT_FOUND`, invalid params, `CdpResponse::ok/err`, serialize-failure fallback to internal error |
| Automation ecosystem | Puppeteer/Playwright, Selenium, ChromeDriver, DevTools frontend, Lighthouse, browser-use frameworks | No WebSocket server, no Playwright/Puppeteer compatibility, no CDP domains for input/emulation/debugging yet |
| DevTools UI | Full F12 DevTools | No F12 UI; protocol bridge is usable from CLI/tests and future tooling |

### Analysis

**Rustomium builds CDP the right way for a young project.** Defining typed
protocol structs, a `CdpBackend` trait, a dispatcher with proper domain
enable/disable semantics, event queueing, and a mock backend gives a solid,
testable foundation. It already supports the core automation loop: discover
targets/tabs, navigate, evaluate JavaScript expressions, fetch a DOM summary,
toggle network domain, and observe navigation events. The `--cdp-eval` CLI flag
lets scripts and tests send a single JSON-RPC request to the live controller,
and `MockCdpBackend` records navigated URLs and evaluated expressions for
deterministic tests. This is enough to support differential testing and basic
internal automation.

**But it is a small subset, not Chrome CDP.** Chrome exposes hundreds of methods
over a WebSocket, supports browser-level and target-level sessions, input
synthesis (clicks, keys, drag), emulation, screenshots/PDF, network interception
and request bodies, performance traces, heap snapshots, and debugging. Tools
like Playwright and Puppeteer assume that full protocol. Rustomium has no
WebSocket CDP server yet, no input/emulation/screenshot domains, no page content
WebView driving in headless mode, and no DevTools frontend. It also has no
browser extension debugging or network request interception hooks beyond the
shield pre-flight in `rustomium-net`.

**Verdict:** **Chrome** wins overwhelmingly for automation and DevTools.
**Rustomium** has an elegant, well-tested CDP bridge foundation with a clean
extension path; it is suitable for Rustomium's own CLI/automation today, not yet
for Playwright/Puppeteer ecosystems.

---

## 12. Cross-Platform Distribution & Open Source Licensing

### Side-by-side

| Dimension | Google Chrome | Rustomium |
| --- | --- | --- |
| License | Proprietary freeware. Chromium (the open-source base) is BSD-style; Google Chrome binary and Google services are closed source with additional terms | **Open source under `MIT OR Apache-2.0`** (dual license; workspace `license = "MIT OR Apache-2.0"`); full `LICENSE-MIT` and `LICENSE-APACHE` texts in repo root |
| Source availability | Chromium source open; Chrome branding, telemetry, Sync, Gemini, Widevine, and Google integrations are not in Chromium | All 10 workspace crates, UI shell, CI, and release workflows are in the public repository |
| Linux distribution | Official `.deb` and `.rpm` for x86_64/ARM64 depending on channel; Google repository with auto-updates | GitHub Release **`.tar.gz`** for `x86_64-unknown-linux-gnu` and **`.deb`** package assembled with `dpkg-deb` including `rustomium.desktop`, icon, `Exec=rustomium %U`, MIME handlers, and WebKitGTK/GTK dependencies |
| Windows distribution | Signed `.exe` installer, enterprise MSI, auto-update, ARM64 builds | GitHub Release **`.zip`** for `x86_64-pc-windows-msvc` containing `rustomium.exe` (GUI feature enabled); requires WebView2 runtime |
| macOS distribution | Signed and notarized `.dmg`/`.pkg` for Intel and Apple Silicon, auto-update | GitHub Release **`.tar.gz`** for `x86_64-apple-darwin` and `aarch64-apple-darwin` (Apple Silicon); binaries are built in CI but **not yet code-signed/notarized** |
| Architecture coverage | x86_64 and ARM64 across major OSes; Linux ARM64, Windows ARM64, macOS universal | Linux x86_64, Windows x86_64, macOS x86_64, macOS aarch64 (no Linux ARM64/Windows ARM64/32-bit) |
| Release automation | Internal Google release/update infrastructure, staged rollout channels (Canary/Dev/Beta/Stable), Omaha update server | `.github/workflows/release.yml` triggered by `v*` tags or manual `workflow_dispatch` (optional `tag` input); resolves SemVer version, builds on native runners, packages artifacts, generates `SHA256SUMS.txt`, publishes with `softprops/action-gh-release@v2` with `contents: write` |
| Checksums / integrity | Signed binaries, update signing, package repository signatures | `SHA256SUMS.txt` generated with `sha256sum` and attached to each GitHub Release |
| Continuous integration | Internal CI at massive scale | `.github/workflows/ci.yml`: `lint-and-test` matrix (Ubuntu/Windows/macOS) running `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings`; `gui-build` matrix installing Linux WebKitGTK/GTK deps and running `cargo check -p rustomium-app --features gui`; `fmt` job running `cargo fmt --all -- --check` |
| Auto-update | Built in (background updates via Google Update) | **Not implemented**; users download new GitHub Releases manually |
| Enterprise management | Policies, MSI/PKG deployment, extension force-install, reporting | No enterprise policies, MSI/PKG, or managed deployment tooling |
| Package manager availability | APT/RPM repositories, Homebrew Cask, Chocolatey/winget (community) | Build from source (`cargo install --path crates/rustomium-app` or `cargo build`), GitHub Release archives and `.deb`; no published crates.io binaries/Flatpak/Snap/Homebrew/winget/AUR yet |
| Telemetry | Configurable usage/crash reporting to Google | None built in |
| Trademark / branding | Chrome name/logo are Google trademarks | Rustomium name/logo belong to the project; MIT/Apache cover code, not trademarks |

### Analysis

**Open source is Rustomium's structural advantage.** Every line of the browser
core, shell, tests, and release pipeline is inspectable and forkable under
permissive MIT/Apache-2.0 terms. Contributors can audit the shield engine, see
exactly what data leaves the machine (nothing by default, AI only when
configured), build their own binary, or embed core crates in other tools. The CI
matrix validates tests, Clippy with `-D warnings`, formatting, and GUI
compilation across the three major operating systems, which is a healthy open
source baseline.

**The release pipeline is real but early.** Tagging `vX.Y.Z` (or running the
workflow manually) builds `rustomium-app` with `--features gui` for all four
targets and publishes:

- `rustomium-vX.Y.Z-linux-x86_64.tar.gz`
- `rustomium-vX.Y.Z-linux-x86_64.deb` (with a `.desktop` entry and icon)
- `rustomium-vX.Y.Z-windows-x86_64.zip` (containing `rustomium.exe`)
- `rustomium-vX.Y.Z-macos-x86_64.tar.gz`
- `rustomium-vX.Y.Z-macos-aarch64.tar.gz`
- `SHA256SUMS.txt`

That is an impressive amount of shipping infrastructure for a 0.1 project. Still,
it is not comparable to Chrome's distribution machine: there is no code signing
or macOS notarization, no Windows Authenticode signing or MSI, no auto-updater,
no staged rollout channels, no RPM/Flatpak/Snap/AppImage/Homebrew/winget
packages, no ARM Linux or Windows ARM64 builds, no crash reporting, and no
enterprise policy/deployment support. Gatekeeper on macOS will warn on unsigned
downloads, and Windows SmartScreen may warn on unsigned executables until
signing is added.

**Licensing comparison.** Rustomium's dual MIT/Apache-2.0 license is maximally
permissive and business-friendly, with an explicit patent grant in Apache-2.0
and a simple attribution option in MIT. Chrome's binary is proprietary, and
while Chromium is open source under a BSD-style license, the full Chrome product
— branding, Google Sync, Gemini, telemetry, proprietary codecs/Widevine, and
Google account integrations — is not. Rustomium also has no Google account
requirement and no telemetry client in the codebase.

**Verdict:** **Rustomium** wins on open source licensing, auditability,
telemetry-free defaults, and a transparent cross-platform release pipeline.
**Chrome** wins on distribution polish, signing/notarization, auto-updates,
architecture coverage, enterprise deployment, and package-manager availability.

---

## Overall Scorecard

| Category | Winner | Margin |
| --- | --- | --- |
| 1. Core Architecture & Memory Safety | Rustomium (core safety) / Chrome (sandbox maturity) | Split |
| 2. Web Compatibility & Rendering Engine | **Chrome** | Large today |
| 3. Tab Management, Workspaces & Split View | **Rustomium** (concepts) / Chrome (maturity) | Split, Rustomium edge on features |
| 4. RAM Usage & Auto-Hibernation | **Tie** | Chrome measures real memory; Rustomium has cleaner default exemptions |
| 5. Privacy, Ad/Tracker Blocking & HTTPS Upgrade | **Rustomium** (out of box) / Tie with extensions | Medium |
| 6. UI & Chrome UX Parity | **Chrome** | Large (find/zoom/bookmarks bar/DevTools/NTP gaps) |
| 7. Productivity & Power User Tools | **Rustomium** (palette) / Chrome (breadth) | Split |
| 8. Extensions & Userscripts | **Chrome** | Very large (Web Store vs userscripts) |
| 9. Built-in AI Sidebar | **Rustomium** (design/local) / Chrome (shipped UX) | Split, Chrome today |
| 10. Storage, Profiles, Incognito & Passwords/Autofill | **Chrome** | Large until credentials/autofill exist |
| 11. Automation & DevTools Protocol (CDP) | **Chrome** | Very large |
| 12. Cross-Platform Distribution & Open Source Licensing | **Rustomium** (open source/licensing) / Chrome (distribution) | Split |

### Where Rustomium Genuinely Leads

1. **Safe Rust core with a hard `unsafe_code = "forbid"` guarantee** —
   auditable, small, and free of unsafe code across the browser intelligence
   crates.
2. **Privacy-first defaults** — built-in regex-free ad/tracker shield, tracking
   parameter stripping, HTTP→HTTPS upgrading with local-host exemptions, and no
   telemetry.
3. **Workspaces + split view + smart auto-suspension** as first-class native
   concepts, including exemption of active/split/pinned/audible tabs.
4. **Built-in userscripts and custom CSS** without a third-party extension.
5. **`Ctrl+K` command palette** and a modern keyboard-first shell.
6. **Vendor-neutral AI** supporting local Ollama and any OpenAI-compatible
   endpoint, with secrets sourced from environment variables.
7. **Open source (MIT OR Apache-2.0)** with transparent CI and cross-platform
   release automation including a `.deb` with desktop integration.

### Where Chrome Still Wins Decisively

1. **Rendering consistency, media/DRM, PWAs, hardware APIs, and accessibility**
   across all operating systems.
2. **Everyday UX parity:** `Ctrl+F`, zoom, bookmarks bar, F12 DevTools, rich
   New Tab Page, full settings, download pause/resume, tab groups.
3. **Full Chrome Web Store extension ecosystem** and Manifest V3 APIs.
4. **Passwords, autofill, passkeys, cookie/site-data controls, and cross-device
   sync.**
5. **Full CDP over WebSocket** and the Puppeteer/Playwright/Selenium automation
   ecosystem.
6. **Signed, notarized, auto-updated distribution** including enterprise MSI/PKG,
   ARM builds, and package manager channels.

### Highest-Impact Next Milestones (Roadmap Perspective)

If Rustomium wants to close the gap with Chrome without sacrificing its
principles, the comparison points to this priority order:

1. **Wire per-tab content WebViews in the native GUI** and connect navigation to
   real page loads (also enables page-text extraction for AI and reliable
   find-in-page/zoom).
2. **Ship the Chrome parity staples:** `Ctrl+F` find bar, zoom controls,
   bookmarks bar, F12/WebView DevTools, a real customizable New Tab Page.
3. **Persist extension registry and add a safe extension model** (permissions,
   isolated worlds, optional CRX-compatible subset) and a settings editor for
   engine/provider/timeout configuration.
4. **Complete the AI sidebar loop:** call `AiClient` from `AiPrompt`, extract
   page context, add streaming, and surface errors/model selection.
5. **Expand `rustomium-cdp`** with WebSocket transport,
   screenshots/input/emulation domains, and headless page automation.
6. **Add release hardening:** code signing/notarization, auto-update channel,
   more packages (RPM, AppImage, Flatpak, Homebrew, winget), and ARM Linux/Windows
   builds.
7. **Design credentials and autofill carefully** (OS keychain-backed encryption,
   passkeys/WebAuthn) as a dedicated security-reviewed milestone — do not
   bolt it onto the existing SQLite schema without a threat model.

---

## Repository References

| Topic | Source |
| --- | --- |
| Workspace crates, lints (`unsafe_code = "forbid"`), dependencies | [`Cargo.toml`](../Cargo.toml) |
| Architecture diagram & hybrid renderer strategy | [`ARCHITECTURE.md`](../ARCHITECTURE.md) |
| Project overview & test summary | [`README.md`](../README.md) |
| Shield rules, matching, HTTPS/param handling | [`crates/rustomium-shield/`](../crates/rustomium-shield) |
| Workspaces, split view, auto-suspension | [`crates/rustomium-tabs/`](../crates/rustomium-tabs) |
| SQLite persistence, profiles, Incognito | [`crates/rustomium-storage/`](../crates/rustomium-storage), [`crates/rustomium-core/src/profile.rs`](../crates/rustomium-core/src/profile.rs) |
| Userscripts & custom CSS | [`crates/rustomium-extensions/`](../crates/rustomium-extensions) |
| Ollama / OpenAI-compatible AI client | [`crates/rustomium-ai/`](../crates/rustomium-ai) |
| CDP dispatcher & backend trait | [`crates/rustomium-cdp/`](../crates/rustomium-cdp) |
| Browser shell UI (HTML/CSS/JS) | [`crates/rustomium-ui/assets/shell.html`](../crates/rustomium-ui/assets/shell.html) |
| Native GUI / headless CLI / controller | [`crates/rustomium-app/`](../crates/rustomium-app) |
| CI and cross-platform release pipelines | [`.github/workflows/ci.yml`](../.github/workflows/ci.yml), [`.github/workflows/release.yml`](../.github/workflows/release.yml) |
| License texts | [`LICENSE-MIT`](../LICENSE-MIT), [`LICENSE-APACHE`](../LICENSE-APACHE) |
