#![forbid(unsafe_code)]

//! Modern Rustomium browser chrome UI assets and typed IPC protocol.
//!
//! This crate defines the typed `JSON` IPC contract between the `WebView` chrome
//! shell and the Rust backend, plus the embedded, self-contained `HTML`/`CSS`/`JS`
//! shell with zero external network requests.
//!
//! - [`UiCommand`] is sent from the `WebView` to Rust.
//! - [`UiStateSnapshot`] is sent from Rust to the `WebView`.
//! - [`render_shell_html`] injects the initial snapshot into [`CHROME_SHELL_HTML`].

pub mod assets;
pub mod error;
pub mod ipc;

pub use assets::{CHROME_SHELL_HTML, STATE_PLACEHOLDER, render_shell_html};
pub use error::UiError;
pub use ipc::{
    AiAction, ExtensionSummary, OmniboxSuggestion, PasswordSummary, RamSummary, ShieldSummary,
    SidePanel, SuggestionSource, TabSummary, UiCommand, UiStateSnapshot, parse_command,
    serialize_snapshot,
};
