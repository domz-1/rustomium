//! Smart Omnibox input resolution.
//!
//! The resolver distinguishes three kinds of input: fully qualified URLs, bare
//! hosts (domains, `localhost`, and IP literals), and free-form search queries.

use std::net::{Ipv4Addr, Ipv6Addr};

use serde::{Deserialize, Serialize};
use url::Url;

/// Search engine used when Omnibox input is not a URL.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SearchEngine {
    /// Google search.
    #[default]
    Google,
    /// `DuckDuckGo` search.
    #[serde(rename = "duckduckgo")]
    DuckDuckGo,
    /// Kagi search.
    Kagi,
    /// A user-defined search engine.
    Custom {
        /// Human-readable engine name.
        name: String,
        /// URL template containing `{query}` (or `{}`) as the placeholder.
        query_template: String,
    },
}

impl SearchEngine {
    /// Returns the human-readable engine name.
    #[must_use]
    pub fn name(&self) -> &str {
        match self {
            Self::Google => "Google",
            Self::DuckDuckGo => "DuckDuckGo",
            Self::Kagi => "Kagi",
            Self::Custom { name, .. } => name,
        }
    }

    /// Returns the URL template used to build search URLs.
    #[must_use]
    pub fn query_template(&self) -> &str {
        match self {
            Self::Google => "https://www.google.com/search?q={query}",
            Self::DuckDuckGo => "https://duckduckgo.com/?q={query}",
            Self::Kagi => "https://kagi.com/search?q={query}",
            Self::Custom { query_template, .. } => query_template,
        }
    }

    /// Builds a search URL for `query`, percent-encoding it into the template.
    ///
    /// A malformed custom template falls back to `about:blank` rather than
    /// panicking or producing an invalid navigation target.
    #[must_use]
    pub fn search_url(&self, query: &str) -> Url {
        let encoded = url_encode_query(query);
        let template = self.query_template();

        render_template(template, &encoded)
            .as_deref()
            .and_then(|candidate| Url::parse(candidate).ok())
            .unwrap_or_else(blank_url)
    }
}

/// The result of resolving an Omnibox input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolvedNavigation {
    /// Navigate directly to the given URL.
    Navigate(Url),
    /// Run a search for `query` using `engine`.
    Search {
        /// The raw query exactly as typed.
        query: String,
        /// The engine selected for the search.
        engine: SearchEngine,
        /// The fully encoded search URL.
        url: Url,
    },
}

impl ResolvedNavigation {
    /// Returns the URL to navigate to.
    #[must_use]
    pub fn url(&self) -> &Url {
        match self {
            Self::Navigate(url) | Self::Search { url, .. } => url,
        }
    }

    /// Returns `true` when the input was treated as a search query.
    #[must_use]
    pub fn is_search(&self) -> bool {
        matches!(self, Self::Search { .. })
    }

    /// Returns the search query, or `None` for direct navigations.
    #[must_use]
    pub fn search_query(&self) -> Option<&str> {
        match self {
            Self::Search { query, .. } => Some(query),
            Self::Navigate(_) => None,
        }
    }
}

/// Resolves Omnibox text into a navigation target or a search.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OmniboxResolver {
    search_engine: SearchEngine,
}

impl OmniboxResolver {
    /// Creates a resolver that searches with `search_engine`.
    #[must_use]
    pub fn new(search_engine: SearchEngine) -> Self {
        Self { search_engine }
    }

    /// Returns the configured search engine.
    #[must_use]
    pub fn search_engine(&self) -> &SearchEngine {
        &self.search_engine
    }

    /// Resolves `input` into a navigation or search result.
    ///
    /// Whitespace is trimmed before classification. Empty input resolves to a
    /// search for the empty string.
    #[must_use]
    pub fn resolve(&self, input: &str) -> ResolvedNavigation {
        let trimmed = input.trim();

        if let Some(url) = parse_explicit_url(trimmed) {
            return ResolvedNavigation::Navigate(url);
        }

        if let Some(url) = parse_bare_host(trimmed) {
            return ResolvedNavigation::Navigate(url);
        }

        self.search(trimmed)
    }

    fn search(&self, query: &str) -> ResolvedNavigation {
        ResolvedNavigation::Search {
            query: query.to_owned(),
            engine: self.search_engine.clone(),
            url: self.search_engine.search_url(query),
        }
    }
}

impl Default for OmniboxResolver {
    fn default() -> Self {
        Self::new(SearchEngine::default())
    }
}

/// Percent-encodes `query` for use in a URL query string.
///
/// Unreserved characters (`A-Z`, `a-z`, `0-9`, `-`, `_`, `.`, `~`) are kept
/// as-is, spaces become `%20`, and every other byte is encoded as uppercase
/// `%XX` over UTF-8.
#[must_use]
pub fn url_encode_query(query: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";

    let mut encoded = String::with_capacity(query.len());
    for byte in query.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            encoded.push(char::from(byte));
        } else if byte == b' ' {
            encoded.push_str("%20");
        } else {
            encoded.push('%');
            encoded.push(char::from(HEX[usize::from(byte >> 4)]));
            encoded.push(char::from(HEX[usize::from(byte & 0x0F)]));
        }
    }
    encoded
}

fn render_template(template: &str, encoded: &str) -> Option<String> {
    if let Some(prefix) = template.strip_suffix("{query}") {
        Some(format!("{prefix}{encoded}"))
    } else if let Some(prefix) = template.strip_suffix("{}") {
        Some(format!("{prefix}{encoded}"))
    } else if template.contains("{query}") {
        Some(template.replace("{query}", encoded))
    } else if template.contains("{}") {
        Some(template.replace("{}", encoded))
    } else {
        None
    }
}

fn blank_url() -> Url {
    Url::parse("about:blank").expect("the about:blank URL literal is valid")
}

fn parse_explicit_url(input: &str) -> Option<Url> {
    let lower = input.to_ascii_lowercase();
    let has_known_scheme = ["http://", "https://", "file://", "rustomium://", "about:"]
        .iter()
        .any(|prefix| lower.starts_with(prefix));

    if !has_known_scheme {
        return None;
    }

    Url::parse(input).ok()
}

fn parse_bare_host(input: &str) -> Option<Url> {
    if input.is_empty() || input.chars().any(char::is_whitespace) {
        return None;
    }

    let authority_end = input.find(['/', '?', '#']).unwrap_or(input.len());
    let authority = input.get(..authority_end)?;
    if authority.is_empty() {
        return None;
    }

    let (host, port) = split_authority(authority)?;
    if let Some(port) = port {
        validate_port(port)?;
    }

    let scheme = if is_loopback(host) { "http" } else { "https" };

    if host.contains(':') {
        if host.parse::<Ipv6Addr>().is_err() {
            return None;
        }
        let candidate = if authority.starts_with('[') {
            format!("{scheme}://{input}")
        } else {
            let rest = input.get(authority_end..)?;
            format!("{scheme}://[{authority}]{rest}")
        };
        return Url::parse(&candidate).ok();
    }

    if !is_valid_host(host) && !host.eq_ignore_ascii_case("localhost") {
        return None;
    }

    let candidate = format!("{scheme}://{input}");
    Url::parse(&candidate).ok()
}

fn split_authority(authority: &str) -> Option<(&str, Option<&str>)> {
    if let Some(rest) = authority.strip_prefix('[') {
        let (host, after) = rest.split_once(']')?;
        if after.is_empty() {
            Some((host, None))
        } else {
            Some((host, Some(after.strip_prefix(':')?)))
        }
    } else if authority.matches(':').count() > 1 {
        Some((authority, None))
    } else if let Some((host, port)) = authority.split_once(':') {
        Some((host, Some(port)))
    } else {
        Some((authority, None))
    }
}

fn validate_port(port: &str) -> Option<u16> {
    port.parse::<u16>().ok().filter(|port| *port > 0)
}

fn is_loopback(host: &str) -> bool {
    if host.eq_ignore_ascii_case("localhost") {
        return true;
    }
    if let Ok(ip) = host.parse::<Ipv4Addr>() {
        return ip.is_loopback();
    }
    if let Ok(ip) = host.parse::<Ipv6Addr>() {
        return ip.is_loopback();
    }
    false
}

fn is_valid_host(host: &str) -> bool {
    host.parse::<Ipv4Addr>().is_ok() || is_valid_hostname(host)
}

fn is_valid_hostname(host: &str) -> bool {
    let host = host.strip_suffix('.').unwrap_or(host);
    if host.is_empty() || host.len() > 253 {
        return false;
    }

    let labels: Vec<&str> = host.split('.').collect();
    if labels.len() < 2 {
        return false;
    }

    let Some(tld) = labels.last() else {
        return false;
    };
    if !is_valid_tld(tld) {
        return false;
    }

    labels.iter().all(|label| is_valid_label(label))
}

fn is_valid_tld(tld: &str) -> bool {
    (tld.len() >= 2 && tld.bytes().all(|byte| byte.is_ascii_alphabetic()))
        || (tld.starts_with("xn--") && tld.len() > 4)
}

fn is_valid_label(label: &str) -> bool {
    !label.is_empty()
        && label.len() <= 63
        && !label.starts_with('-')
        && !label.ends_with('-')
        && label
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
}

#[cfg(test)]
mod tests {
    use url::Url;

    use super::{OmniboxResolver, ResolvedNavigation, SearchEngine, url_encode_query};

    fn resolver() -> OmniboxResolver {
        OmniboxResolver::new(SearchEngine::DuckDuckGo)
    }

    fn navigate(input: &str) -> Url {
        match resolver().resolve(input) {
            ResolvedNavigation::Navigate(url) => url,
            ResolvedNavigation::Search { query, .. } => {
                panic!("expected navigation for {input:?}, got search for {query:?}")
            }
        }
    }

    fn search(input: &str) -> (String, SearchEngine, Url) {
        match resolver().resolve(input) {
            ResolvedNavigation::Search { query, engine, url } => (query, engine, url),
            ResolvedNavigation::Navigate(url) => {
                panic!("expected search for {input:?}, got navigation to {url}")
            }
        }
    }

    #[test]
    fn explicit_urls_keep_their_scheme() {
        assert_eq!(
            navigate("https://example.com/a?b=1").as_str(),
            "https://example.com/a?b=1"
        );
        assert_eq!(
            navigate("http://example.com").as_str(),
            "http://example.com/"
        );
        assert_eq!(
            navigate("file:///tmp/index.html").as_str(),
            "file:///tmp/index.html"
        );
        assert_eq!(
            navigate("rustomium://settings").as_str(),
            "rustomium://settings"
        );
        assert_eq!(navigate("about:blank").as_str(), "about:blank");
    }

    #[test]
    fn explicit_schemes_are_case_insensitive() {
        assert_eq!(
            navigate("HTTPS://EXAMPLE.COM").as_str(),
            "https://example.com/"
        );
    }

    #[test]
    fn bare_domains_default_to_https() {
        assert_eq!(navigate("example.com").as_str(), "https://example.com/");
        assert_eq!(
            navigate("sub.domain.org").as_str(),
            "https://sub.domain.org/"
        );
        assert_eq!(
            navigate("sub.domain.org/path?q=1").as_str(),
            "https://sub.domain.org/path?q=1"
        );
        assert_eq!(
            navigate("example.com:8443").as_str(),
            "https://example.com:8443/"
        );
    }

    #[test]
    fn localhost_defaults_to_http() {
        assert_eq!(navigate("localhost").as_str(), "http://localhost/");
        assert_eq!(
            navigate("localhost:3000").as_str(),
            "http://localhost:3000/"
        );
        assert_eq!(
            navigate("localhost:3000/app").as_str(),
            "http://localhost:3000/app"
        );
    }

    #[test]
    fn ipv4_loopback_defaults_to_http() {
        assert_eq!(navigate("127.0.0.1").as_str(), "http://127.0.0.1/");
        assert_eq!(
            navigate("127.0.0.1:8080").as_str(),
            "http://127.0.0.1:8080/"
        );
        assert_eq!(
            navigate("127.0.0.1:8080/health").as_str(),
            "http://127.0.0.1:8080/health"
        );
    }

    #[test]
    fn non_loopback_ipv4_defaults_to_https() {
        assert_eq!(navigate("192.168.1.10").as_str(), "https://192.168.1.10/");
    }

    #[test]
    fn ipv6_loopback_defaults_to_http() {
        assert_eq!(navigate("[::1]").as_str(), "http://[::1]/");
        assert_eq!(navigate("[::1]:8080").as_str(), "http://[::1]:8080/");
        assert_eq!(navigate("::1").as_str(), "http://[::1]/");
    }

    #[test]
    fn plain_words_become_searches() {
        let (query, engine, url) = search("rust programming");
        assert_eq!(query, "rust programming");
        assert_eq!(engine, SearchEngine::DuckDuckGo);
        assert_eq!(url.host_str(), Some("duckduckgo.com"));
        assert_eq!(
            url.query_pairs()
                .find(|(key, _)| key == "q")
                .map(|(_, value)| value.into_owned()),
            Some("rust programming".to_owned())
        );
    }

    #[test]
    fn search_queries_are_url_encoded() {
        let (query, _, url) = search("rust & c++? 100%");
        assert_eq!(query, "rust & c++? 100%");
        assert_eq!(
            url.query_pairs()
                .find(|(key, _)| key == "q")
                .map(|(_, value)| value.into_owned()),
            Some("rust & c++? 100%".to_owned())
        );
    }

    #[test]
    fn empty_input_becomes_an_empty_search() {
        let resolved = resolver().resolve("");
        assert!(resolved.is_search());
        assert_eq!(resolved.search_query(), Some(""));
        assert_eq!(resolved.url().host_str(), Some("duckduckgo.com"));
    }

    #[test]
    fn numeric_looking_input_is_not_a_domain() {
        assert!(resolver().resolve("3.14").is_search());
        assert!(resolver().resolve("1.5").is_search());
    }

    #[test]
    fn email_like_input_is_a_search() {
        assert!(resolver().resolve("user@example.com").is_search());
    }

    #[test]
    fn invalid_port_is_a_search() {
        assert!(resolver().resolve("example.com:99999").is_search());
        assert!(resolver().resolve("example.com:abc").is_search());
    }

    #[test]
    fn custom_engine_uses_its_template() {
        let engine = SearchEngine::Custom {
            name: "Brave".to_owned(),
            query_template: "https://search.brave.com/search?q={query}".to_owned(),
        };
        let resolved = OmniboxResolver::new(engine).resolve("hello world");

        let ResolvedNavigation::Search { engine, url, .. } = resolved else {
            panic!("expected a search result");
        };
        assert_eq!(engine.name(), "Brave");
        assert_eq!(url.host_str(), Some("search.brave.com"));
        assert_eq!(
            url.query_pairs()
                .find(|(key, _)| key == "q")
                .map(|(_, value)| value.into_owned()),
            Some("hello world".to_owned())
        );
    }

    #[test]
    fn custom_engine_supports_bare_placeholder() {
        let engine = SearchEngine::Custom {
            name: "Local".to_owned(),
            query_template: "https://search.local/?q={}".to_owned(),
        };
        let resolved = OmniboxResolver::new(engine).resolve("a b");

        assert_eq!(
            resolved
                .url()
                .query_pairs()
                .find(|(key, _)| key == "q")
                .map(|(_, value)| value.into_owned()),
            Some("a b".to_owned())
        );
    }

    #[test]
    fn malformed_custom_template_falls_back_to_about_blank() {
        let engine = SearchEngine::Custom {
            name: "Broken".to_owned(),
            query_template: "not a url".to_owned(),
        };
        let resolved = OmniboxResolver::new(engine).resolve("anything");

        assert_eq!(resolved.url().as_str(), "about:blank");
    }

    #[test]
    fn url_encode_query_handles_spaces_and_specials() {
        assert_eq!(url_encode_query("a b"), "a%20b");
        assert_eq!(url_encode_query("a&b=c"), "a%26b%3Dc");
        assert_eq!(url_encode_query("café"), "caf%C3%A9");
        assert_eq!(url_encode_query("safe-_.~"), "safe-_.~");
    }

    #[test]
    fn whitespace_is_trimmed_before_resolution() {
        assert_eq!(navigate("  example.com  ").as_str(), "https://example.com/");
    }
}
