//! Error types for the Rustomium browser chrome UI crate.

use thiserror::Error;

/// Errors produced while parsing IPC messages or rendering UI assets.
#[derive(Debug, Error)]
pub enum UiError {
    /// Raw IPC `JSON` could not be deserialized into a [`crate::UiCommand`].
    #[error("invalid IPC JSON: {0}")]
    InvalidIpcJson(#[source] serde_json::Error),

    /// A [`crate::UiStateSnapshot`] could not be serialized to `JSON`.
    #[error("failed to serialize UI snapshot: {0}")]
    Serialization(#[source] serde_json::Error),

    /// The embedded shell template does not contain the state injection marker.
    #[error("shell template is missing placeholder: {0}")]
    MissingPlaceholder(&'static str),
}
