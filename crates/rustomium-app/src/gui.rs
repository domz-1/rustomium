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
use rustomium_core::{TabId, TabLayout};
use rustomium_tabs::now_unix_timestamp;
use rustomium_ui::{SidePanel, UiCommand, UiStateSnapshot, parse_command, serialize_snapshot};
use tao::{
    event::{Event, StartCause, WindowEvent},
    event_loop::{ControlFlow, EventLoop},
    window::{Window, WindowBuilder},
};
use wry::{
    Rect, WebView, WebViewBuilder,
    dpi::{LogicalPosition, LogicalSize},
    http::Request,
};

use crate::controller::AppController;

/// How often the GUI checks for idle tabs eligible for RAM hibernation.
const IDLE_CHECK_INTERVAL: Duration = Duration::from_secs(30);

/// Height of the horizontal title bar.
const TITLEBAR_HEIGHT: f64 = 32.0;

/// Height of the horizontal tab strip.
const TABSTRIP_HEIGHT: f64 = 42.0;

/// Height of the main Chrome toolbar.
const TOOLBAR_HEIGHT: f64 = 46.0;

/// Height of the bookmarks bar.
const BOOKMARKS_BAR_HEIGHT: f64 = 34.0;

/// Extra top inset that keeps the find bar visible above web content.
const FIND_BAR_INSET: f64 = 52.0;

/// Width of the right-side panel overlay.
const SIDE_PANEL_WIDTH: f64 = 372.0;

/// Width of the vertical tab rail at wide, medium, and narrow breakpoints.
const SIDEBAR_WIDTH_WIDE: f64 = 256.0;
const SIDEBAR_WIDTH_MEDIUM: f64 = 216.0;
const SIDEBAR_WIDTH_NARROW: f64 = 172.0;

/// Script injected into the shell that notifies Rust when modal overlays open.
const MODAL_OBSERVER_SCRIPT: &str = r"
(function () {
  function isModalOpen() {
    var palette = document.getElementById('palette');
    var workspace = document.getElementById('workspace-modal');
    return Boolean(
      (palette && palette.classList.contains('open')) ||
      (workspace && workspace.classList.contains('open'))
    );
  }
  window.addEventListener('DOMContentLoaded', function () {
    window.__rustomiumModalOpen = isModalOpen();
    var observer = new MutationObserver(function () {
      var open = isModalOpen();
      if (open === window.__rustomiumModalOpen) return;
      window.__rustomiumModalOpen = open;
      if (window.ipc && typeof window.ipc.postMessage === 'function') {
        window.ipc.postMessage(JSON.stringify({
          type: 'run_command_palette',
          command_id: open ? '__rustomium_modal_open' : '__rustomium_modal_close'
        }));
      }
    });
    observer.observe(document.body, {
      subtree: true,
      attributes: true,
      attributeFilter: ['class']
    });
  });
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

/// Computed bounds of the content viewport inside the window.
#[derive(Clone, Copy)]
struct ContentLayout {
    left: f64,
    top: f64,
    width: f64,
    height: f64,
}

impl ContentLayout {
    fn from_snapshot(snapshot: &UiStateSnapshot, metrics: WindowMetrics) -> Self {
        let width = metrics.width.max(1.0);
        let height = metrics.height.max(1.0);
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
        let top = titlebar + tabstrip + TOOLBAR_HEIGHT + bookmarks + find_inset;
        let right = if snapshot.open_panel == SidePanel::None {
            0.0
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

    fn rect(&self) -> Rect {
        Self::rect_with(self.left, self.top, self.width, self.height)
    }

    fn primary_rect(&self, ratio: f64) -> Rect {
        let width = (self.width * ratio).clamp(1.0, self.width);
        Self::rect_with(self.left, self.top, width, self.height)
    }

    fn secondary_rect(&self, ratio: f64) -> Rect {
        let width = (self.width * (1.0 - ratio)).clamp(1.0, self.width);
        Self::rect_with(self.left + self.width - width, self.top, width, self.height)
    }

    fn rect_with(left: f64, top: f64, width: f64, height: f64) -> Rect {
        Rect {
            position: LogicalPosition::new(left, top).into(),
            size: LogicalSize::new(width, height).into(),
        }
    }
}

fn full_window_rect(metrics: WindowMetrics) -> Rect {
    Rect {
        position: LogicalPosition::new(0.0, 0.0).into(),
        size: LogicalSize::new(metrics.width.max(1.0), metrics.height.max(1.0)).into(),
    }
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
            let fixed = gtk::Fixed::new();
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
}

/// Shared state driving the shell, active content views, and their layout.
struct GuiState {
    controller: Rc<RefCell<AppController>>,
    shell: Rc<RefCell<Option<WebView>>>,
    content: Rc<RefCell<ContentMap>>,
    surface: WebViewSurface,
    window: Rc<Window>,
    metrics: Cell<WindowMetrics>,
    modal_open: Cell<bool>,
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
        let snapshot_result = {
            let controller = self.controller.borrow();
            serialize_snapshot(&controller.snapshot())
        };
        match snapshot_result {
            Ok(snapshot_json) => self.push_snapshot_json(&snapshot_json),
            Err(error) => tracing::warn!(%error, "failed to serialize UI snapshot for shell"),
        }
    }

    fn handle_ipc(&self, raw_json: &str) {
        let parsed = parse_command(raw_json);
        if let Ok(UiCommand::RunCommandPalette { command_id }) = &parsed {
            match command_id.as_str() {
                "__rustomium_modal_open" => {
                    self.modal_open.set(true);
                    self.sync();
                    return;
                }
                "__rustomium_modal_close" => {
                    self.modal_open.set(false);
                    self.sync();
                    return;
                }
                _ => {}
            }
        }

        let result = self.controller.borrow_mut().handle_ipc_json(raw_json);
        match result {
            Ok(snapshot_json) => {
                self.push_snapshot_json(&snapshot_json);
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

    fn sync(&self) {
        let snapshot = self.controller.borrow().snapshot();
        let metrics = self.metrics.get();

        if let Some(shell) = self.shell.borrow().as_ref()
            && let Err(error) = shell.set_bounds(full_window_rect(metrics))
        {
            tracing::warn!(%error, "failed to resize shell webview");
        }

        let layout = ContentLayout::from_snapshot(&snapshot, metrics);
        let hide_content = self.modal_open.get() || snapshot.open_panel != SidePanel::None;

        let mut live_urls: HashMap<TabId, String> = HashMap::new();
        let mut visible: Vec<(TabId, String, Rect)> = Vec::new();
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
                        visible.push((split.primary, url.clone(), layout.primary_rect(ratio)));
                    }
                    if let Some(url) = live_urls.get(&split.secondary) {
                        visible.push((split.secondary, url.clone(), layout.secondary_rect(ratio)));
                    }
                } else if let Some(tab_id) = controller.active_tab_id()
                    && let Some(url) = live_urls.get(&tab_id)
                {
                    visible.push((tab_id, url.clone(), layout.rect()));
                }
            }
        }

        let mut content = self.content.borrow_mut();
        content.retain(|tab_id, _| live_urls.contains_key(tab_id));

        for entry in content.values() {
            if let Some(webview) = entry.slot.borrow().as_ref()
                && let Err(error) = webview.set_visible(false)
            {
                tracing::warn!(%error, "failed to hide inactive content webview");
            }
        }

        for (tab_id, url, rect) in &visible {
            if let Some(entry) = content.get_mut(tab_id) {
                let slot = Rc::clone(&entry.slot);
                if let Some(webview) = slot.borrow().as_ref() {
                    if let Err(error) = webview.set_bounds(*rect) {
                        tracing::warn!(%error, "failed to position content webview");
                    }
                    if let Err(error) = webview.set_visible(true) {
                        tracing::warn!(%error, "failed to show content webview");
                    }
                }
                continue;
            }

            match self.create_content_view(url, *rect, &snapshot) {
                Ok(entry) => {
                    content.insert(*tab_id, entry);
                }
                Err(error) => {
                    tracing::warn!(%error, %url, "failed to create content webview");
                }
            }
        }
    }

    fn create_content_view(
        &self,
        url: &str,
        rect: Rect,
        snapshot: &UiStateSnapshot,
    ) -> anyhow::Result<ContentEntry> {
        let slot: ContentSlot = Rc::new(RefCell::new(None));
        let weak_slot = Rc::downgrade(&slot);
        let navigation_controller = Rc::clone(&self.controller);

        let builder = WebViewBuilder::new()
            .with_url(url)
            .with_bounds(rect)
            .with_navigation_handler(move |navigated_url: String| {
                let bundle = navigation_controller
                    .borrow()
                    .injections_for_url(&navigated_url);
                if !bundle.is_empty()
                    && let Some(slot) = weak_slot.upgrade()
                    && let Some(webview) = slot.borrow().as_ref()
                    && let Err(error) = webview.evaluate_script(&bundle)
                {
                    tracing::warn!(
                        %error,
                        %navigated_url,
                        "failed to inject userscripts on navigation"
                    );
                }
                true
            });

        let webview = self.surface.build(builder, &self.window)?;

        let initial_bundle = self.controller.borrow().injections_for_url(url);
        if !initial_bundle.is_empty()
            && let Err(error) = webview.evaluate_script(&initial_bundle)
        {
            tracing::warn!(%error, %url, "failed to inject userscripts into new page");
        }
        if let Err(error) = webview.zoom(snapshot.zoom_level) {
            tracing::warn!(%error, "failed to apply zoom to new content webview");
        }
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
        let mut content = self.content.borrow_mut();
        let Some(entry) = content.get_mut(&tab_id) else {
            return;
        };
        if entry.current_url == url {
            return;
        }
        let slot = Rc::clone(&entry.slot);
        let load_result = slot.borrow().as_ref().map(|webview| webview.load_url(url));
        match load_result {
            Some(Ok(())) => {
                url.clone_into(&mut entry.current_url);
            }
            Some(Err(error)) => {
                tracing::warn!(%error, %url, "failed to load URL in content webview");
            }
            None => {}
        }
    }

    fn apply_command_effects(&self, command: &UiCommand, snapshot: &UiStateSnapshot) {
        match command {
            UiCommand::SetZoom { .. }
            | UiCommand::ZoomIn
            | UiCommand::ZoomOut
            | UiCommand::ZoomReset => {
                let level = snapshot.zoom_level;
                self.with_active_content(snapshot, |webview| {
                    if let Err(error) = webview.zoom(level) {
                        tracing::warn!(%error, "failed to apply zoom to content webview");
                    }
                });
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
            _ => {}
        }
    }
}

/// Opens the native Rustomium window and runs the desktop event loop.
///
/// The window hosts a full-size shell `WebView` plus one child `WebView` per
/// active content tab, handles Chrome actions on the live page, and persists
/// the session when the window closes.
///
/// # Errors
///
/// Returns an error when the window, shell webview, or GTK host container
/// cannot be created.
pub fn run(controller: AppController) -> anyhow::Result<()> {
    let event_loop = EventLoop::new();
    let window = Rc::new(
        WindowBuilder::new()
            .with_title("Rustomium")
            .with_inner_size(LogicalSize::new(1280.0, 860.0))
            .build(&event_loop)
            .map_err(|error| anyhow!("failed to create Rustomium window: {error}"))?,
    );
    let surface = WebViewSurface::new(&window)?;
    let metrics = Cell::new(WindowMetrics::current(&window));

    let state = Rc::new(GuiState {
        controller: Rc::new(RefCell::new(controller)),
        shell: Rc::new(RefCell::new(None)),
        content: Rc::new(RefCell::new(HashMap::new())),
        surface,
        window: Rc::clone(&window),
        metrics,
        modal_open: Cell::new(false),
    });

    let shell_html = {
        let controller = state.controller.borrow();
        rustomium_ui::render_shell_html(&controller.snapshot())
            .map_err(|error| anyhow!("failed to render browser shell: {error}"))?
    };

    let shell_builder = WebViewBuilder::new()
        .with_html(shell_html)
        .with_bounds(full_window_rect(state.metrics.get()))
        .with_initialization_script(MODAL_OBSERVER_SCRIPT)
        .with_ipc_handler({
            let state = Rc::clone(&state);
            move |request: Request<String>| state.handle_ipc(request.body().as_str())
        })
        .with_navigation_handler(|_url: String| true);

    let shell_webview = state.surface.build(shell_builder, &state.window)?;
    *state.shell.borrow_mut() = Some(shell_webview);
    state.sync();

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
                state
                    .metrics
                    .set(WindowMetrics::from_physical(size, window.scale_factor()));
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

fn reader_mode_script(enabled: bool) -> String {
    READER_MODE_SCRIPT.replace("__ENABLED__", if enabled { "true" } else { "false" })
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
