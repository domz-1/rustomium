//! Error types for `rustomium-core`.

use thiserror::Error;
use url::ParseError;

use crate::ids::ProfileId;

/// Errors produced by core browser operations.
#[derive(Debug, Error)]
pub enum CoreError {
    /// A URL could not be parsed.
    #[error("invalid URL: {0}")]
    InvalidUrl(#[from] ParseError),
    /// JSON serialization or deserialization failed.
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    /// User input was rejected.
    #[error("invalid input: {0}")]
    InvalidInput(String),
    /// A lookup referenced a profile that does not exist.
    #[error("profile not found: {0}")]
    ProfileNotFound(ProfileId),
    /// A settings value was rejected.
    #[error("settings error: {0}")]
    Settings(String),
}

#[cfg(test)]
mod tests {
    use url::Url;

    use super::CoreError;
    use crate::ids::ProfileId;

    #[test]
    fn invalid_input_error_displays_message() {
        let error = CoreError::InvalidInput("empty scheme".to_owned());
        assert_eq!(error.to_string(), "invalid input: empty scheme");
    }

    #[test]
    fn url_parse_errors_convert_into_core_error() {
        let parse_error = Url::parse("not a url").expect_err("invalid URL must fail to parse");
        let error = CoreError::from(parse_error);
        assert!(error.to_string().starts_with("invalid URL: "));
    }

    #[test]
    fn profile_not_found_mentions_profile_id() {
        let id = ProfileId::new();
        let error = CoreError::ProfileNotFound(id);
        assert_eq!(error.to_string(), format!("profile not found: {id}"));
    }
}
