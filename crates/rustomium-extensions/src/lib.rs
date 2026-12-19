//! Userscripts and custom CSS injection engine for Rustomium.
//!
//! The crate provides a small, dependency-light engine for:
//! - parsing standard `// ==UserScript==` metadata headers,
//! - evaluating Chrome-style URL match patterns,
//! - storing, enabling, and removing extensions,
//! - selecting matching CSS/JS for a page, and
//! - building a safe JavaScript bundle for injection into a `WebView`.
//!
//! # Example
//!
//! ```
//! use rustomium_extensions::{ExtensionRegistry, RunAt};
//!
//! let mut registry = ExtensionRegistry::new();
//! let id = registry
//!     .install_custom_css("Dark", "https://example.com/*", "body { background: #111; }")
//!     .expect("valid pattern");
//!
//! let bundle = registry.build_injection_bundle("https://example.com/", RunAt::DocumentStart);
//! assert!(bundle.contains("document.createElement('style')"));
//! assert!(registry.get(&id).is_some());
//! ```

#![forbid(unsafe_code)]

mod error;
mod manifest;
mod matcher;
mod registry;
mod userscript;

pub use error::ExtensionError;
pub use manifest::{
    chrome_web_store_crx_url, extract_crx_to_dir, is_chrome_extension_id,
    parse_chrome_extension_dir, parse_chrome_web_store_id,
};
pub use matcher::MatchPattern;
pub use registry::{ExtensionRegistry, PageInjection};
pub use userscript::{RunAt, UserScript, parse_userscript};
