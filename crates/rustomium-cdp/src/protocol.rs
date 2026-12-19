//! JSON-RPC message types and standard error codes for the `Chrome DevTools Protocol`.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// JSON-RPC parse error code (`-32700`).
pub const PARSE_ERROR: i32 = -32700;
/// JSON-RPC invalid request code (`-32600`).
pub const INVALID_REQUEST: i32 = -32600;
/// JSON-RPC method not found code (`-32601`).
pub const METHOD_NOT_FOUND: i32 = -32601;
/// JSON-RPC invalid params code (`-32602`).
pub const INVALID_PARAMS: i32 = -32602;
/// JSON-RPC internal error code (`-32603`).
pub const INTERNAL_ERROR: i32 = -32603;

fn empty_object() -> Value {
    Value::Object(Map::new())
}

/// A JSON-RPC request sent to the CDP dispatcher.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CdpRequest {
    /// Numeric request identifier echoed in the response.
    pub id: u64,
    /// CDP method name, for example `Browser.getVersion`.
    pub method: String,
    /// Method parameters; defaults to an empty JSON object when omitted.
    #[serde(default = "empty_object")]
    pub params: Value,
}

/// A JSON-RPC error object returned inside a [`CdpResponse`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CdpErrorObject {
    /// Standard JSON-RPC error code.
    pub code: i32,
    /// Human-readable error message.
    pub message: String,
    /// Optional structured error details.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

impl CdpErrorObject {
    /// Creates an error object with no extra data.
    #[must_use]
    pub fn new(code: i32, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            data: None,
        }
    }
}

impl From<rustomium_core::CoreError> for CdpErrorObject {
    fn from(error: rustomium_core::CoreError) -> Self {
        Self::new(INTERNAL_ERROR, error.to_string())
    }
}

/// A JSON-RPC response returned by the CDP dispatcher.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CdpResponse {
    /// Request identifier this response belongs to.
    pub id: u64,
    /// Successful result payload, when the request succeeded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    /// Error payload, when the request failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<CdpErrorObject>,
}

impl CdpResponse {
    /// Builds a successful response.
    #[must_use]
    pub fn ok(id: u64, result: impl Into<Value>) -> Self {
        Self {
            id,
            result: Some(result.into()),
            error: None,
        }
    }

    /// Builds an error response.
    #[must_use]
    pub fn err(id: u64, code: i32, message: impl Into<String>) -> Self {
        Self {
            id,
            result: None,
            error: Some(CdpErrorObject::new(code, message)),
        }
    }
}

/// A CDP event queued by the dispatcher for the transport layer to deliver.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CdpEvent {
    /// Event method name, for example `Page.frameNavigated`.
    pub method: String,
    /// Event payload.
    #[serde(default = "empty_object")]
    pub params: Value,
}

impl CdpEvent {
    /// Creates an event with the given method and params.
    #[must_use]
    pub fn new(method: impl Into<String>, params: Value) -> Self {
        Self {
            method: method.into(),
            params,
        }
    }
}
