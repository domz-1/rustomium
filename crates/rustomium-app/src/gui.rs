//! Native desktop window backed by `tao` and a `wry` multi-WebView layout.
//!
//! A full-window shell `WebView` renders the embedded Chrome UI, while active
//! external pages run in separate child `WebView`s positioned inside the
//! content viewport. Inactive tab renderers are hidden, and suspended tabs have
//! their child `WebView` dropped entirely to reclaim OS renderer memory.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
    time::{Duration, Instant},
};

use anyhow::anyhow;
use rustomium_core::TabId;
#[cfg(not(target_os = "linux"))]
use rustomium_core::TabLayout;
use rustomium_net::ShieldDecision;
use rustomium_tabs::now_unix_timestamp;
use rustomium_ui::{SidePanel, UiCommand, UiStateSnapshot, parse_command, serialize_snapshot};
use tao::{
    event::{Event, StartCause, WindowEvent},
    event_loop::{ControlFlow, EventLoop},
    window::{Icon, Window, WindowBuilder},
};
use wry::{
    Rect, WebContext, WebView, WebViewBuilder,
    dpi::{LogicalPosition, LogicalSize},
    http::Request,
};

use crate::controller::{AppController, host_from_url};
#[cfg(all(feature = "gui", target_os = "linux"))]
use crate::native_chrome::{ChromeAction, NativeChromeBar};

/// How often the GUI checks for idle tabs eligible for RAM hibernation.
const IDLE_CHECK_INTERVAL: Duration = Duration::from_secs(10);

/// Height of the horizontal title bar.
#[cfg(not(target_os = "linux"))]
const TITLEBAR_HEIGHT: f64 = 0.0;

/// Height of the horizontal tab strip.
#[cfg(not(target_os = "linux"))]
const TABSTRIP_HEIGHT: f64 = 40.0;

/// Height of the main Chrome toolbar.
#[cfg(not(target_os = "linux"))]
const TOOLBAR_HEIGHT: f64 = 46.0;

/// Height of the bookmarks bar.
#[cfg(not(target_os = "linux"))]
const BOOKMARKS_BAR_HEIGHT: f64 = 32.0;

/// Embedded application logo used as the native window icon on every platform.
const WINDOW_ICON_PNG: &[u8] = include_bytes!("../../../assets/rustomium-logo.png");

/// Extra top inset that keeps the find bar visible above web content.
#[cfg(not(target_os = "linux"))]
const FIND_BAR_INSET: f64 = 52.0;

/// Width of the right-side panel overlay.
const SIDE_PANEL_WIDTH: f64 = 372.0;

/// Width reserved at the right when the Chrome menu is open.
#[cfg(not(target_os = "linux"))]
const MENU_RESERVED_WIDTH: f64 = 284.0;

/// Height reserved at the top when Omnibox suggestions are open.
#[cfg(not(target_os = "linux"))]
const SUGGESTIONS_RESERVED_HEIGHT: f64 = 220.0;

/// Width of the vertical tab rail at wide, medium, and narrow breakpoints.
#[cfg(not(target_os = "linux"))]
const SIDEBAR_WIDTH_WIDE: f64 = 256.0;
#[cfg(not(target_os = "linux"))]
const SIDEBAR_WIDTH_MEDIUM: f64 = 216.0;
#[cfg(not(target_os = "linux"))]
const SIDEBAR_WIDTH_NARROW: f64 = 172.0;

/// Minimum zoom level applied to native content webviews (25%).
const MIN_GUI_ZOOM_LEVEL: f64 = 0.25;

/// Maximum zoom level applied to native content webviews (300%).
const MAX_GUI_ZOOM_LEVEL: f64 = 3.0;

/// Script injected into the shell that notifies Rust when modal overlays open.
const MODAL_OBSERVER_SCRIPT: &str = r"
(function () {
  function hasOpenClass(id) {
    var element = document.getElementById(id);
    return Boolean(element && element.classList.contains('open'));
  }
  function send(commandId) {
    if (window.ipc && typeof window.ipc.postMessage === 'function') {
      window.ipc.postMessage(JSON.stringify({
        type: 'run_command_palette',
        command_id: commandId
      }));
    }
  }
  window.__rustomiumModalOpen = false;
  window.__rustomiumMenuOpen = false;
  window.__rustomiumSuggestionsOpen = false;
  function notify() {
    var modalOpen = hasOpenClass('palette') || hasOpenClass('workspace-modal');
    if (modalOpen !== window.__rustomiumModalOpen) {
      window.__rustomiumModalOpen = modalOpen;
      send(modalOpen ? '__rustomium_modal_open' : '__rustomium_modal_close');
    }
    var menuOpen = hasOpenClass('chrome-menu');
    if (menuOpen !== window.__rustomiumMenuOpen) {
      window.__rustomiumMenuOpen = menuOpen;
      send(menuOpen ? '__rustomium_menu_open' : '__rustomium_menu_close');
    }
    var suggestionsOpen = hasOpenClass('omnibox-suggestions') || hasOpenClass('suggestions');
    if (suggestionsOpen !== window.__rustomiumSuggestionsOpen) {
      window.__rustomiumSuggestionsOpen = suggestionsOpen;
      send(
        suggestionsOpen
          ? '__rustomium_suggestions_open'
          : '__rustomium_suggestions_close'
      );
    }
  }
  window.addEventListener('DOMContentLoaded', function () {
    notify();
    var observer = new MutationObserver(function () {
      notify();
    });
    observer.observe(document.body, {
      subtree: true,
      attributes: true,
      attributeFilter: ['class', 'hidden']
    });
  });
})();
";

/// Script injected into every child content `WebView` to forward browser shortcuts.
const CONTENT_SHORTCUTS_SCRIPT: &str = r#"
(function () {
  if (window !== window.top) return;
  function send(command) {
    if (window.ipc && typeof window.ipc.postMessage === 'function') {
      window.ipc.postMessage(JSON.stringify(command));
    }
  }
  function reportUrl() {
    try {
      var href = window.location.href;
      if (!href) return;
      send({ type: 'run_command_palette', command_id: '__rustomium_url:' + href });
    } catch (error) {}
  }
  ['pushState', 'replaceState'].forEach(function (name) {
    var original = window.history && window.history[name];
    if (typeof original !== 'function') return;
    window.history[name] = function () {
      var result = original.apply(this, arguments);
      reportUrl();
      return result;
    };
  });
  window.addEventListener('DOMContentLoaded', reportUrl);
  window.addEventListener('load', reportUrl);
  window.addEventListener('popstate', reportUrl);
  window.addEventListener('hashchange', reportUrl);
  function handleShortcut(event) {
    var ctrl = event.ctrlKey || event.metaKey;
    var key = String(event.key || '').toLowerCase();
    var handled = true;
    if (ctrl && !event.shiftKey && key === 't') {
      send({ type: 'new_tab', url: null, incognito: false });
    } else if (ctrl && !event.shiftKey && key === 'w') {
      send({ type: 'run_command_palette', command_id: '__rustomium_close_active_tab' });
    } else if (ctrl && event.shiftKey && key === 't') {
      send({ type: 'reopen_closed_tab' });
    } else if (ctrl && !event.shiftKey && key === 'k') {
      send({ type: 'run_command_palette', command_id: '__rustomium_open_palette' });
    } else if (ctrl && !event.shiftKey && key === 'l') {
      send({ type: 'run_command_palette', command_id: '__rustomium_focus_omnibox' });
    } else if (ctrl && !event.shiftKey && key === 'f') {
      send({ type: 'run_command_palette', command_id: '__rustomium_open_find' });
    } else if (ctrl && (key === '=' || key === '+' || event.code === 'Equal' || event.code === 'NumpadAdd')) {
      send({ type: 'zoom_in' });
    } else if (ctrl && (key === '-' || event.code === 'Minus' || event.code === 'NumpadSubtract')) {
      send({ type: 'zoom_out' });
    } else if (ctrl && (key === '0' || event.code === 'Digit0' || event.code === 'Numpad0')) {
      send({ type: 'zoom_reset' });
    } else if (key === 'f12' || event.code === 'F12') {
      send({ type: 'toggle_dev_tools' });
    } else {
      handled = false;
    }
    if (handled) {
      event.preventDefault();
      event.stopPropagation();
    }
  }
  window.addEventListener('keydown', handleShortcut, true);
  var lastZoomAt = 0;
  window.addEventListener('wheel', function (event) {
    if (!(event.ctrlKey || event.metaKey)) return;
    event.preventDefault();
    var now = Date.now();
    if (now - lastZoomAt < 150) return;
    lastZoomAt = now;
    if (event.deltaY < 0) {
      send({ type: 'zoom_in' });
    } else if (event.deltaY > 0) {
      send({ type: 'zoom_out' });
    }
  }, { passive: false, capture: true });

  var audibleMedia = [];
  function mediaElement(target) {
    if (!target || !target.tagName) return null;
    var tag = String(target.tagName).toUpperCase();
    return tag === 'AUDIO' || tag === 'VIDEO' ? target : null;
  }
  function notifyAudible() {
    send({
      type: 'run_command_palette',
      command_id: audibleMedia.length > 0
        ? '__rustomium_audible_on'
        : '__rustomium_audible_off'
    });
  }
  document.addEventListener('play', function (event) {
    var media = mediaElement(event.target);
    if (!media || audibleMedia.indexOf(media) !== -1) return;
    audibleMedia.push(media);
    if (audibleMedia.length === 1) notifyAudible();
  }, true);
  function stopAudio(event) {
    var media = mediaElement(event.target);
    if (!media) return;
    var index = audibleMedia.indexOf(media);
    if (index === -1) return;
    audibleMedia.splice(index, 1);
    if (audibleMedia.length === 0) notifyAudible();
  }
  document.addEventListener('pause', stopAudio, true);
  document.addEventListener('ended', stopAudio, true);

  function notifyFavicon() {
    try {
      var link = document.querySelector('link[rel~="icon"]');
      var href = link && (link.href || link.getAttribute('href'));
      if (!href && location.origin && location.origin !== 'null') {
        href = location.origin + '/favicon.ico';
      }
      if (!href) return;
      send({ type: 'run_command_palette', command_id: '__rustomium_favicon:' + href });
    } catch (error) {}
  }
  window.addEventListener('DOMContentLoaded', notifyFavicon);
  window.addEventListener('load', notifyFavicon);

  function syncChromeWebStoreButton() {
    try {
      var id = 'rustomium-cws-install-btn';
      var existing = document.getElementById(id);
      var isDetail = location.hostname === 'chromewebstore.google.com' && /\/detail\//.test(location.pathname);
      if (!isDetail) {
        if (existing) existing.remove();
        return;
      }
      if (existing) return;
      var btn = document.createElement('button');
      btn.id = id;
      btn.type = 'button';
      btn.textContent = 'Add to Rustomium';
      btn.style.cssText = 'position:fixed;right:24px;bottom:24px;z-index:2147483647;padding:12px 20px;border:0;border-radius:9999px;background:#1a73e8;color:#fff;font:600 14px system-ui,sans-serif;box-shadow:0 8px 24px rgba(0,0,0,0.35);cursor:pointer;';
      btn.addEventListener('click', function () {
        btn.textContent = 'Installing...';
        btn.disabled = true;
        send({ type: 'install_chrome_web_store', url_or_id: location.href });
        setTimeout(function () {
          btn.textContent = 'Added to Rustomium';
          btn.style.background = '#188038';
        }, 1200);
      });
      (document.body || document.documentElement).appendChild(btn);
    } catch (error) {}
  }
  window.addEventListener('DOMContentLoaded', syncChromeWebStoreButton);
  window.addEventListener('load', syncChromeWebStoreButton);
  window.addEventListener('popstate', syncChromeWebStoreButton);
  setInterval(syncChromeWebStoreButton, 1500);
})();
"#;

/// Opens the shell command palette, reusing the shell's own Ctrl+K handler.
const OPEN_PALETTE_SCRIPT: &str = r"
(function () {
  var palette = document.getElementById('palette');
  if (palette && palette.classList.contains('open')) {
    var input = document.getElementById('palette-input');
    if (input) input.focus();
    return;
  }
  document.dispatchEvent(new KeyboardEvent('keydown', {
    key: 'k', ctrlKey: true, bubbles: true, cancelable: true
  }));
})();
";

/// Focuses and selects the shell Omnibox input.
const FOCUS_OMNIBOX_SCRIPT: &str = r"
(function () {
  var input = document.getElementById('omnibox-input');
  if (!input) return;
  input.focus();
  input.select();
})();
";

/// Opens the shell find bar, reusing the shell's own Ctrl+F handler.
const OPEN_FIND_SCRIPT: &str = r"
(function () {
  var bar = document.getElementById('find-bar');
  var input = document.getElementById('find-input');
  if (bar && !bar.hidden && input) {
    input.focus();
    input.select();
    return;
  }
  document.dispatchEvent(new KeyboardEvent('keydown', {
    key: 'f', ctrlKey: true, bubbles: true, cancelable: true
  }));
})();
";

/// Script that saves the current document markup as an HTML download.
const SAVE_PAGE_SCRIPT: &str = r"
(function () {
  var html = '<!DOCTYPE html>\n' + document.documentElement.outerHTML;
  var blob = new Blob([html], { type: 'text/html' });
  var link = document.createElement('a');
  link.href = URL.createObjectURL(blob);
  link.download = (document.title || 'page') + '.html';
  document.body.appendChild(link);
  link.click();
  link.remove();
  setTimeout(function () { URL.revokeObjectURL(link.href); }, 1000);
})();
";

/// Toggle script for reader mode; `__ENABLED__` is replaced with a boolean.
const READER_MODE_SCRIPT: &str = r#"
(function () {
  var styleId = 'rustomium-reader-mode';
  var style = document.getElementById(styleId);
  if (__ENABLED__) {
    if (!style) {
      style = document.createElement('style');
      style.id = styleId;
      (document.head || document.documentElement).appendChild(style);
    }
    style.textContent = [
      'html, body { background: #f5f5f5 !important; color: #202124 !important; }',
      'body.rustomium-reader-mode > * { display: none !important; }',
      'body.rustomium-reader-mode > article, body.rustomium-reader-mode > main,',
      'body.rustomium-reader-mode > [role="main"] {',
      '  display: block !important; max-width: 760px !important;',
      '  margin: 24px auto !important; padding: 28px !important;',
      '  background: #ffffff !important; color: #202124 !important;',
      '  font-size: 18px; line-height: 1.7;',
      '}'
    ].join('\n');
    document.body.classList.add('rustomium-reader-mode');
  } else {
    if (style) style.remove();
    document.body.classList.remove('rustomium-reader-mode');
  }
})();
"#;

type ContentSlot = Rc<RefCell<Option<WebView>>>;

/// One child content `WebView` and the URL it was last asked to load.
struct ContentEntry {
    slot: ContentSlot,
    current_url: String,
}

/// Map of live content renderers keyed by tab identifier.
type ContentMap = HashMap<TabId, ContentEntry>;

/// Logical client size of the native window.
#[derive(Clone, Copy)]
struct WindowMetrics {
    width: f64,
    height: f64,
}

impl WindowMetrics {
    fn current(window: &Window) -> Self {
        let size = window.inner_size().to_logical::<f64>(window.scale_factor());
        Self {
            width: size.width,
            height: size.height,
        }
    }

    fn from_physical(size: tao::dpi::PhysicalSize<u32>, scale_factor: f64) -> Self {
        let logical = size.to_logical::<f64>(scale_factor);
        Self {
            width: logical.width,
            height: logical.height,
        }
    }
}

/// Logical viewport bounds plus the matching `wry` rectangle.
#[derive(Clone, Copy)]
struct ViewportBounds {
    rect: Rect,
    left: f64,
    top: f64,
    width: f64,
    height: f64,
}

/// Computed bounds of the content viewport inside the window.
#[derive(Clone, Copy)]
struct ContentLayout {
    left: f64,
    top: f64,
    width: f64,
    height: f64,
}

impl ContentLayout {
    fn from_snapshot(
        snapshot: &UiStateSnapshot,
        metrics: WindowMetrics,
        menu_open: bool,
        suggestions_open: bool,
    ) -> Self {
        let width = metrics.width.max(1.0);
        let height = metrics.height.max(1.0);
        #[cfg(target_os = "linux")]
        {
            // The native GTK Chrome bar is packed above the content `Fixed`, so
            // web content starts at the viewport origin with no chrome inset.
            let _ = (menu_open, suggestions_open);
            let right = if snapshot.open_panel == SidePanel::None {
                0.0
            } else {
                (width * 0.92).min(SIDE_PANEL_WIDTH)
            };
            Self {
                left: 0.0,
                top: 0.0,
                width: (width - right).max(1.0),
                height: height.max(1.0),
            }
        }
        #[cfg(not(target_os = "linux"))]
        {
            let vertical = snapshot.tab_layout == TabLayout::Vertical;
            let sidebar_width = if vertical {
                if width <= 760.0 {
                    SIDEBAR_WIDTH_NARROW
                } else if width <= 1020.0 {
                    SIDEBAR_WIDTH_MEDIUM
                } else {
                    SIDEBAR_WIDTH_WIDE
                }
            } else {
                0.0
            };
            let titlebar = if vertical { 0.0 } else { TITLEBAR_HEIGHT };
            let tabstrip = if vertical { 0.0 } else { TABSTRIP_HEIGHT };
            let bookmarks = if snapshot.show_bookmarks_bar {
                BOOKMARKS_BAR_HEIGHT
            } else {
                0.0
            };
            let find_inset = if snapshot.find_query.is_some() {
                FIND_BAR_INSET
            } else {
                0.0
            };
            let suggestions_inset = if suggestions_open {
                SUGGESTIONS_RESERVED_HEIGHT
            } else {
                0.0
            };
            let top =
                titlebar + tabstrip + TOOLBAR_HEIGHT + bookmarks + find_inset + suggestions_inset;
            let right = if snapshot.open_panel == SidePanel::None {
                if menu_open { MENU_RESERVED_WIDTH } else { 0.0 }
            } else {
                (width * 0.92).min(SIDE_PANEL_WIDTH)
            };
            Self {
                left: sidebar_width,
                top,
                width: (width - sidebar_width - right).max(1.0),
                height: (height - top).max(1.0),
            }
        }
    }

    fn bounds(&self) -> ViewportBounds {
        Self::bounds_with(self.left, self.top, self.width, self.height)
    }

    fn primary_bounds(&self, ratio: f64) -> ViewportBounds {
        let width = (self.width * ratio).clamp(1.0, self.width);
        Self::bounds_with(self.left, self.top, width, self.height)
    }

    fn secondary_bounds(&self, ratio: f64) -> ViewportBounds {
        let width = (self.width * (1.0 - ratio)).clamp(1.0, self.width);
        Self::bounds_with(self.left + self.width - width, self.top, width, self.height)
    }

    fn bounds_with(left: f64, top: f64, width: f64, height: f64) -> ViewportBounds {
        let rect = Rect {
            position: LogicalPosition::new(left, top).into(),
            size: LogicalSize::new(width, height).into(),
        };
        ViewportBounds {
            rect,
            left,
            top,
            width,
            height,
        }
    }
}

fn full_window_rect(metrics: WindowMetrics) -> Rect {
    Rect {
        position: LogicalPosition::new(0.0, 0.0).into(),
        size: LogicalSize::new(metrics.width.max(1.0), metrics.height.max(1.0)).into(),
    }
}

#[cfg(target_os = "linux")]
#[expect(
    clippy::cast_possible_truncation,
    reason = "GTK coordinates are i32 pixels clamped to the i32 range"
)]
fn gtk_coord(value: f64) -> i32 {
    value.max(0.0).min(f64::from(i32::MAX)).round() as i32
}

#[cfg(target_os = "linux")]
fn gtk_dimension(value: f64) -> i32 {
    gtk_coord(value)
}

/// Platform-specific host surface into which `WebViews` are embedded.
#[derive(Clone)]
struct WebViewSurface {
    #[cfg(target_os = "linux")]
    fixed: gtk::Fixed,
}

impl WebViewSurface {
    fn new(window: &Window) -> anyhow::Result<Self> {
        #[cfg(target_os = "linux")]
        {
            use gtk::prelude::{BoxExt, WidgetExt};
            use tao::platform::unix::WindowExtUnix;

            let container = window
                .default_vbox()
                .ok_or_else(|| anyhow!("Rustomium window does not expose a GTK container"))?;
            container.set_hexpand(true);
            container.set_vexpand(true);
            let fixed = gtk::Fixed::new();
            fixed.set_hexpand(true);
            fixed.set_vexpand(true);
            container.pack_start(&fixed, true, true, 0);
            fixed.show_all();
            Ok(Self { fixed })
        }

        #[cfg(not(target_os = "linux"))]
        {
            let _ = window;
            Ok(Self {})
        }
    }

    fn allocated_metrics(&self) -> Option<WindowMetrics> {
        #[cfg(target_os = "linux")]
        {
            use gtk::prelude::WidgetExt;

            let width = self.fixed.allocated_width();
            let height = self.fixed.allocated_height();
            if width > 1 && height > 1 {
                return Some(WindowMetrics {
                    width: f64::from(width),
                    height: f64::from(height),
                });
            }
            None
        }
        #[cfg(not(target_os = "linux"))]
        {
            None
        }
    }

    fn connect_resize(&self, state: &Rc<GuiState>) {
        #[cfg(target_os = "linux")]
        {
            use gtk::prelude::WidgetExt;

            let weak_state = Rc::downgrade(state);
            self.fixed.connect_size_allocate(move |_, allocation| {
                let Some(state) = weak_state.upgrade() else {
                    return;
                };
                let width = f64::from(allocation.width());
                let height = f64::from(allocation.height());
                if width <= 1.0 || height <= 1.0 {
                    return;
                }
                let current = state.metrics.get();
                if (current.width - width).abs() < 0.5 && (current.height - height).abs() < 0.5 {
                    return;
                }
                state.metrics.set(WindowMetrics { width, height });
                let deferred = Rc::downgrade(&state);
                gtk::glib::idle_add_local_once(move || {
                    if let Some(state) = deferred.upgrade() {
                        state.sync();
                    }
                });
            });
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = state;
        }
    }

    fn build(&self, builder: WebViewBuilder<'_>, window: &Window) -> anyhow::Result<WebView> {
        #[cfg(target_os = "linux")]
        {
            use wry::WebViewBuilderExtUnix;

            let _ = window;
            builder
                .build_gtk(&self.fixed)
                .map_err(|error| anyhow!("failed to create child webview: {error}"))
        }

        #[cfg(not(target_os = "linux"))]
        {
            builder
                .build_as_child(window)
                .map_err(|error| anyhow!("failed to create child webview: {error}"))
        }
    }

    #[cfg_attr(
        target_os = "linux",
        expect(
            clippy::unnecessary_wraps,
            reason = "non-Linux targets propagate wry::WebView::set_bounds errors"
        )
    )]
    fn set_webview_bounds(
        &self,
        webview: &WebView,
        rect: Rect,
        left: f64,
        top: f64,
        width: f64,
        height: f64,
    ) -> anyhow::Result<()> {
        #[cfg(target_os = "linux")]
        {
            use gtk::prelude::{FixedExt, WidgetExt};
            use wry::WebViewExtUnix;

            let x = gtk_coord(left);
            let y = gtk_coord(top);
            let w = gtk_dimension(width);
            let h = gtk_dimension(height);
            let widget = webview.webview();
            widget.set_size_request(w, h);
            self.fixed.move_(&widget, x, y);
            widget.size_allocate(&gtk::Allocation::new(x, y, w, h));
            widget.queue_resize();
            let _ = rect;
        }
        #[cfg(not(target_os = "linux"))]
        {
            webview.set_bounds(rect)?;
            let _ = (left, top, width, height);
        }
        Ok(())
    }
}

/// Shared state driving the shell, active content views, and their layout.
struct GuiState {
    controller: Rc<RefCell<AppController>>,
    shell: Rc<RefCell<Option<WebView>>>,
    #[cfg(target_os = "linux")]
    native_chrome: NativeChromeBar,
    content: Rc<RefCell<ContentMap>>,
    web_context: RefCell<WebContext>,
    surface: WebViewSurface,
    window: Rc<Window>,
    metrics: Cell<WindowMetrics>,
    modal_open: Cell<bool>,
    menu_open: Cell<bool>,
    suggestions_open: Cell<bool>,
}

impl GuiState {
    fn push_snapshot_json(&self, snapshot_json: &str) {
        let script = format!("window.__rustomiumRender({snapshot_json});");
        if let Some(shell) = self.shell.borrow().as_ref()
            && let Err(error) = shell.evaluate_script(&script)
        {
            tracing::warn!(%error, "failed to push UI snapshot to shell webview");
        }
    }

    fn render_shell_state(&self) {
        let snapshot = self.controller.borrow().snapshot();
        #[cfg(target_os = "linux")]
        self.native_chrome.sync_snapshot(&snapshot);
        match serialize_snapshot(&snapshot) {
            Ok(snapshot_json) => self.push_snapshot_json(&snapshot_json),
            Err(error) => tracing::warn!(%error, "failed to serialize UI snapshot for shell"),
        }
    }

    fn handle_ipc(self: &Rc<Self>, raw_json: &str, source_tab: Option<TabId>) {
        let parsed = parse_command(raw_json);
        if let Ok(UiCommand::RunCommandPalette { command_id }) = &parsed
            && self.handle_palette_command(command_id, source_tab)
        {
            return;
        }

        let result = self.controller.borrow_mut().handle_ipc_json(raw_json);
        match result {
            Ok(snapshot_json) => {
                self.push_snapshot_json(&snapshot_json);
                if let Ok(command) = &parsed
                    && Self::dismisses_modal(command)
                {
                    self.modal_open.set(false);
                }
                let snapshot = self.controller.borrow().snapshot();
                self.sync();
                if let Ok(command) = parsed {
                    self.apply_command_effects(&command, &snapshot);
                }
            }
            Err(error) => {
                tracing::error!(%error, "failed to handle webview IPC command");
            }
        }
    }

    fn handle_palette_command(
        self: &Rc<Self>,
        command_id: &str,
        source_tab: Option<TabId>,
    ) -> bool {
        if let Some(url) = command_id.strip_prefix("__rustomium_url:") {
            let tab_id = source_tab.or_else(|| self.controller.borrow().active_tab_id());
            if let Some(tab_id) = tab_id {
                self.controller
                    .borrow_mut()
                    .sync_tab_url(tab_id, url.to_owned());
                self.render_shell_state();
            }
            return true;
        }
        if let Some(favicon_url) = command_id.strip_prefix("__rustomium_favicon:") {
            let tab_id = source_tab.or_else(|| self.controller.borrow().active_tab_id());
            if let Some(tab_id) = tab_id {
                self.controller
                    .borrow_mut()
                    .sync_tab_favicon(tab_id, favicon_url.to_owned());
                self.render_shell_state();
            }
            return true;
        }
        match command_id {
            "__rustomium_modal_open" => {
                self.modal_open.set(true);
                self.sync();
            }
            "__rustomium_modal_close" => {
                self.modal_open.set(false);
                self.sync();
            }
            "__rustomium_menu_open" => {
                self.menu_open.set(true);
                self.sync();
            }
            "__rustomium_menu_close" => {
                self.menu_open.set(false);
                self.sync();
            }
            "__rustomium_suggestions_open" => {
                self.suggestions_open.set(true);
                self.sync();
            }
            "__rustomium_suggestions_close" => {
                self.suggestions_open.set(false);
                self.sync();
            }
            "__rustomium_suspend_background_tabs" => {
                let suspended = self
                    .controller
                    .borrow_mut()
                    .tabs
                    .suspend_idle_tabs(now_unix_timestamp(), 0);
                if !suspended.is_empty() {
                    self.render_shell_state();
                    self.sync();
                }
            }
            "__rustomium_open_palette" => {
                self.evaluate_on_shell(OPEN_PALETTE_SCRIPT, "open_palette");
            }
            "__rustomium_focus_omnibox" => {
                self.evaluate_on_shell(FOCUS_OMNIBOX_SCRIPT, "focus_omnibox");
            }
            "__rustomium_open_find" => {
                self.evaluate_on_shell(OPEN_FIND_SCRIPT, "open_find");
            }
            "__rustomium_close_active_tab" => {
                let active_tab = self.controller.borrow().active_tab_id();
                if let Some(tab_id) = active_tab {
                    self.execute_command(&UiCommand::CloseTab { tab_id });
                }
            }
            "__rustomium_audible_on" => self.set_active_tab_audible(true),
            "__rustomium_audible_off" => self.set_active_tab_audible(false),
            _ => return false,
        }
        true
    }

    fn set_active_tab_audible(&self, audible: bool) {
        let active_tab = self.controller.borrow().active_tab_id();
        if let Some(tab_id) = active_tab {
            self.controller
                .borrow_mut()
                .set_tab_audible(tab_id, audible);
            self.render_shell_state();
        }
    }

    #[cfg(target_os = "linux")]
    fn handle_chrome_action(self: &Rc<Self>, action: ChromeAction) {
        match action {
            ChromeAction::Command(command) => self.execute_command(&command),
            ChromeAction::SuspendBackgroundTabs => {
                let _ = self.handle_palette_command("__rustomium_suspend_background_tabs", None);
            }
        }
    }

    fn dismisses_modal(command: &UiCommand) -> bool {
        matches!(
            command,
            UiCommand::Navigate { .. }
                | UiCommand::ActivateTab { .. }
                | UiCommand::NewTab { .. }
                | UiCommand::CloseTab { .. }
                | UiCommand::GoBack
                | UiCommand::GoForward
                | UiCommand::Reload
                | UiCommand::SwitchWorkspace { .. }
        )
    }

    fn execute_command(self: &Rc<Self>, command: &UiCommand) {
        let result = self
            .controller
            .borrow_mut()
            .handle_ui_command(command.clone());
        match result {
            Ok(snapshot) => match serialize_snapshot(&snapshot) {
                Ok(snapshot_json) => {
                    self.push_snapshot_json(&snapshot_json);
                    if Self::dismisses_modal(command) {
                        self.modal_open.set(false);
                    }
                    self.sync();
                    self.apply_command_effects(command, &snapshot);
                }
                Err(error) => {
                    tracing::warn!(%error, "failed to serialize UI snapshot for shell");
                }
            },
            Err(error) => {
                tracing::error!(%error, "failed to handle webview IPC command");
            }
        }
    }

    fn evaluate_on_shell(&self, script: &str, action: &str) {
        if let Some(shell) = self.shell.borrow().as_ref()
            && let Err(error) = shell.evaluate_script(script)
        {
            tracing::warn!(%error, action, "failed to evaluate shell webview script");
        }
    }

    fn sync_shell_bounds(&self, metrics: WindowMetrics) {
        if let Some(shell) = self.shell.borrow().as_ref() {
            let width = metrics.width.max(1.0);
            let height = metrics.height.max(1.0);
            if let Err(error) = self.surface.set_webview_bounds(
                shell,
                full_window_rect(metrics),
                0.0,
                0.0,
                width,
                height,
            ) {
                tracing::warn!(%error, "failed to resize shell webview");
            }
        }
    }

    /// Keeps the `shell.html` `WebView` alive only while it is actually needed.
    ///
    /// On Linux an external website with no open side panel is rendered purely
    /// by its content `WebView` under the native GTK Chrome bar, so dropping
    /// the shell reclaims its `WebKitWebProcess` (~91-120 MB). Internal pages
    /// and side panels recreate the shell on demand from the current snapshot.
    #[cfg(target_os = "linux")]
    fn ensure_shell(self: &Rc<Self>, snapshot: &UiStateSnapshot) {
        let needs_shell = self.controller.borrow().active_content_url().is_none()
            || snapshot.open_panel != SidePanel::None;
        if needs_shell {
            let missing = self.shell.borrow().is_none();
            if missing && let Err(error) = self.create_shell_webview(snapshot) {
                tracing::warn!(%error, "failed to create shell webview");
            }
        } else {
            let present = self.shell.borrow().is_some();
            if present {
                *self.shell.borrow_mut() = None;
                tracing::debug!("dropped shell webview to reclaim renderer memory");
            }
        }
    }

    #[cfg(target_os = "linux")]
    fn create_shell_webview(self: &Rc<Self>, snapshot: &UiStateSnapshot) -> anyhow::Result<()> {
        let shell_html = rustomium_ui::render_shell_html(snapshot)
            .map_err(|error| anyhow!("failed to render browser shell: {error}"))?;
        let webview = {
            let mut web_context = self.web_context.borrow_mut();
            let shell_builder = WebViewBuilder::with_web_context(&mut web_context)
                .with_html(shell_html)
                .with_bounds(full_window_rect(self.metrics.get()))
                .with_initialization_script(MODAL_OBSERVER_SCRIPT)
                .with_ipc_handler({
                    let state = Rc::clone(self);
                    move |request: Request<String>| {
                        state.handle_ipc(request.body().as_str(), None);
                    }
                })
                .with_navigation_handler(|_url: String| true);
            self.surface.build(shell_builder, &self.window)?
        };
        tune_shell_webview(&webview);
        *self.shell.borrow_mut() = Some(webview);
        Ok(())
    }

    #[cfg(target_os = "linux")]
    fn sync_native_chrome(self: &Rc<Self>, snapshot: &UiStateSnapshot) {
        self.native_chrome.sync_snapshot(snapshot);
        self.ensure_shell(snapshot);
    }

    fn sync(self: &Rc<Self>) {
        let snapshot = self.controller.borrow().snapshot();
        let metrics = self.metrics.get();

        #[cfg(target_os = "linux")]
        self.sync_native_chrome(&snapshot);

        self.sync_shell_bounds(metrics);

        let layout = ContentLayout::from_snapshot(
            &snapshot,
            metrics,
            self.menu_open.get(),
            self.suggestions_open.get(),
        );
        let hide_content =
            (self.modal_open.get() && !self.menu_open.get() && !self.suggestions_open.get())
                || self.controller.borrow().active_content_url().is_none();

        let mut live_urls: HashMap<TabId, String> = HashMap::new();
        let mut visible: Vec<(TabId, String, ViewportBounds)> = Vec::new();
        {
            let controller = self.controller.borrow();
            for tab in controller.tabs.tabs() {
                if tab.lifecycle.is_suspended() {
                    continue;
                }
                if let Some(url) = external_url(&tab.url) {
                    live_urls.insert(tab.id, url);
                }
            }

            if !hide_content {
                if let Some(split) = controller.tabs.split_view() {
                    let ratio = f64::from(split.ratio);
                    if let Some(url) = live_urls.get(&split.primary) {
                        visible.push((split.primary, url.clone(), layout.primary_bounds(ratio)));
                    }
                    if let Some(url) = live_urls.get(&split.secondary) {
                        visible.push((
                            split.secondary,
                            url.clone(),
                            layout.secondary_bounds(ratio),
                        ));
                    }
                } else if let Some(tab_id) = controller.active_tab_id()
                    && let Some(url) = live_urls.get(&tab_id)
                {
                    visible.push((tab_id, url.clone(), layout.bounds()));
                }
            }
        }

        let active_tab_id = Self::active_tab_id(&snapshot);
        let mut created_active = false;
        let mut content = self.content.borrow_mut();
        content.retain(|tab_id, _| live_urls.contains_key(tab_id));

        for (tab_id, entry) in content.iter() {
            let stays_visible = visible
                .iter()
                .any(|(visible_id, _, _)| visible_id == tab_id);
            if !stays_visible
                && let Some(webview) = entry.slot.borrow().as_ref()
                && let Err(error) = webview.set_visible(false)
            {
                tracing::warn!(%error, "failed to hide inactive content webview");
            }
        }

        for (tab_id, url, bounds) in &visible {
            if let Some(entry) = content.get_mut(tab_id) {
                let slot = Rc::clone(&entry.slot);
                if let Some(webview) = slot.borrow().as_ref() {
                    if let Err(error) = self.surface.set_webview_bounds(
                        webview,
                        bounds.rect,
                        bounds.left,
                        bounds.top,
                        bounds.width,
                        bounds.height,
                    ) {
                        tracing::warn!(%error, "failed to position content webview");
                    }
                    if let Err(error) = webview.set_visible(true) {
                        tracing::warn!(%error, "failed to show content webview");
                    }
                    Self::apply_zoom_to_webview(webview, snapshot.zoom_level, "sync");
                }
                continue;
            }

            match self.create_content_view(*tab_id, url, *bounds, &snapshot) {
                Ok(entry) => {
                    if active_tab_id == Some(*tab_id) {
                        created_active = true;
                    }
                    content.insert(*tab_id, entry);
                }
                Err(error) => {
                    tracing::warn!(%error, %url, "failed to create content webview");
                }
            }
        }
        drop(content);
        if created_active {
            self.apply_zoom_to_active(&snapshot, snapshot.zoom_level);
        }
    }

    #[expect(
        clippy::too_many_lines,
        reason = "wires all wry WebView lifecycle, IPC, navigation, and low-memory callbacks in one place"
    )]
    fn create_content_view(
        self: &Rc<Self>,
        tab_id: TabId,
        url: &str,
        bounds: ViewportBounds,
        snapshot: &UiStateSnapshot,
    ) -> anyhow::Result<ContentEntry> {
        let slot: ContentSlot = Rc::new(RefCell::new(None));
        let weak_slot = Rc::downgrade(&slot);
        let ipc_state = Rc::clone(self);
        let navigation_state = Rc::clone(self);
        let title_state = Rc::clone(self);
        let new_window_state = Rc::clone(self);

        let tab_is_incognito = self
            .controller
            .borrow()
            .tabs
            .tab(tab_id)
            .is_some_and(|tab| tab.incognito);
        let mut web_context = self.web_context.borrow_mut();
        let builder = WebViewBuilder::with_web_context(&mut web_context)
            .with_incognito(tab_is_incognito)
            .with_devtools(true)
            .with_url(url)
            .with_bounds(bounds.rect)
            .with_initialization_script(CONTENT_SHORTCUTS_SCRIPT)
            .with_ipc_handler(move |request: Request<String>| {
                ipc_state.handle_ipc(request.body().as_str(), Some(tab_id));
            })
            .with_document_title_changed_handler(move |title: String| {
                title_state
                    .controller
                    .borrow_mut()
                    .sync_tab_title(tab_id, title);
                title_state.render_shell_state();
            })
            .with_navigation_handler(move |navigated_url: String| {
                let (allowed, target_url) = if external_url(&navigated_url).is_some() {
                    let mut controller = navigation_state.controller.borrow_mut();
                    let current_url = controller.tabs.tab(tab_id).map(|tab| tab.url.clone());
                    if current_url.as_deref() == Some(navigated_url.as_str()) {
                        (true, navigated_url)
                    } else {
                        let page_host = current_url.as_deref().and_then(host_from_url);
                        match controller
                            .shield
                            .evaluate(&navigated_url, page_host.as_deref())
                        {
                            ShieldDecision::Allow { cleaned_url, .. } => (true, cleaned_url),
                            ShieldDecision::Block { .. } => (false, navigated_url),
                        }
                    }
                } else {
                    (true, navigated_url)
                };
                if !allowed {
                    return false;
                }
                navigation_state.render_shell_state();
                if let Some(slot) = weak_slot.upgrade() {
                    navigation_state.apply_navigation_effects(&slot, &target_url);
                }
                true
            })
            .with_new_window_req_handler(move |target_url: String| {
                let result = new_window_state
                    .controller
                    .borrow_mut()
                    .open_url_in_new_tab(target_url);
                match result {
                    Ok(_) => {
                        new_window_state.modal_open.set(false);
                        new_window_state.render_shell_state();
                        new_window_state.sync();
                    }
                    Err(error) => {
                        tracing::warn!(%error, "failed to open new window request in a tab");
                    }
                }
                false
            });

        let webview = self.surface.build(builder, &self.window)?;
        tune_content_webview(&webview);
        self.surface
            .set_webview_bounds(
                &webview,
                bounds.rect,
                bounds.left,
                bounds.top,
                bounds.width,
                bounds.height,
            )
            .map_err(|error| anyhow!("failed to position content webview: {error}"))?;

        let initial_bundle = self.controller.borrow().injections_for_url(url);
        if !initial_bundle.is_empty()
            && let Err(error) = webview.evaluate_script(&initial_bundle)
        {
            tracing::warn!(%error, %url, "failed to inject userscripts into new page");
        }
        Self::apply_zoom_to_webview(&webview, snapshot.zoom_level, "create_content_view");
        *slot.borrow_mut() = Some(webview);

        if snapshot.reader_mode {
            Self::evaluate_on_slot(&slot, &reader_mode_script(true), "toggle_reader_mode");
        }

        Ok(ContentEntry {
            slot,
            current_url: url.to_owned(),
        })
    }

    fn active_tab_id(snapshot: &UiStateSnapshot) -> Option<TabId> {
        snapshot
            .tabs
            .iter()
            .find(|tab| tab.active)
            .map(|tab| tab.id)
    }

    fn evaluate_on_slot(slot: &ContentSlot, script: &str, action: &str) {
        if let Some(webview) = slot.borrow().as_ref()
            && let Err(error) = webview.evaluate_script(script)
        {
            tracing::warn!(%error, action, "failed to run content webview script");
        }
    }

    fn apply_navigation_effects(&self, slot: &ContentSlot, target_url: &str) {
        let bundle = self.controller.borrow().injections_for_url(target_url);
        if let Some(webview) = slot.borrow().as_ref() {
            if !bundle.is_empty()
                && let Err(error) = webview.evaluate_script(&bundle)
            {
                tracing::warn!(
                    %error,
                    %target_url,
                    "failed to inject userscripts on navigation"
                );
            }
            let zoom_level = self.controller.borrow().zoom_level;
            Self::apply_zoom_to_webview(webview, zoom_level, "navigation");
        }
    }

    fn apply_zoom_to_webview(webview: &WebView, level: f64, action: &str) {
        if let Err(error) = webview.zoom(clamp_zoom_level(level)) {
            tracing::warn!(%error, action, "failed to apply zoom to content webview");
        }
    }

    fn apply_zoom_to_active(&self, snapshot: &UiStateSnapshot, level: f64) {
        self.with_active_content(snapshot, |webview| {
            Self::apply_zoom_to_webview(webview, level, "apply_zoom_to_active");
        });
    }

    fn with_active_content(&self, snapshot: &UiStateSnapshot, action: impl FnOnce(&WebView)) {
        let Some(tab_id) = Self::active_tab_id(snapshot) else {
            return;
        };
        let content = self.content.borrow();
        if let Some(entry) = content.get(&tab_id)
            && let Some(webview) = entry.slot.borrow().as_ref()
        {
            action(webview);
        }
    }

    fn evaluate_on_active(&self, snapshot: &UiStateSnapshot, script: &str, action: &str) {
        self.with_active_content(snapshot, |webview| {
            if let Err(error) = webview.evaluate_script(script) {
                tracing::warn!(%error, action, "failed to evaluate content webview script");
            }
        });
    }

    fn load_active_url(&self, snapshot: &UiStateSnapshot, url: &str) {
        if external_url(url).is_none() {
            return;
        }
        let Some(tab_id) = Self::active_tab_id(snapshot) else {
            return;
        };
        let loaded = {
            let mut content = self.content.borrow_mut();
            let Some(entry) = content.get_mut(&tab_id) else {
                return;
            };
            let slot = Rc::clone(&entry.slot);
            let live_url = slot
                .borrow()
                .as_ref()
                .and_then(|webview| webview.url().ok());
            let current_url = live_url.as_deref().unwrap_or(entry.current_url.as_str());
            if current_url == url {
                url.clone_into(&mut entry.current_url);
                return;
            }
            let load_result = slot.borrow().as_ref().map(|webview| webview.load_url(url));
            match load_result {
                Some(Ok(())) => {
                    url.clone_into(&mut entry.current_url);
                    true
                }
                Some(Err(error)) => {
                    tracing::warn!(%error, %url, "failed to load URL in content webview");
                    false
                }
                None => false,
            }
        };
        if loaded {
            self.apply_zoom_to_active(snapshot, snapshot.zoom_level);
        }
    }

    fn apply_command_effects(&self, command: &UiCommand, snapshot: &UiStateSnapshot) {
        match command {
            UiCommand::SetZoom { .. }
            | UiCommand::ZoomIn
            | UiCommand::ZoomOut
            | UiCommand::ZoomReset => {
                self.apply_zoom_to_active(snapshot, snapshot.zoom_level);
            }
            UiCommand::ToggleDevTools => {
                let open = self.controller.borrow().dev_tools_open;
                self.with_active_content(snapshot, |webview| {
                    if open {
                        webview.open_devtools();
                    } else {
                        webview.close_devtools();
                    }
                });
            }
            UiCommand::FindInPage { query, forward } => {
                if !query.trim().is_empty() {
                    let encoded =
                        serde_json::to_string(query).unwrap_or_else(|_| String::from("\"\""));
                    let script = format!("window.find({encoded}, false, {})", !forward);
                    self.evaluate_on_active(snapshot, &script, "find_in_page");
                }
            }
            UiCommand::ClearFind => {
                self.evaluate_on_active(
                    snapshot,
                    "(window.getSelection && window.getSelection().removeAllRanges());",
                    "clear_find",
                );
            }
            UiCommand::PrintPage => {
                self.evaluate_on_active(snapshot, "window.print();", "print_page");
            }
            UiCommand::SavePage => {
                self.evaluate_on_active(snapshot, SAVE_PAGE_SCRIPT, "save_page");
            }
            UiCommand::ToggleReaderMode => {
                let script = reader_mode_script(snapshot.reader_mode);
                self.evaluate_on_active(snapshot, &script, "toggle_reader_mode");
            }
            UiCommand::Reload => {
                self.evaluate_on_active(snapshot, "location.reload();", "reload");
            }
            UiCommand::Navigate { .. } | UiCommand::GoBack | UiCommand::GoForward => {
                self.load_active_url(snapshot, &snapshot.active_url);
            }
            UiCommand::InstallChromeExtension { .. }
            | UiCommand::InstallChromeWebStore { .. }
            | UiCommand::InstallUserscript { .. }
            | UiCommand::ToggleExtension { .. } => {
                let bundle = self.controller.borrow().injections_for_active_tab();
                if !bundle.is_empty() {
                    self.evaluate_on_active(snapshot, &bundle, "inject_extension");
                }
            }
            _ => {}
        }
    }
}

/// Opens the native Rustomium window and runs the desktop event loop.
///
/// The window hosts a shell `WebView` plus one child `WebView` per active
/// content tab, handles Chrome actions on the live page, and persists the
/// session when the window closes. On Linux the shell is created lazily only
/// for internal pages and open side panels, while external sites run under the
/// native GTK Chrome bar with no shell renderer process.
///
/// # Errors
///
/// Returns an error when the window, shell webview, or GTK host container
/// cannot be created.
pub fn run(controller: AppController) -> anyhow::Result<()> {
    let event_loop = EventLoop::new();
    configure_low_memory_pressure();
    let window = Rc::new(create_window(&event_loop)?);
    let state = build_gui_state(&window, controller)?;
    state.sync();
    run_event_loop(event_loop, state, window)
}

fn build_gui_state(window: &Rc<Window>, controller: AppController) -> anyhow::Result<Rc<GuiState>> {
    // The native GTK Chrome bar must be packed before the content `Fixed` on
    // Linux so the webpage viewport starts directly below the header bar.
    #[cfg(target_os = "linux")]
    let chrome_state_slot = Rc::new(RefCell::new(None::<std::rc::Weak<GuiState>>));
    #[cfg(target_os = "linux")]
    let native_chrome = {
        let chrome_state_slot = Rc::clone(&chrome_state_slot);
        NativeChromeBar::new(window, move |action| {
            let state = chrome_state_slot
                .borrow()
                .as_ref()
                .and_then(std::rc::Weak::upgrade);
            if let Some(state) = state {
                state.handle_chrome_action(action);
            }
        })?
    };

    let surface = WebViewSurface::new(window)?;
    let whole_metrics = WindowMetrics::current(window);
    #[cfg(target_os = "linux")]
    let metrics = Cell::new(WindowMetrics {
        width: whole_metrics.width,
        height: (whole_metrics.height - native_chrome.height()).max(1.0),
    });
    #[cfg(not(target_os = "linux"))]
    let metrics = Cell::new(whole_metrics);

    let web_context_dir = controller
        .profile
        .data_dir
        .as_ref()
        .map(|dir| dir.join("webview"));
    let web_context = RefCell::new(WebContext::new(web_context_dir));

    let state = Rc::new(GuiState {
        controller: Rc::new(RefCell::new(controller)),
        shell: Rc::new(RefCell::new(None)),
        #[cfg(target_os = "linux")]
        native_chrome,
        content: Rc::new(RefCell::new(HashMap::new())),
        web_context,
        surface,
        window: Rc::clone(window),
        metrics,
        modal_open: Cell::new(false),
        menu_open: Cell::new(false),
        suggestions_open: Cell::new(false),
    });
    #[cfg(target_os = "linux")]
    {
        *chrome_state_slot.borrow_mut() = Some(Rc::downgrade(&state));
    }
    state.surface.connect_resize(&state);

    #[cfg(not(target_os = "linux"))]
    create_shell_at_startup(&state)?;

    Ok(state)
}

#[cfg(not(target_os = "linux"))]
fn create_shell_at_startup(state: &Rc<GuiState>) -> anyhow::Result<()> {
    let shell_html = {
        let controller = state.controller.borrow();
        rustomium_ui::render_shell_html(&controller.snapshot())
            .map_err(|error| anyhow!("failed to render browser shell: {error}"))?
    };

    let shell_webview = {
        let mut web_context = state.web_context.borrow_mut();
        let shell_builder = WebViewBuilder::with_web_context(&mut web_context)
            .with_html(shell_html)
            .with_bounds(full_window_rect(state.metrics.get()))
            .with_initialization_script(MODAL_OBSERVER_SCRIPT)
            .with_ipc_handler({
                let state = Rc::clone(state);
                move |request: Request<String>| {
                    state.handle_ipc(request.body().as_str(), None);
                }
            })
            .with_navigation_handler(|_url: String| true);
        state.surface.build(shell_builder, &state.window)?
    };
    tune_shell_webview(&shell_webview);
    *state.shell.borrow_mut() = Some(shell_webview);
    Ok(())
}

fn run_event_loop(event_loop: EventLoop<()>, state: Rc<GuiState>, window: Rc<Window>) -> ! {
    let mut next_idle_check = Instant::now() + IDLE_CHECK_INTERVAL;
    event_loop.run(move |event, _, control_flow| {
        match event {
            Event::NewEvents(StartCause::ResumeTimeReached { .. }) => {
                let suspended = state
                    .controller
                    .borrow_mut()
                    .run_idle_suspension(now_unix_timestamp());
                if !suspended.is_empty() {
                    state.render_shell_state();
                    state.sync();
                }
                next_idle_check = Instant::now() + IDLE_CHECK_INTERVAL;
            }
            Event::WindowEvent {
                event: WindowEvent::Resized(size),
                ..
            } => {
                let metrics = state
                    .surface
                    .allocated_metrics()
                    .unwrap_or_else(|| WindowMetrics::from_physical(size, window.scale_factor()));
                state.metrics.set(metrics);
                state.sync();
            }
            Event::WindowEvent {
                event:
                    WindowEvent::ScaleFactorChanged {
                        scale_factor,
                        new_inner_size,
                    },
                ..
            } => {
                let metrics = state
                    .surface
                    .allocated_metrics()
                    .unwrap_or_else(|| WindowMetrics::from_physical(*new_inner_size, scale_factor));
                state.metrics.set(metrics);
                state.sync();
            }
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                let save_result = state.controller.borrow().save_session_if_persistent();
                if let Err(error) = save_result {
                    tracing::error!(%error, "failed to save session while closing window");
                }
                *control_flow = ControlFlow::Exit;
                return;
            }
            _ => {}
        }
        *control_flow = ControlFlow::WaitUntil(next_idle_check);
    })
}

fn create_window(event_loop: &EventLoop<()>) -> anyhow::Result<Window> {
    let window_icon = match load_window_icon() {
        Ok(icon) => Some(icon),
        Err(error) => {
            tracing::warn!(%error, "failed to load application window icon");
            None
        }
    };
    WindowBuilder::new()
        .with_title("Rustomium")
        .with_inner_size(LogicalSize::new(1280.0, 860.0))
        .with_window_icon(window_icon)
        .build(event_loop)
        .map_err(|error| anyhow!("failed to create Rustomium window: {error}"))
}

/// Decodes the embedded PNG logo into a platform window icon.
fn load_window_icon() -> anyhow::Result<Icon> {
    let mut decoder = png::Decoder::new(WINDOW_ICON_PNG);
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder
        .read_info()
        .map_err(|error| anyhow!("failed to decode embedded window icon PNG: {error}"))?;
    let mut buffer = vec![0; reader.output_buffer_size()];
    let frame_info = reader
        .next_frame(&mut buffer)
        .map_err(|error| anyhow!("failed to decode embedded window icon frame: {error}"))?;
    let pixels = &buffer[..frame_info.buffer_size()];
    let rgba = png_pixels_to_rgba(
        pixels,
        frame_info.color_type,
        frame_info.width,
        frame_info.height,
    )?;
    Icon::from_rgba(rgba, frame_info.width, frame_info.height)
        .map_err(|error| anyhow!("invalid embedded window icon RGBA pixels: {error}"))
}

fn png_pixels_to_rgba(
    pixels: &[u8],
    color_type: png::ColorType,
    width: u32,
    height: u32,
) -> anyhow::Result<Vec<u8>> {
    let width = usize::try_from(width)
        .map_err(|_| anyhow!("embedded window icon width does not fit in memory"))?;
    let height = usize::try_from(height)
        .map_err(|_| anyhow!("embedded window icon height does not fit in memory"))?;
    let pixel_count = width
        .checked_mul(height)
        .ok_or_else(|| anyhow!("embedded window icon dimensions overflow"))?;
    let rgba_len = pixel_count
        .checked_mul(4)
        .ok_or_else(|| anyhow!("embedded window icon RGBA size overflows"))?;
    let mut rgba = Vec::with_capacity(rgba_len);
    match color_type {
        png::ColorType::Rgba => {
            anyhow::ensure!(
                pixels.len() == rgba_len,
                "embedded window icon RGBA data has unexpected length"
            );
            rgba.extend_from_slice(pixels);
        }
        png::ColorType::Rgb => {
            anyhow::ensure!(
                pixels.len() == pixel_count * 3,
                "embedded window icon RGB data has unexpected length"
            );
            let (pixels, _remainder) = pixels.as_chunks::<3>();
            for pixel in pixels {
                rgba.extend_from_slice(pixel);
                rgba.push(u8::MAX);
            }
        }
        png::ColorType::Grayscale => {
            anyhow::ensure!(
                pixels.len() == pixel_count,
                "embedded window icon grayscale data has unexpected length"
            );
            for &gray in pixels {
                rgba.extend_from_slice(&[gray, gray, gray, u8::MAX]);
            }
        }
        png::ColorType::GrayscaleAlpha => {
            anyhow::ensure!(
                pixels.len() == pixel_count * 2,
                "embedded window icon grayscale-alpha data has unexpected length"
            );
            let (pixels, _remainder) = pixels.as_chunks::<2>();
            for &[gray, alpha] in pixels {
                rgba.extend_from_slice(&[gray, gray, gray, alpha]);
            }
        }
        png::ColorType::Indexed => {
            anyhow::bail!("embedded window icon PNG palette was not expanded to RGB");
        }
    }
    Ok(rgba)
}

fn reader_mode_script(enabled: bool) -> String {
    READER_MODE_SCRIPT.replace("__ENABLED__", if enabled { "true" } else { "false" })
}

fn clamp_zoom_level(level: f64) -> f64 {
    if level.is_finite() {
        level.clamp(MIN_GUI_ZOOM_LEVEL, MAX_GUI_ZOOM_LEVEL)
    } else {
        1.0
    }
}

fn external_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        Some(raw.to_owned())
    } else {
        None
    }
}

/// Applies aggressive `WebKitGTK` memory pressure thresholds so `WebKit` compacts
/// JS heaps and evicts decoded image caches proactively instead of hoarding RAM.
fn configure_low_memory_pressure() {
    #[cfg(target_os = "linux")]
    {
        let mut settings = webkit2gtk::MemoryPressureSettings::new();
        settings.set_memory_limit(128);
        settings.set_strict_threshold(0.85);
        settings.set_conservative_threshold(0.65);
        settings.set_poll_interval(5.0);
        settings.set_kill_threshold(0.0);
        webkit2gtk::WebsiteDataManager::set_memory_pressure_settings(&mut settings);
    }
}

/// Disables heavyweight media/3D/page-cache features on the Chrome shell `WebView`
/// and switches the shared `WebKit` context to `DocumentViewer` cache mode.
fn tune_shell_webview(webview: &WebView) {
    #[cfg(target_os = "linux")]
    {
        use webkit2gtk::{CacheModel, SettingsExt, WebContextExt, WebViewExt};
        use wry::WebViewExtUnix;

        let wk = webview.webview();
        if let Some(ctx) = wk.context() {
            ctx.set_cache_model(CacheModel::DocumentViewer);
        }
        if let Some(settings) = wk.settings() {
            settings.set_enable_page_cache(false);
            settings.set_enable_webgl(false);
            settings.set_enable_webaudio(false);
            settings.set_enable_mediasource(false);
            settings.set_enable_offline_web_application_cache(false);
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = webview;
    }
}

/// Disables multi-page back/forward DOM caching on content tabs so navigating
/// frees the previous page's memory immediately.
fn tune_content_webview(webview: &WebView) {
    #[cfg(target_os = "linux")]
    {
        use webkit2gtk::{SettingsExt, WebViewExt};
        use wry::WebViewExtUnix;

        let wk = webview.webview();
        if let Some(settings) = wk.settings() {
            settings.set_enable_page_cache(false);
            settings.set_enable_offline_web_application_cache(false);
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = webview;
    }
}
