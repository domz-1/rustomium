//! Native desktop window backed by `tao` and a `wry` web view.

use std::{cell::RefCell, rc::Rc};

use anyhow::anyhow;
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoop},
    window::WindowBuilder,
};
use wry::{WebView, WebViewBuilder, http::Request};

use crate::controller::AppController;

/// Opens the native Rustomium window and runs the desktop event loop.
///
/// The window loads the embedded browser chrome shell, routes `window.ipc`
/// messages through [`AppController::handle_ipc_json`], pushes state updates
/// back with `window.__rustomiumRender`, injects matching userscripts on
/// navigation, and persists the session when the window closes.
///
/// # Errors
///
/// Returns an error when the window or web view cannot be created or the
/// embedded shell cannot be rendered.
pub fn run(controller: AppController) -> anyhow::Result<()> {
    let event_loop = EventLoop::new();
    let window = WindowBuilder::new()
        .with_title("Rustomium")
        .with_inner_size(LogicalSize::new(1280.0, 860.0))
        .build(&event_loop)
        .map_err(|error| anyhow!("failed to create Rustomium window: {error}"))?;

    let controller = Rc::new(RefCell::new(controller));
    let webview_slot: Rc<RefCell<Option<WebView>>> = Rc::new(RefCell::new(None));

    let shell_html = {
        let controller = controller.borrow();
        rustomium_ui::render_shell_html(&controller.snapshot())
            .map_err(|error| anyhow!("failed to render browser shell: {error}"))?
    };

    let ipc_controller = Rc::clone(&controller);
    let ipc_webview = Rc::clone(&webview_slot);
    let navigation_controller = Rc::clone(&controller);
    let navigation_webview = Rc::clone(&webview_slot);

    let builder = WebViewBuilder::new()
        .with_html(shell_html)
        .with_ipc_handler(move |request: Request<String>| {
            let result = ipc_controller
                .borrow_mut()
                .handle_ipc_json(request.body().as_str());
            match result {
                Ok(snapshot_json) => {
                    let script = format!("window.__rustomiumRender({snapshot_json});");
                    if let Some(webview) = ipc_webview.borrow().as_ref()
                        && let Err(error) = webview.evaluate_script(&script)
                    {
                        tracing::warn!(%error, "failed to push UI snapshot to webview");
                    }
                }
                Err(error) => {
                    tracing::error!(%error, "failed to handle webview IPC command");
                }
            }
        })
        .with_navigation_handler(move |url: String| {
            let bundle = navigation_controller.borrow().injections_for_url(&url);
            if !bundle.is_empty()
                && let Some(webview) = navigation_webview.borrow().as_ref()
                && let Err(error) = webview.evaluate_script(&bundle)
            {
                tracing::warn!(%error, %url, "failed to inject userscripts on navigation");
            }
            true
        });

    #[cfg(target_os = "linux")]
    let webview = {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;

        let container = window
            .default_vbox()
            .ok_or_else(|| anyhow!("Rustomium window does not expose a GTK container"))?;
        builder
            .build_gtk(container)
            .map_err(|error| anyhow!("failed to create webview: {error}"))?
    };

    #[cfg(not(target_os = "linux"))]
    let webview = builder
        .build(&window)
        .map_err(|error| anyhow!("failed to create webview: {error}"))?;

    let initial_script = controller.borrow().injections_for_active_tab();
    if !initial_script.is_empty()
        && let Err(error) = webview.evaluate_script(&initial_script)
    {
        tracing::warn!(%error, "failed to inject userscripts into initial page");
    }

    *webview_slot.borrow_mut() = Some(webview);

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        if let Event::WindowEvent {
            event: WindowEvent::CloseRequested,
            ..
        } = event
        {
            let save_result = controller.borrow().save_session_if_persistent();
            if let Err(error) = save_result {
                tracing::error!(%error, "failed to save session while closing window");
            }
            *control_flow = ControlFlow::Exit;
        }
    })
}
