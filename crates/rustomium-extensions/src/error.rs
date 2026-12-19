//! Error types for the Rustomium extensions engine.

use thiserror::Error;

/// Errors produced while parsing or loading userscripts and custom styles.
#[derive(Debug, Error)]
pub enum ExtensionError {
    /// A URL match pattern could not be parsed.
    #[error("invalid match pattern `{pattern}`: {reason}")]
    InvalidMatchPattern {
        /// The original pattern text.
        pattern: String,
        /// A human-readable explanation of why parsing failed.
        reason: String,
    },

    /// The `// ==UserScript==` metadata block was not found.
    #[error("userscript metadata header `// ==UserScript==` not found")]
    MissingMetadataHeader,

    /// The metadata block was opened but never closed.
    #[error("userscript metadata header is missing closing `// ==/UserScript==`")]
    UnterminatedMetadataHeader,

    /// The userscript did not provide a `@name` entry.
    #[error("userscript is missing required `@name` metadata")]
    MissingName,

    /// The userscript did not provide any `@match` entries.
    #[error("userscript is missing required `@match` metadata")]
    MissingMatches,

    /// The `@run-at` value is not one of the supported document phases.
    #[error("invalid `@run-at` value `{0}`")]
    InvalidRunAt(String),

    /// An extension with the requested id does not exist.
    #[error("extension not found: `{0}`")]
    NotFound(String),

    /// A file inside an extension directory could not be parsed.
    #[error("failed to load extension from `{path}`: {message}")]
    LoadFailed {
        /// Path of the offending extension file.
        path: String,
        /// Underlying parse error message.
        message: String,
    },

    /// An underlying filesystem operation failed.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}
