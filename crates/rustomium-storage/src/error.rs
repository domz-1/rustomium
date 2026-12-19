//! Error types for the storage engine.

use thiserror::Error;

/// Errors returned by [`crate::BrowserStore`] operations.
#[derive(Debug, Error)]
pub enum StorageError {
    /// An underlying `SQLite` error.
    #[error("sqlite error: {0}")]
    Sqlite(#[from] rusqlite::Error),

    /// A JSON serialization or deserialization error.
    #[error("serialization error: {0}")]
    Serialization(#[from] serde_json::Error),

    /// Stored or supplied data is invalid.
    #[error("invalid data: {0}")]
    InvalidData(String),
}
