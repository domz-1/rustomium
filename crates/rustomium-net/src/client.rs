//! Shield-aware asynchronous HTTP client.

use std::sync::Arc;
use std::time::Duration;

use rustomium_shield::{ShieldDecision, ShieldEngine};
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;
use url::Url;

use crate::error::NetError;

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
const DEFAULT_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_REDIRECTS: usize = 10;

/// A fully buffered HTTP response returned by [`NetClient::fetch`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FetchResponse {
    /// The final URL after redirects, HTTPS upgrades, and tracking stripping.
    pub final_url: String,
    /// The HTTP status code.
    pub status: u16,
    /// The `Content-Type` response header, when present and valid UTF-8.
    pub content_type: Option<String>,
    /// The raw response body bytes.
    pub body: Vec<u8>,
    /// Whether the shield upgraded the request from `http` to `https`.
    pub upgraded_https: bool,
    /// How many tracking query parameters the shield removed.
    pub stripped_params: usize,
}

/// A request that the shield allowed through after URL cleaning.
#[derive(Debug)]
pub(crate) struct AllowedRequest {
    pub(crate) cleaned_url: String,
    pub(crate) upgraded_https: bool,
    pub(crate) stripped_params: usize,
}

/// An asynchronous HTTP client that evaluates every request through the
/// Rustomium Shield before any network I/O occurs.
///
/// The client strips tracking parameters and upgrades `http` URLs to `https`
/// according to the shared [`ShieldEngine`] rules. Blocked requests never
/// leave the process.
#[derive(Debug, Clone)]
pub struct NetClient {
    client: reqwest::Client,
    shield: Arc<Mutex<ShieldEngine>>,
}

impl NetClient {
    /// Creates a client that owns the supplied [`ShieldEngine`].
    ///
    /// # Errors
    ///
    /// Returns [`NetError::Http`] if the underlying `reqwest` client cannot be
    /// constructed.
    pub fn new(shield: ShieldEngine) -> Result<Self, NetError> {
        Self::with_shared_shield(Arc::new(Mutex::new(shield)))
    }

    /// Creates a client that shares a [`ShieldEngine`] with other subsystems.
    ///
    /// # Errors
    ///
    /// Returns [`NetError::Http`] if the underlying `reqwest` client cannot be
    /// constructed.
    pub fn with_shared_shield(shield: Arc<Mutex<ShieldEngine>>) -> Result<Self, NetError> {
        let client = reqwest::Client::builder()
            .user_agent(concat!("Rustomium/", env!("CARGO_PKG_VERSION")))
            .redirect(reqwest::redirect::Policy::limited(MAX_REDIRECTS))
            .timeout(DEFAULT_TIMEOUT)
            .connect_timeout(DEFAULT_CONNECT_TIMEOUT)
            .build()?;

        Ok(Self { client, shield })
    }

    /// Evaluates a request through the shared shield without performing any
    /// network I/O.
    pub async fn check_request(&self, url: &str, page_host: Option<&str>) -> ShieldDecision {
        let mut shield = self.shield.lock().await;
        shield.evaluate(url, page_host)
    }

    /// Fetches a URL after evaluating it through the shield.
    ///
    /// The request is rejected with [`NetError::BlockedByShield`] before any
    /// network call is made when the shield blocks it. Allowed requests use
    /// the cleaned URL with HTTPS upgrades and tracking parameters removed.
    ///
    /// # Errors
    ///
    /// Returns [`NetError::InvalidUrl`] when `url` cannot be parsed,
    /// [`NetError::BlockedByShield`] when the shield blocks the request, or
    /// [`NetError::Http`] when the HTTP request or body read fails.
    pub async fn fetch(
        &self,
        url: &str,
        page_host: Option<&str>,
    ) -> Result<FetchResponse, NetError> {
        let allowed = self.authorize(url, page_host).await?;
        let response = self.send_cleaned(&allowed.cleaned_url).await?;
        let final_url = response.url().to_string();
        let status = response.status().as_u16();
        let content_type = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned);
        let body = response.bytes().await?.to_vec();

        Ok(FetchResponse {
            final_url,
            status,
            content_type,
            body,
            upgraded_https: allowed.upgraded_https,
            stripped_params: allowed.stripped_params,
        })
    }

    /// Fetches a URL and decodes the response body as UTF-8, replacing invalid
    /// sequences with `U+FFFD`.
    ///
    /// # Errors
    ///
    /// Returns the same errors as [`Self::fetch`].
    pub async fn fetch_text(
        &self,
        url: &str,
        page_host: Option<&str>,
    ) -> Result<(FetchResponse, String), NetError> {
        let response = self.fetch(url, page_host).await?;
        let text = String::from_utf8_lossy(&response.body).into_owned();
        Ok((response, text))
    }

    /// Applies the shield to a request and returns its cleaned URL metadata.
    pub(crate) async fn authorize(
        &self,
        url: &str,
        page_host: Option<&str>,
    ) -> Result<AllowedRequest, NetError> {
        let _ = Url::parse(url)?;
        let decision = {
            let mut shield = self.shield.lock().await;
            shield.evaluate(url, page_host)
        };

        match decision {
            ShieldDecision::Allow {
                cleaned_url,
                upgraded_https,
                stripped_params,
            } => {
                tracing::debug!(
                    url = %cleaned_url,
                    upgraded_https,
                    stripped_params,
                    "network request allowed by shield"
                );
                Ok(AllowedRequest {
                    cleaned_url,
                    upgraded_https,
                    stripped_params,
                })
            }
            ShieldDecision::Block {
                reason,
                matched_rule,
            } => {
                tracing::debug!(url = %url, ?reason, rule = %matched_rule, "network request blocked by shield");
                Err(NetError::BlockedByShield {
                    url: url.to_owned(),
                    reason,
                    rule: matched_rule,
                })
            }
        }
    }

    /// Sends a request to a URL already validated by the shield.
    pub(crate) async fn send_cleaned(
        &self,
        cleaned_url: &str,
    ) -> Result<reqwest::Response, NetError> {
        Ok(self.client.get(cleaned_url).send().await?)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use rustomium_shield::{BlockReason, ShieldDecision, ShieldEngine};
    use tokio::sync::Mutex as AsyncMutex;

    use super::NetClient;
    use crate::error::NetError;
    use crate::test_util::spawn_static_server;

    #[tokio::test]
    async fn check_request_blocks_known_tracker_domains() {
        let client = NetClient::new(ShieldEngine::with_defaults()).expect("client builds");

        let decision = client
            .check_request(
                "https://ad.doubleclick.net/pixel?utm_source=news",
                Some("https://news.example.com"),
            )
            .await;

        assert!(matches!(
            decision,
            ShieldDecision::Block {
                reason: BlockReason::DomainAnchor,
                ..
            }
        ));
    }

    #[tokio::test]
    async fn check_request_upgrades_https_and_strips_tracking_params() {
        let client = NetClient::new(ShieldEngine::empty()).expect("client builds");

        let decision = client
            .check_request(
                "http://example.com/path?id=1&utm_source=news&fbclid=abc#top",
                None,
            )
            .await;

        match decision {
            ShieldDecision::Allow {
                cleaned_url,
                upgraded_https,
                stripped_params,
            } => {
                assert_eq!(cleaned_url, "https://example.com/path?id=1#top");
                assert!(upgraded_https);
                assert_eq!(stripped_params, 2);
            }
            other @ ShieldDecision::Block { .. } => panic!("expected allow, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn check_request_leaves_clean_https_urls_untouched() {
        let client = NetClient::new(ShieldEngine::empty()).expect("client builds");

        let decision = client
            .check_request("https://example.com/article?page=2", None)
            .await;

        match decision {
            ShieldDecision::Allow {
                cleaned_url,
                upgraded_https,
                stripped_params,
            } => {
                assert_eq!(cleaned_url, "https://example.com/article?page=2");
                assert!(!upgraded_https);
                assert_eq!(stripped_params, 0);
            }
            other @ ShieldDecision::Block { .. } => panic!("expected allow, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn fetch_blocked_by_shield_makes_no_http_request() {
        let server = spawn_static_server("should never be sent", "text/plain").await;
        let mut shield = ShieldEngine::empty();
        assert!(shield.add_rule_str("/blocked"));
        let client = NetClient::new(shield).expect("client builds");
        let url = server.url("/blocked?utm_source=tracker");

        let error = client
            .fetch(&url, None)
            .await
            .expect_err("request is blocked");

        match error {
            NetError::BlockedByShield {
                url: blocked_url,
                reason,
                rule,
            } => {
                assert_eq!(blocked_url, url);
                assert_eq!(reason, BlockReason::PathSubstring);
                assert_eq!(rule, "/blocked");
            }
            other => panic!("expected BlockedByShield, got {other:?}"),
        }
        assert_eq!(server.connection_count(), 0);
        assert_eq!(server.request_targets(), Vec::<String>::new());
    }

    #[tokio::test]
    async fn fetch_rejects_invalid_urls_without_http() {
        let client = NetClient::new(ShieldEngine::empty()).expect("client builds");

        let error = client
            .fetch("not a valid url", None)
            .await
            .expect_err("invalid URL fails");

        assert!(matches!(error, NetError::InvalidUrl(_)));
    }

    #[tokio::test]
    async fn fetch_local_mock_server_returns_status_type_and_body() {
        let body = "hello rustomium";
        let server = spawn_static_server(body, "text/plain; charset=utf-8").await;
        let client = NetClient::new(ShieldEngine::empty()).expect("client builds");
        let url = server.url("/hello");

        let response = client.fetch(&url, None).await.expect("fetch succeeds");

        assert_eq!(response.final_url, url);
        assert_eq!(response.status, 200);
        assert_eq!(
            response.content_type.as_deref(),
            Some("text/plain; charset=utf-8")
        );
        assert_eq!(response.body, body.as_bytes());
        assert!(!response.upgraded_https);
        assert_eq!(response.stripped_params, 0);
        assert_eq!(server.request_targets(), vec!["/hello".to_owned()]);
    }

    #[tokio::test]
    async fn fetch_applies_tracking_stripping_before_sending_request() {
        let server = spawn_static_server("ok", "text/plain").await;
        let client = NetClient::new(ShieldEngine::empty()).expect("client builds");
        let original = server.url("/article?id=42&utm_source=news&fbclid=abc&page=2");

        let response = client.fetch(&original, None).await.expect("fetch succeeds");

        assert_eq!(response.stripped_params, 2);
        assert!(!response.upgraded_https);
        assert_eq!(response.final_url, server.url("/article?id=42&page=2"));
        assert_eq!(
            server.request_targets(),
            vec!["/article?id=42&page=2".to_owned()]
        );
    }

    #[tokio::test]
    async fn fetch_text_decodes_response_body() {
        let body = "plain text body";
        let server = spawn_static_server(body, "text/plain").await;
        let client = NetClient::new(ShieldEngine::empty()).expect("client builds");

        let (response, text) = client
            .fetch_text(&server.url("/text"), None)
            .await
            .expect("fetch_text succeeds");

        assert_eq!(response.status, 200);
        assert_eq!(response.content_type.as_deref(), Some("text/plain"));
        assert_eq!(text, body);
        assert_eq!(response.body, body.as_bytes());
    }

    #[tokio::test]
    async fn client_sends_rustomium_user_agent() {
        let server = spawn_static_server("ok", "text/plain").await;
        let client = NetClient::new(ShieldEngine::empty()).expect("client builds");

        let _response = client
            .fetch(&server.url("/agent"), None)
            .await
            .expect("fetch succeeds");

        let raw = server.first_request().expect("request was recorded");
        let lower = raw.to_ascii_lowercase();
        assert!(
            lower.contains("user-agent: rustomium/"),
            "unexpected request headers: {raw}"
        );
    }

    #[tokio::test]
    async fn shared_shield_state_is_used_and_updated_by_client() {
        let shared = Arc::new(AsyncMutex::new(ShieldEngine::empty()));
        let client = NetClient::with_shared_shield(Arc::clone(&shared)).expect("client builds");

        let allowed = client
            .check_request("http://example.com/a?utm_source=news", None)
            .await;
        assert!(matches!(allowed, ShieldDecision::Allow { .. }));
        assert_eq!(shared.lock().await.stats().upgraded_https, 1);
        assert_eq!(shared.lock().await.stats().stripped_params, 1);

        {
            let mut shield = shared.lock().await;
            assert!(shield.add_rule_str("||doubleclick.net^"));
        }

        let error = client
            .fetch(
                "https://doubleclick.net/ad.js",
                Some("https://news.example.com"),
            )
            .await
            .expect_err("shared rule blocks request");
        assert!(matches!(error, NetError::BlockedByShield { .. }));
        let stats = shared.lock().await.stats().clone();
        assert_eq!(stats.blocked_requests, 1);
    }
}
