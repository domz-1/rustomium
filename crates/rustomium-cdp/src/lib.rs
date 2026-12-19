//! `Chrome DevTools Protocol` (CDP) JSON-RPC types and deterministic local dispatcher.
//!
//! The crate models CDP requests, responses, and events as safe Rust types and
//! routes supported methods through a pluggable [`CdpBackend`]. It tracks which
//! domains (`Network`, `Page`, `Runtime`, `DOM`) are enabled and queues
//! outbound events such as `Page.frameNavigated` for a transport layer to send.
//!
//! # Example
//!
//! ```
//! use rustomium_cdp::{CdpDispatcher, MockCdpBackend};
//!
//! let mut dispatcher = CdpDispatcher::new(MockCdpBackend::new());
//! let response = dispatcher.handle_json(
//!     r#"{"id":1,"method":"Browser.getVersion"}"#,
//! );
//! assert!(response.contains("\"protocolVersion\""));
//! ```
//!
//! Supported methods:
//! - `Browser.getVersion`
//! - `Target.getTargets`
//! - `Page.enable`, `Page.navigate`
//! - `Runtime.enable`, `Runtime.evaluate`
//! - `DOM.enable`, `DOM.getDocument`
//! - `Network.enable`, `Network.disable`

#![forbid(unsafe_code)]

pub mod dispatcher;
pub mod domains;
pub mod protocol;

#[cfg(test)]
mod tests;

pub use dispatcher::{CdpDispatcher, CdpDomain};
pub use domains::{
    BrowserVersion, CdpBackend, DomNodeSummary, EvaluateParams, EvaluateResult, MockCdpBackend,
    NavigateParams, NavigateResult, TargetInfo,
};
pub use protocol::{
    CdpErrorObject, CdpEvent, CdpRequest, CdpResponse, INTERNAL_ERROR, INVALID_PARAMS,
    INVALID_REQUEST, METHOD_NOT_FOUND, PARSE_ERROR,
};
