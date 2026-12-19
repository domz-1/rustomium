//! Chrome- and userscript-style URL match pattern evaluation.

use std::fmt;

use url::Url;

use crate::error::ExtensionError;

/// A parsed match pattern such as `<all_urls>`, `*://*.youtube.com/*`, or
/// `https://example.com/watch*`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchPattern {
    raw: String,
    kind: PatternKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum PatternKind {
    AllUrls,
    Url {
        scheme: SchemePattern,
        host: HostPattern,
        path: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum SchemePattern {
    Any,
    Exact(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum HostPattern {
    Any,
    Exact(String),
    Subdomain(String),
}

impl MatchPattern {
    /// Parse a match pattern string.
    ///
    /// Supported forms:
    /// - `<all_urls>`
    /// - scheme wildcard `*://` or explicit schemes such as `http://` / `https://`
    /// - host wildcards `*`, `*.example.com`, or exact hosts `example.com`
    /// - path globs with `*`, for example `/*`, `/watch*`, `/api/*/v1`
    ///
    /// # Errors
    ///
    /// Returns [`ExtensionError::InvalidMatchPattern`] when the pattern is
    /// malformed or uses unsupported wildcard placement.
    pub fn parse(pattern: &str) -> Result<Self, ExtensionError> {
        let trimmed = pattern.trim();
        if trimmed.is_empty() {
            return Err(invalid_pattern(pattern, "pattern must not be empty"));
        }
        if trimmed == "<all_urls>" {
            return Ok(Self {
                raw: trimmed.to_owned(),
                kind: PatternKind::AllUrls,
            });
        }

        let Some((scheme_raw, remainder)) = trimmed.split_once("://") else {
            return Err(invalid_pattern(
                pattern,
                "expected `<all_urls>` or `scheme://host/path`",
            ));
        };

        let scheme = parse_scheme(pattern, scheme_raw)?;
        let Some((host_raw, path)) = remainder.split_once('/') else {
            return Err(invalid_pattern(pattern, "missing path starting with `/`"));
        };
        if host_raw.is_empty() {
            return Err(invalid_pattern(pattern, "host must not be empty"));
        }
        let path = format!("/{path}");
        let host = parse_host(pattern, host_raw)?;

        Ok(Self {
            raw: trimmed.to_owned(),
            kind: PatternKind::Url { scheme, host, path },
        })
    }

    /// Return `true` if `target_url` satisfies this pattern.
    ///
    /// Query strings and fragments are ignored; matching is performed over
    /// the scheme, host, and path components only. Invalid target URLs simply
    /// return `false`.
    #[must_use]
    pub fn matches(&self, target_url: &str) -> bool {
        let Ok(url) = Url::parse(target_url) else {
            return false;
        };

        match &self.kind {
            PatternKind::AllUrls => {
                matches!(
                    url.scheme(),
                    "http" | "https" | "ftp" | "file" | "ws" | "wss"
                )
            }
            PatternKind::Url { scheme, host, path } => {
                if !scheme.matches(url.scheme()) {
                    return false;
                }
                let Some(target_host) = url.host_str() else {
                    return false;
                };
                if !host.matches(target_host) {
                    return false;
                }
                glob_match(path, url.path())
            }
        }
    }
}

impl fmt::Display for MatchPattern {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.raw)
    }
}

impl SchemePattern {
    fn matches(&self, scheme: &str) -> bool {
        match self {
            Self::Any => matches!(scheme, "http" | "https"),
            Self::Exact(expected) => expected.eq_ignore_ascii_case(scheme),
        }
    }
}

impl HostPattern {
    fn matches(&self, host: &str) -> bool {
        match self {
            Self::Any => true,
            Self::Exact(expected) => expected.eq_ignore_ascii_case(host),
            Self::Subdomain(suffix) => {
                let host = host.to_ascii_lowercase();
                host == *suffix
                    || host
                        .strip_suffix(suffix)
                        .is_some_and(|prefix| prefix.ends_with('.'))
            }
        }
    }
}

fn parse_scheme(pattern: &str, scheme_raw: &str) -> Result<SchemePattern, ExtensionError> {
    if scheme_raw == "*" {
        return Ok(SchemePattern::Any);
    }
    if scheme_raw.is_empty()
        || !scheme_raw
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'-' | b'.'))
    {
        return Err(invalid_pattern(
            pattern,
            "scheme must be `*` or a valid URL scheme",
        ));
    }
    Ok(SchemePattern::Exact(scheme_raw.to_ascii_lowercase()))
}

fn parse_host(pattern: &str, host_raw: &str) -> Result<HostPattern, ExtensionError> {
    if host_raw == "*" {
        return Ok(HostPattern::Any);
    }
    if let Some(suffix) = host_raw.strip_prefix("*.") {
        if suffix.is_empty() || suffix.contains('*') {
            return Err(invalid_pattern(
                pattern,
                "`*.` host wildcard must be followed by a concrete domain",
            ));
        }
        return Ok(HostPattern::Subdomain(suffix.to_ascii_lowercase()));
    }
    if host_raw.contains('*') {
        return Err(invalid_pattern(
            pattern,
            "wildcards in hosts are only supported as `*` or a leading `*.`",
        ));
    }
    Ok(HostPattern::Exact(host_raw.to_ascii_lowercase()))
}

fn invalid_pattern(pattern: &str, reason: &str) -> ExtensionError {
    ExtensionError::InvalidMatchPattern {
        pattern: pattern.to_owned(),
        reason: reason.to_owned(),
    }
}

/// Glob match where `*` matches any sequence of characters, including `/`.
fn glob_match(pattern: &str, text: &str) -> bool {
    let pattern_chars: Vec<char> = pattern.chars().collect();
    let text_chars: Vec<char> = text.chars().collect();

    let mut pattern_index = 0;
    let mut text_index = 0;
    let mut star_pattern_index: Option<usize> = None;
    let mut star_text_index = 0;

    while text_index < text_chars.len() {
        if pattern_index < pattern_chars.len()
            && pattern_chars[pattern_index] == text_chars[text_index]
        {
            pattern_index += 1;
            text_index += 1;
        } else if pattern_index < pattern_chars.len() && pattern_chars[pattern_index] == '*' {
            star_pattern_index = Some(pattern_index);
            pattern_index += 1;
            star_text_index = text_index;
        } else if let Some(star_index) = star_pattern_index {
            pattern_index = star_index + 1;
            star_text_index += 1;
            text_index = star_text_index;
        } else {
            return false;
        }
    }

    while pattern_index < pattern_chars.len() && pattern_chars[pattern_index] == '*' {
        pattern_index += 1;
    }
    pattern_index == pattern_chars.len()
}

#[cfg(test)]
mod tests {
    use super::MatchPattern;

    #[test]
    fn all_urls_matches_web_and_file_urls() {
        let pattern = MatchPattern::parse("<all_urls>").expect("valid pattern");
        assert!(pattern.matches("https://example.com/any/path?x=1#frag"));
        assert!(pattern.matches("http://localhost:8080/"));
        assert!(pattern.matches("file:///tmp/page.html"));
        assert!(!pattern.matches("about:blank"));
        assert!(!pattern.matches("not a url"));
    }

    #[test]
    fn wildcard_scheme_and_youtube_subdomains() {
        let pattern = MatchPattern::parse("*://*.youtube.com/*").expect("valid pattern");
        assert!(pattern.matches("https://www.youtube.com/watch?v=abc"));
        assert!(pattern.matches("http://youtube.com/"));
        assert!(pattern.matches("https://m.youtube.com/feed/subscriptions"));
        assert!(!pattern.matches("https://notyoutube.com/watch"));
        assert!(!pattern.matches("ftp://www.youtube.com/watch"));
        assert!(!pattern.matches("https://youtube.com.evil.test/"));
    }

    #[test]
    fn scheme_restrictions_are_enforced() {
        let secure_pattern = MatchPattern::parse("https://example.com/*").expect("valid pattern");
        assert!(secure_pattern.matches("https://example.com/"));
        assert!(!secure_pattern.matches("http://example.com/"));

        let plain_pattern = MatchPattern::parse("http://example.com/*").expect("valid pattern");
        assert!(plain_pattern.matches("http://example.com/path"));
        assert!(!plain_pattern.matches("https://example.com/path"));
    }

    #[test]
    fn exact_host_does_not_match_subdomains() {
        let pattern = MatchPattern::parse("https://example.com/*").expect("valid pattern");
        assert!(pattern.matches("https://example.com/page"));
        assert!(!pattern.matches("https://www.example.com/page"));
        assert!(!pattern.matches("https://example.com.evil.test/page"));
    }

    #[test]
    fn host_wildcard_matches_any_host() {
        let pattern = MatchPattern::parse("*://*/*").expect("valid pattern");
        assert!(pattern.matches("https://anything.example/path"));
        assert!(pattern.matches("http://127.0.0.1:3000/index.html"));
    }

    #[test]
    fn path_globs_match_expected_paths() {
        let watch = MatchPattern::parse("https://example.com/watch*").expect("valid pattern");
        assert!(watch.matches("https://example.com/watch"));
        assert!(watch.matches("https://example.com/watch?v=123"));
        assert!(watch.matches("https://example.com/watch/later"));
        assert!(!watch.matches("https://example.com/videos/watch"));

        let api = MatchPattern::parse("https://example.com/api/*/v1").expect("valid pattern");
        assert!(api.matches("https://example.com/api/users/v1"));
        assert!(api.matches("https://example.com/api/users/42/v1"));
        assert!(!api.matches("https://example.com/api/users/v2"));
        assert!(!api.matches("https://example.com/api/users/v1/extra"));
    }

    #[test]
    fn query_and_fragment_do_not_affect_match() {
        let valid = MatchPattern::parse("https://example.com/search*").expect("valid pattern");
        assert!(valid.matches("https://example.com/search?q=rust#top"));
        assert!(!valid.matches("https://example.com/other?q=rust"));
    }

    #[test]
    fn invalid_patterns_are_rejected() {
        assert!(MatchPattern::parse("").is_err());
        assert!(MatchPattern::parse("example.com/*").is_err());
        assert!(MatchPattern::parse("https://example.com").is_err());
        assert!(MatchPattern::parse("https:///foo").is_err());
        assert!(MatchPattern::parse("https://foo.*.com/*").is_err());
        assert!(MatchPattern::parse("https://*.example.com").is_err());
    }
}
