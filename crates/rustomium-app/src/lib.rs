//! Rustomium desktop browser GUI and headless CLI application.
//!
//! The application crate unifies every Rustomium subsystem behind
//! [`AppController`]: tab and workspace management, the ad/tracker shield,
//! `SQLite` persistence, Omnibox resolution, userscript injection, the AI
//! client, the typed UI IPC protocol, and the `Chrome DevTools Protocol`
//! dispatcher. The native desktop window is optional behind the `gui` feature
//! so headless and CI builds work without GTK/WebKit development headers.

#![forbid(unsafe_code)]

pub mod cli;
pub mod controller;
#[cfg(feature = "gui")]
pub mod gui;
#[cfg(all(feature = "gui", target_os = "linux"))]
pub(crate) mod native_chrome;

pub use cli::Cli;
pub use controller::AppController;
