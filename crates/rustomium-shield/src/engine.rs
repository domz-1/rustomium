//! High-speed request evaluation engine.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use thiserror::Error;
use url::Url;

use crate::defaults::{DEFAULT_BLOCK_RULES, DEFAULT_TRACKING_PARAMS};
use crate::rules::FilterRule;

/// Errors returned by strict shield operations.
#[derive(Debug, Error)]
pub enum ShieldError {
    /// The request URL could not be parsed.
    #[error("invalid request URL: {0}")]
    InvalidUrl(#[from] url::ParseError),
}

/// Why a request was blocked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockReason {
    /// A hosts-file style domain rule matched.
    HostsDomain,
    /// An `EasyList` `||domain^` anchor matched.
    DomainAnchor,
    /// A substring path or URL rule matched.
    PathSubstring,
}

/// The outcome of evaluating one request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShieldDecision {
    /// The request may proceed.
    Allow {
        /// The URL after HTTPS upgrading and tracking parameter removal.
        cleaned_url: String,
        /// Whether the URL scheme was upgraded from `http` to `https`.
        upgraded_https: bool,
        /// How many tracking query parameters were removed.
        stripped_params: usize,
    },
    /// The request must be blocked.
    Block {
        /// The category of rule that matched.
        reason: BlockReason,
        /// The canonical form of the matching rule.
        matched_rule: String,
    },
}

/// Aggregate shield counters.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShieldStats {
    /// Total requests blocked by the shield.
    pub blocked_requests: u64,
    /// Total requests upgraded from `http` to `https`.
    pub upgraded_https: u64,
    /// Total tracking query parameters removed from allowed requests.
    pub stripped_params: u64,
}

/// A fast, regex-free ad and tracker blocking engine with HTTPS upgrading.
///
/// Domain rules are stored in [`HashSet`]s and matched by checking the request
/// host and each of its parent domains, which costs one hash lookup per label.
#[derive(Debug, Clone)]
pub struct ShieldEngine {
    enabled: bool,
    https_upgrade: bool,
    hosts_domains: HashSet<String>,
    domain_anchors: HashSet<String>,
    exceptions: HashSet<String>,
    path_substrings: Vec<String>,
    tracking_params: HashSet<String>,
    site_allowlist: HashSet<String>,
    stats: ShieldStats,
    site_blocked: HashMap<String, u64>,
}

impl Default for ShieldEngine {
    fn default() -> Self {
        Self::with_defaults()
    }
}

impl ShieldEngine {
    /// Creates an engine preloaded with [`DEFAULT_BLOCK_RULES`].
    #[must_use]
    pub fn with_defaults() -> Self {
        let mut engine = Self::empty();
        for rule in DEFAULT_BLOCK_RULES {
            let _ = engine.add_rule_str(rule);
        }
        engine
    }

    /// Creates an engine with no blocking rules but default tracking
    /// parameters and HTTPS upgrading enabled.
    #[must_use]
    pub fn empty() -> Self {
        let tracking_params = DEFAULT_TRACKING_PARAMS
            .iter()
            .map(|param| (*param).to_ascii_lowercase())
            .collect();

        Self {
            enabled: true,
            https_upgrade: true,
            hosts_domains: HashSet::new(),
            domain_anchors: HashSet::new(),
            exceptions: HashSet::new(),
            path_substrings: Vec::new(),
            tracking_params,
            site_allowlist: HashSet::new(),
            stats: ShieldStats::default(),
            site_blocked: HashMap::new(),
        }
    }

    /// Adds one filter rule. Returns `true` when a new rule was inserted.
    #[must_use]
    pub fn add_rule_str(&mut self, rule: &str) -> bool {
        let mut added = false;
        for parsed in FilterRule::parse_all(rule) {
            added |= self.add_parsed_rule(parsed);
        }
        added
    }

    /// Loads every rule in a multi-line filter list.
    ///
    /// Returns the number of newly inserted rules.
    #[must_use]
    pub fn load_rule_list(&mut self, text: &str) -> usize {
        let mut added = 0;
        for line in text.lines() {
            for parsed in FilterRule::parse_all(line) {
                if self.add_parsed_rule(parsed) {
                    added += 1;
                }
            }
        }
        added
    }

    /// Enables or disables the shield.
    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    /// Returns whether the shield is currently enabled.
    #[must_use]
    pub const fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Enables or disables automatic `http` to `https` upgrading.
    pub fn set_https_upgrade(&mut self, enabled: bool) {
        self.https_upgrade = enabled;
    }

    /// Returns whether automatic HTTPS upgrading is enabled.
    #[must_use]
    pub const fn https_upgrade_enabled(&self) -> bool {
        self.https_upgrade
    }

    /// Allows every request initiated by `host` and its subdomains.
    pub fn add_site_allowlist(&mut self, host: &str) {
        if let Some(host) = normalize_lookup_host(host) {
            self.site_allowlist.insert(host);
        }
    }

    /// Removes a previously added site allowlist entry.
    pub fn remove_site_allowlist(&mut self, host: &str) {
        if let Some(host) = normalize_lookup_host(host) {
            self.site_allowlist.remove(&host);
        }
    }

    /// Returns aggregate shield statistics.
    #[must_use]
    pub const fn stats(&self) -> &ShieldStats {
        &self.stats
    }

    /// Returns how many requests were blocked for `host`.
    ///
    /// Requests are attributed to `page_host` when supplied; otherwise they are
    /// attributed to the request's own host.
    #[must_use]
    pub fn site_stats(&self, host: &str) -> u64 {
        normalize_lookup_host(host)
            .and_then(|host| self.site_blocked.get(&host).copied())
            .unwrap_or(0)
    }

    /// Evaluates a request URL.
    ///
    /// Invalid URLs are allowed through unchanged so that malformed input can
    /// never crash the network path. Use [`Self::try_evaluate`] for strict
    /// parsing.
    #[must_use]
    pub fn evaluate(&mut self, request_url: &str, page_host: Option<&str>) -> ShieldDecision {
        let Ok(url) = Url::parse(request_url) else {
            return allow_unchanged(request_url);
        };
        self.evaluate_parsed(&url, request_url, page_host)
    }

    /// Evaluates a request URL, returning an error when it cannot be parsed.
    ///
    /// # Errors
    ///
    /// Returns [`ShieldError::InvalidUrl`] if `request_url` is not a valid URL.
    pub fn try_evaluate(
        &mut self,
        request_url: &str,
        page_host: Option<&str>,
    ) -> Result<ShieldDecision, ShieldError> {
        let url = Url::parse(request_url)?;
        Ok(self.evaluate_parsed(&url, request_url, page_host))
    }

    fn add_parsed_rule(&mut self, rule: FilterRule) -> bool {
        match rule {
            FilterRule::HostsDomain { host } => self.hosts_domains.insert(host),
            FilterRule::DomainAnchor { host } => self.domain_anchors.insert(host),
            FilterRule::Exception { host } => self.exceptions.insert(host),
            FilterRule::PathSubstring { pattern } => {
                if self.path_substrings.contains(&pattern) {
                    false
                } else {
                    self.path_substrings.push(pattern);
                    true
                }
            }
        }
    }

    fn evaluate_parsed(
        &mut self,
        url: &Url,
        original: &str,
        page_host: Option<&str>,
    ) -> ShieldDecision {
        if !self.enabled {
            return allow_unchanged(original);
        }

        let request_host = url.host_str().and_then(normalize_lookup_host);
        let page_site = page_host.and_then(normalize_lookup_host);

        if page_site
            .as_deref()
            .is_some_and(|site| matches_domain_set(&self.site_allowlist, site))
        {
            return allow_unchanged(original);
        }

        let host_excepted = request_host
            .as_deref()
            .is_some_and(|host| matches_domain_set(&self.exceptions, host));

        if !host_excepted {
            if let Some(host) = request_host.as_deref()
                && let Some((reason, matched_rule)) = self.match_domain(host)
            {
                return self.block(reason, matched_rule, page_site.as_deref(), Some(host));
            }

            if let Some(matched_rule) = self.match_path(original) {
                return self.block(
                    BlockReason::PathSubstring,
                    matched_rule.to_string(),
                    page_site.as_deref(),
                    request_host.as_deref(),
                );
            }
        }

        self.allow(url, original, request_host.as_deref())
    }

    fn match_domain(&self, host: &str) -> Option<(BlockReason, String)> {
        if let Some(matched) = find_matching_domain(&self.domain_anchors, host) {
            return Some((BlockReason::DomainAnchor, format!("||{matched}^")));
        }

        find_matching_domain(&self.hosts_domains, host)
            .map(|matched| (BlockReason::HostsDomain, matched.to_string()))
    }

    fn match_path(&self, request_url: &str) -> Option<&str> {
        if self.path_substrings.is_empty() {
            return None;
        }

        let lower = request_url.to_ascii_lowercase();
        self.path_substrings
            .iter()
            .find(|pattern| lower.contains(pattern.as_str()))
            .map(String::as_str)
    }

    fn allow(&mut self, url: &Url, original: &str, request_host: Option<&str>) -> ShieldDecision {
        let (mut cleaned_url, stripped_params) = self.strip_tracking_params(original);

        let mut upgraded_https = false;
        if self.https_upgrade
            && url.scheme() == "http"
            && !request_host.is_none_or(is_local_host)
            && let Some((scheme, rest)) = cleaned_url.split_once("://")
            && scheme.eq_ignore_ascii_case("http")
        {
            cleaned_url = format!("https://{rest}");
            upgraded_https = true;
        }

        if stripped_params > 0 {
            self.stats.stripped_params = self
                .stats
                .stripped_params
                .saturating_add(u64::try_from(stripped_params).unwrap_or(u64::MAX));
        }
        if upgraded_https {
            self.stats.upgraded_https = self.stats.upgraded_https.saturating_add(1);
        }

        ShieldDecision::Allow {
            cleaned_url,
            upgraded_https,
            stripped_params,
        }
    }

    fn strip_tracking_params(&self, original: &str) -> (String, usize) {
        let (before_fragment, fragment) = original
            .split_once('#')
            .map_or((original, None), |(before, fragment)| {
                (before, Some(fragment))
            });
        let Some((prefix, raw_query)) = before_fragment.split_once('?') else {
            return (original.to_string(), 0);
        };

        let mut kept_pairs = Vec::new();
        let mut stripped_params = 0_usize;
        for pair in raw_query.split('&') {
            let name = pair.split('=').next().unwrap_or(pair);
            if self.is_tracking_param(name) {
                stripped_params += 1;
            } else {
                kept_pairs.push(pair);
            }
        }

        if stripped_params == 0 {
            return (original.to_string(), 0);
        }

        let mut cleaned = String::with_capacity(original.len());
        cleaned.push_str(prefix);
        if !kept_pairs.is_empty() {
            cleaned.push('?');
            cleaned.push_str(&kept_pairs.join("&"));
        }
        if let Some(fragment) = fragment {
            cleaned.push('#');
            cleaned.push_str(fragment);
        }

        (cleaned, stripped_params)
    }

    fn block(
        &mut self,
        reason: BlockReason,
        matched_rule: String,
        page_site: Option<&str>,
        request_host: Option<&str>,
    ) -> ShieldDecision {
        self.stats.blocked_requests = self.stats.blocked_requests.saturating_add(1);

        if let Some(site) = page_site.or(request_host) {
            let count = self.site_blocked.entry(site.to_string()).or_insert(0);
            *count = count.saturating_add(1);
        }

        ShieldDecision::Block {
            reason,
            matched_rule,
        }
    }

    fn is_tracking_param(&self, name: &str) -> bool {
        let lower = name.to_ascii_lowercase();
        lower.starts_with("utm_") || self.tracking_params.contains(&lower)
    }
}

fn allow_unchanged(request_url: &str) -> ShieldDecision {
    ShieldDecision::Allow {
        cleaned_url: request_url.to_string(),
        upgraded_https: false,
        stripped_params: 0,
    }
}

fn find_matching_domain<'a>(rules: &'a HashSet<String>, host: &str) -> Option<&'a str> {
    if rules.is_empty() {
        return None;
    }

    let mut remaining = host;
    loop {
        if let Some(matched) = rules.get(remaining) {
            return Some(matched.as_str());
        }

        let index = remaining.find('.')?;
        remaining = &remaining[index + 1..];
    }
}

fn matches_domain_set(rules: &HashSet<String>, host: &str) -> bool {
    find_matching_domain(rules, host).is_some()
}

fn normalize_lookup_host(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.contains("://")
        && let Ok(url) = Url::parse(trimmed)
    {
        return url.host_str().and_then(normalize_lookup_host);
    }

    let trimmed = trimmed.trim_end_matches('.');
    if trimmed.is_empty() {
        return None;
    }

    let lower = trimmed.to_ascii_lowercase();
    let host = if let Some(rest) = lower.strip_prefix('[') {
        rest.split_once(']').map_or(rest, |(inside, _)| inside)
    } else if lower.matches(':').count() == 1 {
        lower
            .split_once(':')
            .map_or(lower.as_str(), |(host, _)| host)
    } else {
        lower.as_str()
    };

    if host.is_empty() {
        None
    } else {
        Some(host.to_string())
    }
}

fn is_local_host(host: &str) -> bool {
    let normalized = host.trim_end_matches('.').to_ascii_lowercase();
    let host = normalized
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
        .unwrap_or(normalized.as_str());

    let suffix = host.rsplit_once('.').map(|(_, suffix)| suffix);
    host == "localhost"
        || host == "127.0.0.1"
        || host == "::1"
        || suffix == Some("local")
        || suffix == Some("internal")
}

#[cfg(test)]
mod tests {
    use super::{BlockReason, ShieldDecision, ShieldEngine, ShieldStats};

    fn allowed(decision: ShieldDecision) -> (String, bool, usize) {
        match decision {
            ShieldDecision::Allow {
                cleaned_url,
                upgraded_https,
                stripped_params,
            } => (cleaned_url, upgraded_https, stripped_params),
            ShieldDecision::Block {
                reason,
                matched_rule,
            } => panic!("expected allow, got block {reason:?} by {matched_rule}"),
        }
    }

    fn blocked(decision: ShieldDecision) -> (BlockReason, String) {
        match decision {
            ShieldDecision::Block {
                reason,
                matched_rule,
            } => (reason, matched_rule),
            ShieldDecision::Allow { cleaned_url, .. } => {
                panic!("expected block, got allow of {cleaned_url}")
            }
        }
    }

    #[test]
    fn default_rules_block_major_ad_and_tracker_domains() {
        let mut engine = ShieldEngine::with_defaults();
        let urls = [
            "https://doubleclick.net/ad.js",
            "https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js",
            "https://www.google-analytics.com/collect",
            "https://www.googletagmanager.com/gtm.js",
            "https://connect.facebook.net/en_US/fbevents.js",
            "https://static.hotjar.com/c/hotjar.js",
            "https://api.mixpanel.com/track",
            "https://cdn.segment.io/analytics.js",
            "https://cdn.taboola.com/libtrc/loader.js",
            "https://widgets.outbrain.com/outbrain.js",
            "https://ib.adnxs.com/seg",
            "https://static.criteo.net/js/ld/publishertag.js",
            "https://sb.scorecardresearch.com/beacon.js",
        ];

        for url in urls {
            let (reason, _) = blocked(engine.evaluate(url, Some("https://news.example.com")));
            assert_eq!(
                reason,
                BlockReason::DomainAnchor,
                "unexpected reason for {url}"
            );
        }
    }

    #[test]
    fn hosts_rules_block_exact_domain_and_all_subdomains() {
        let mut engine = ShieldEngine::empty();
        assert!(engine.add_rule_str("0.0.0.0 doubleclick.net"));

        for url in [
            "https://doubleclick.net/ad.js",
            "https://ads.doubleclick.net/pixel",
            "https://a.b.doubleclick.net/pixel",
        ] {
            let (reason, rule) = blocked(engine.evaluate(url, None));
            assert_eq!(reason, BlockReason::HostsDomain);
            assert_eq!(rule, "doubleclick.net");
        }

        assert!(matches!(
            engine.evaluate("https://example.com/", None),
            ShieldDecision::Allow { .. }
        ));
    }

    #[test]
    fn plain_domain_rules_block_subdomains() {
        let mut engine = ShieldEngine::empty();
        assert!(engine.add_rule_str("tracker.example.com"));

        let (reason, rule) =
            blocked(engine.evaluate("https://cdn.tracker.example.com/pixel", None));
        assert_eq!(reason, BlockReason::HostsDomain);
        assert_eq!(rule, "tracker.example.com");
    }

    #[test]
    fn easylist_anchor_rules_block_domain_and_subdomains() {
        let mut engine = ShieldEngine::empty();
        assert!(engine.add_rule_str("||googlesyndication.com^"));

        let (reason, rule) = blocked(engine.evaluate(
            "https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js",
            None,
        ));
        assert_eq!(reason, BlockReason::DomainAnchor);
        assert_eq!(rule, "||googlesyndication.com^");
    }

    #[test]
    fn exception_rules_allow_domain_and_subdomains() {
        let mut engine = ShieldEngine::empty();
        assert!(engine.add_rule_str("||ads.example.com^"));
        assert!(engine.add_rule_str("@@||allowed-ads.example.com^"));

        assert!(matches!(
            engine.evaluate("https://ads.example.com/banner.js", None),
            ShieldDecision::Block { .. }
        ));

        for url in [
            "https://allowed-ads.example.com/banner.js",
            "https://cdn.allowed-ads.example.com/banner.js",
        ] {
            assert!(matches!(
                engine.evaluate(url, None),
                ShieldDecision::Allow { .. }
            ));
        }
    }

    #[test]
    fn per_site_allowlist_bypasses_blocking_for_subdomains() {
        let mut engine = ShieldEngine::empty();
        assert!(engine.add_rule_str("||doubleclick.net^"));

        assert!(matches!(
            engine.evaluate(
                "https://doubleclick.net/ad.js",
                Some("https://news.example.com")
            ),
            ShieldDecision::Block { .. }
        ));

        engine.add_site_allowlist("example.com");
        assert!(matches!(
            engine.evaluate(
                "https://doubleclick.net/ad.js",
                Some("https://news.example.com")
            ),
            ShieldDecision::Allow { .. }
        ));

        engine.remove_site_allowlist("example.com");
        assert!(matches!(
            engine.evaluate(
                "https://doubleclick.net/ad.js",
                Some("https://news.example.com")
            ),
            ShieldDecision::Block { .. }
        ));
    }

    #[test]
    fn tracking_parameters_are_stripped_while_other_parameters_survive() {
        let mut engine = ShieldEngine::empty();
        let (cleaned_url, upgraded, stripped) = allowed(engine.evaluate(
            "https://example.com/article?id=42&utm_source=newsletter&utm_medium=email\
             &fbclid=abc&gclid=xyz&page=2",
            None,
        ));

        assert_eq!(cleaned_url, "https://example.com/article?id=42&page=2");
        assert!(!upgraded);
        assert_eq!(stripped, 4);
    }

    #[test]
    fn utm_prefix_and_default_tracking_params_are_removed() {
        let mut engine = ShieldEngine::empty();
        let (cleaned_url, _, stripped) = allowed(engine.evaluate(
            "https://example.com/?utm_custom=one&mc_cid=two&mc_eid=three&keep=yes",
            None,
        ));

        assert_eq!(cleaned_url, "https://example.com/?keep=yes");
        assert_eq!(stripped, 3);
    }

    #[test]
    fn removing_every_parameter_drops_the_query_marker() {
        let mut engine = ShieldEngine::empty();
        let (cleaned_url, _, stripped) =
            allowed(engine.evaluate("https://example.com/page?utm_source=a&fbclid=b", None));

        assert_eq!(cleaned_url, "https://example.com/page");
        assert_eq!(stripped, 2);
    }

    #[test]
    fn stripping_preserves_raw_encoding_and_parameter_order() {
        let mut engine = ShieldEngine::empty();
        let (cleaned_url, _, stripped) =
            allowed(engine.evaluate("https://example.com/?b=2&utm_source=x&a=a%20b&flag", None));

        assert_eq!(cleaned_url, "https://example.com/?b=2&a=a%20b&flag");
        assert_eq!(stripped, 1);
    }

    #[test]
    fn https_upgrade_rewrites_http_urls() {
        let mut engine = ShieldEngine::empty();
        let (cleaned_url, upgraded, stripped) =
            allowed(engine.evaluate("http://example.com/path?q=1", None));

        assert_eq!(cleaned_url, "https://example.com/path?q=1");
        assert!(upgraded);
        assert_eq!(stripped, 0);
    }

    #[test]
    fn https_upgrade_preserves_url_shape_and_fragment() {
        let mut engine = ShieldEngine::empty();
        let (cleaned_url, upgraded, _) = allowed(engine.evaluate("http://example.com#top", None));

        assert_eq!(cleaned_url, "https://example.com#top");
        assert!(upgraded);
    }

    #[test]
    fn https_upgrade_exempts_local_hosts() {
        let mut engine = ShieldEngine::empty();
        for url in [
            "http://localhost:3000/app",
            "http://127.0.0.1/health",
            "http://[::1]/status",
            "http://router.local/admin",
            "http://service.internal/api",
        ] {
            let (cleaned_url, upgraded, stripped) = allowed(engine.evaluate(url, None));
            assert_eq!(cleaned_url, url, "local URL was rewritten");
            assert!(!upgraded, "local URL was upgraded");
            assert_eq!(stripped, 0);
        }
    }

    #[test]
    fn https_upgrade_can_be_disabled() {
        let mut engine = ShieldEngine::empty();
        assert!(engine.https_upgrade_enabled());
        engine.set_https_upgrade(false);
        assert!(!engine.https_upgrade_enabled());

        let (cleaned_url, upgraded, _) = allowed(engine.evaluate("http://example.com/x", None));
        assert_eq!(cleaned_url, "http://example.com/x");
        assert!(!upgraded);
    }

    #[test]
    fn disabled_shield_bypasses_blocking_and_cleaning() {
        let mut engine = ShieldEngine::empty();
        assert!(engine.add_rule_str("||doubleclick.net^"));

        assert!(engine.is_enabled());
        assert!(matches!(
            engine.evaluate("http://doubleclick.net/ad.js?utm_source=x", None),
            ShieldDecision::Block { .. }
        ));

        engine.set_enabled(false);
        assert!(!engine.is_enabled());

        let (cleaned_url, upgraded, stripped) =
            allowed(engine.evaluate("http://doubleclick.net/ad.js?utm_source=x", None));
        assert_eq!(cleaned_url, "http://doubleclick.net/ad.js?utm_source=x");
        assert!(!upgraded);
        assert_eq!(stripped, 0);
    }

    #[test]
    fn stats_track_blocked_upgraded_and_stripped_requests() {
        let mut engine = ShieldEngine::empty();
        assert!(engine.add_rule_str("||doubleclick.net^"));

        let _ = engine.evaluate(
            "https://doubleclick.net/a.js",
            Some("https://news.example.com"),
        );
        let _ = engine.evaluate(
            "https://ads.doubleclick.net/b.js",
            Some("https://news.example.com"),
        );
        let _ = engine.evaluate("http://example.com/", None);
        let _ = engine.evaluate(
            "https://example.com/?utm_source=a&utm_medium=b&keep=1",
            None,
        );

        assert_eq!(
            engine.stats(),
            &ShieldStats {
                blocked_requests: 2,
                upgraded_https: 1,
                stripped_params: 2,
            }
        );
        assert_eq!(engine.site_stats("news.example.com"), 2);
        assert_eq!(engine.site_stats("unknown.example.com"), 0);
    }

    #[test]
    fn site_stats_fall_back_to_request_host_without_page_host() {
        let mut engine = ShieldEngine::empty();
        assert!(engine.add_rule_str("||doubleclick.net^"));

        let _ = engine.evaluate("https://doubleclick.net/a.js", None);
        assert_eq!(engine.site_stats("doubleclick.net"), 1);
    }

    #[test]
    fn path_substring_rules_block_tracking_scripts() {
        let mut engine = ShieldEngine::empty();
        for rule in ["/analytics.js", "/gtag/js", "/pixel.gif"] {
            assert!(engine.add_rule_str(rule));
        }

        for (url, expected) in [
            (
                "https://cdn.example.com/js/analytics.js?v=1",
                "/analytics.js",
            ),
            ("https://www.example.com/gtag/js?id=G-1", "/gtag/js"),
            ("https://img.example.com/pixel.gif?x=1", "/pixel.gif"),
        ] {
            let (reason, rule) = blocked(engine.evaluate(url, None));
            assert_eq!(reason, BlockReason::PathSubstring);
            assert_eq!(rule, expected);
        }

        assert!(matches!(
            engine.evaluate("https://example.com/article.js", None),
            ShieldDecision::Allow { .. }
        ));
    }

    #[test]
    fn load_rule_list_ignores_comments_blanks_and_duplicates() {
        let mut engine = ShieldEngine::empty();
        let added = engine.load_rule_list(
            "! comment\n\n# hosts comment\n0.0.0.0 a.example.com b.example.com\n\
             ||c.example.com^\n@@||d.example.com^\n/track.js\n0.0.0.0 a.example.com\n",
        );

        assert_eq!(added, 5);
        assert!(matches!(
            engine.evaluate("https://a.example.com/", None),
            ShieldDecision::Block { .. }
        ));
        assert!(matches!(
            engine.evaluate("https://b.example.com/", None),
            ShieldDecision::Block { .. }
        ));
        assert!(matches!(
            engine.evaluate("https://c.example.com/", None),
            ShieldDecision::Block { .. }
        ));
        assert!(matches!(
            engine.evaluate("https://d.example.com/", None),
            ShieldDecision::Allow { .. }
        ));
        assert!(matches!(
            engine.evaluate("https://example.com/track.js", None),
            ShieldDecision::Block { .. }
        ));
    }

    #[test]
    fn invalid_urls_are_allowed_unchanged_and_strict_mode_errors() {
        let mut engine = ShieldEngine::empty();
        let (cleaned_url, upgraded, stripped) = allowed(engine.evaluate("not a url", None));
        assert_eq!(cleaned_url, "not a url");
        assert!(!upgraded);
        assert_eq!(stripped, 0);
        assert_eq!(engine.stats(), &ShieldStats::default());

        assert!(engine.try_evaluate("not a url", None).is_err());
    }

    #[test]
    fn already_https_urls_are_not_counted_as_upgrades() {
        let mut engine = ShieldEngine::empty();
        let (cleaned_url, upgraded, _) = allowed(engine.evaluate("https://example.com/x", None));
        assert_eq!(cleaned_url, "https://example.com/x");
        assert!(!upgraded);
        assert_eq!(engine.stats().upgraded_https, 0);
    }
}
