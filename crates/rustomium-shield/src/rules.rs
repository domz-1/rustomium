//! Filter rule parsing for hosts files and EasyList-style rules.

use std::net::IpAddr;

use serde::{Deserialize, Serialize};

/// A single parsed network filter rule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FilterRule {
    /// A hosts-file style domain block such as `0.0.0.0 doubleclick.net` or a
    /// plain `tracker.example.com` line.
    HostsDomain {
        /// Normalized hostname matched exactly and on all parent domains.
        host: String,
    },
    /// An `EasyList` domain anchor such as `||doubleclick.net^`.
    DomainAnchor {
        /// Normalized hostname matched exactly and on all parent domains.
        host: String,
    },
    /// An `EasyList` exception such as `@@||allowed-ads.example.com^`.
    Exception {
        /// Normalized hostname (and its subdomains) allowed through the shield.
        host: String,
    },
    /// A substring rule matched case-insensitively against the full request URL.
    PathSubstring {
        /// Lowercased substring that must appear in the request URL.
        pattern: String,
    },
}

impl FilterRule {
    /// Parses a single rule line.
    ///
    /// Returns `None` for blank lines, comments, and malformed input. For a
    /// hosts line containing multiple hostnames, only the first rule is
    /// returned; use [`Self::parse_all`] to retrieve every hostname.
    #[must_use]
    pub fn parse(line: &str) -> Option<Self> {
        Self::parse_all(line).into_iter().next()
    }

    /// Parses every rule represented by one line.
    ///
    /// Comments (`!` and `#`), blank lines, and malformed rules produce an
    /// empty vector.
    #[must_use]
    pub fn parse_all(line: &str) -> Vec<Self> {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('!') || trimmed.starts_with('#') {
            return Vec::new();
        }

        // Support inline `#` comments used by hosts files.
        let content = trimmed
            .split_once('#')
            .map_or(trimmed, |(before, _)| before)
            .trim();
        if content.is_empty() {
            return Vec::new();
        }

        if let Some(rest) = content.strip_prefix("@@") {
            return parse_exception(rest).into_iter().collect();
        }

        if let Some(host) = parse_anchor_host(content) {
            return vec![Self::DomainAnchor { host }];
        }

        if content.starts_with('/') {
            if content.len() > 1 && !content.chars().any(char::is_whitespace) {
                return vec![Self::PathSubstring {
                    pattern: content.to_ascii_lowercase(),
                }];
            }
            return Vec::new();
        }

        let mut tokens = content.split_whitespace();
        let Some(first) = tokens.next() else {
            return Vec::new();
        };

        if first.parse::<IpAddr>().is_ok() {
            return tokens
                .filter_map(normalize_plain_domain)
                .map(|host| Self::HostsDomain { host })
                .collect();
        }

        let Some(host) = normalize_plain_domain(first) else {
            return Vec::new();
        };
        vec![Self::HostsDomain { host }]
    }
}

fn parse_exception(rest: &str) -> Option<FilterRule> {
    let host = parse_anchor_host_from(rest).or_else(|| {
        rest.split_whitespace()
            .next()
            .and_then(normalize_plain_domain)
    })?;
    Some(FilterRule::Exception { host })
}

fn parse_anchor_host(line: &str) -> Option<String> {
    parse_anchor_host_from(line)
}

fn parse_anchor_host_from(rest: &str) -> Option<String> {
    let rest = rest.strip_prefix("||")?;
    let before_options = rest.split('$').next().unwrap_or(rest);
    let end = before_options
        .find(['^', '/', '?', '*', ':'])
        .unwrap_or(before_options.len());
    let candidate = &before_options[..end];
    normalize_domain(candidate)
}

fn normalize_plain_domain(token: &str) -> Option<String> {
    let host = normalize_domain(token)?;
    if host.contains('.') { Some(host) } else { None }
}

pub(crate) fn normalize_domain(raw: &str) -> Option<String> {
    let host = raw.trim().trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty() {
        return None;
    }

    let valid = host
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_'))
        && host.chars().any(|c| c.is_ascii_alphanumeric());
    if valid { Some(host) } else { None }
}

#[cfg(test)]
mod tests {
    use super::{FilterRule, normalize_domain};

    #[test]
    fn parses_comment_and_blank_lines_as_none() {
        assert!(FilterRule::parse("").is_none());
        assert!(FilterRule::parse("   ").is_none());
        assert!(FilterRule::parse("! EasyList comment").is_none());
        assert!(FilterRule::parse("# hosts comment").is_none());
        assert_eq!(FilterRule::parse_all("# comment"), Vec::new());
    }

    #[test]
    fn parses_hosts_style_rules() {
        assert_eq!(
            FilterRule::parse("0.0.0.0 doubleclick.net"),
            Some(FilterRule::HostsDomain {
                host: "doubleclick.net".to_string()
            })
        );
        assert_eq!(
            FilterRule::parse("127.0.0.1 ads.example.com # inline"),
            Some(FilterRule::HostsDomain {
                host: "ads.example.com".to_string()
            })
        );
        assert_eq!(
            FilterRule::parse("Tracker.Example.COM"),
            Some(FilterRule::HostsDomain {
                host: "tracker.example.com".to_string()
            })
        );
    }

    #[test]
    fn parses_multiple_hosts_on_one_hosts_line() {
        let rules = FilterRule::parse_all("0.0.0.0 a.example.com b.example.com");
        assert_eq!(
            rules,
            vec![
                FilterRule::HostsDomain {
                    host: "a.example.com".to_string()
                },
                FilterRule::HostsDomain {
                    host: "b.example.com".to_string()
                },
            ]
        );
    }

    #[test]
    fn parses_easylist_domain_anchors_and_exceptions() {
        assert_eq!(
            FilterRule::parse("||doubleclick.net^"),
            Some(FilterRule::DomainAnchor {
                host: "doubleclick.net".to_string()
            })
        );
        assert_eq!(
            FilterRule::parse("||googlesyndication.com^$third-party"),
            Some(FilterRule::DomainAnchor {
                host: "googlesyndication.com".to_string()
            })
        );
        assert_eq!(
            FilterRule::parse("@@||allowed-ads.example.com^"),
            Some(FilterRule::Exception {
                host: "allowed-ads.example.com".to_string()
            })
        );
    }

    #[test]
    fn parses_path_substring_rules() {
        assert_eq!(
            FilterRule::parse("/analytics.js"),
            Some(FilterRule::PathSubstring {
                pattern: "/analytics.js".to_string()
            })
        );
        assert_eq!(
            FilterRule::parse("/GTAG/JS"),
            Some(FilterRule::PathSubstring {
                pattern: "/gtag/js".to_string()
            })
        );
    }

    #[test]
    fn rejects_malformed_rules() {
        assert!(FilterRule::parse("||").is_none());
        assert!(FilterRule::parse("/").is_none());
        assert!(FilterRule::parse("not a host").is_none());
        assert!(FilterRule::parse("0.0.0.0").is_none());
    }

    #[test]
    fn normalizes_domains() {
        assert_eq!(
            normalize_domain("  Ads.Example.COM. "),
            Some("ads.example.com".to_string())
        );
        assert_eq!(normalize_domain("bad host"), None);
        assert_eq!(normalize_domain(""), None);
    }
}
