//! Error types for the Rustomium network stack.

use rustomium_core::DownloadId;
use rustomium_shield::BlockReason;
use thiserror::Error;

/// Errors produced by the network client and download manager.
#[derive(Debug, Error)]
pub enum NetError {
    /// The request was blocked by the Rustomium Shield.
    #[error("request blocked by Rustomium Shield: {url} ({reason:?}, rule `{rule}`)")]
    BlockedByShield {
        /// The original request URL.
        url: String,
        /// The category of shield rule that matched.
        reason: BlockReason,
        /// The canonical form of the matching rule.
        rule: String,
    },

    /// The supplied URL could not be parsed.
    #[error("invalid URL: {0}")]
    InvalidUrl(#[from] url::ParseError),

    /// The underlying HTTP request failed.
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),

    /// A filesystem operation failed.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    /// The requested download is not tracked by the download manager.
    #[error("download not found: {0}")]
    DownloadNotFound(DownloadId),

    /// The download was cancelled.
    #[error("download cancelled")]
    Cancelled,
}

#[cfg(test)]
mod tests {
    use rustomium_core::DownloadId;
    use rustomium_shield::BlockReason;

    use super::NetError;

    #[test]
    fn blocked_error_display_includes_url_reason_and_rule() {
        let error = NetError::BlockedByShield {
            url: "https://doubleclick.net/ad.js".to_owned(),
            reason: BlockReason::DomainAnchor,
            rule: "||doubleclick.net^".to_owned(),
        };
        let message = error.to_string();
        assert!(message.contains("https://doubleclick.net/ad.js"));
        assert!(message.contains("DomainAnchor"));
        assert!(message.contains("||doubleclick.net^"));
    }

    #[test]
    fn not_found_and_cancelled_errors_display_context() {
        let id = DownloadId::new();
        let missing = NetError::DownloadNotFound(id);
        assert!(missing.to_string().contains(&id.to_string()));
        assert_eq!(NetError::Cancelled.to_string(), "download cancelled");
    }

    #[test]
    fn io_and_url_errors_convert_into_net_error() {
        let io_error = std::io::Error::other("disk full");
        let converted = NetError::from(io_error);
        assert!(matches!(converted, NetError::Io(_)));

        let parse_error = url::Url::parse("not a valid url").expect_err("URL must be invalid");
        let converted = NetError::from(parse_error);
        assert!(matches!(converted, NetError::InvalidUrl(_)));
    }
}
