//! Error types for the built-in AI sidebar client.

use thiserror::Error;

/// Errors produced while sending prompts to an AI provider.
#[derive(Debug, Error)]
pub enum AiError {
    /// An `OpenAI`-compatible provider requires an API key that was not supplied.
    #[error("missing API key: set the configured environment variable or call `with_api_key`")]
    MissingApiKey,

    /// The HTTP request could not be completed.
    #[error("HTTP request failed: {0}")]
    Http(#[from] reqwest::Error),

    /// The provider answered with a non-success HTTP status.
    #[error("AI provider returned status {status}: {body}")]
    ProviderError {
        /// HTTP status code returned by the provider.
        status: u16,
        /// Response body returned by the provider.
        body: String,
    },

    /// The provider response could not be parsed into the expected shape.
    #[error("invalid AI provider response: {0}")]
    InvalidResponse(String),

    /// The prompt or request input was empty.
    #[error("prompt must not be empty")]
    EmptyPrompt,
}
