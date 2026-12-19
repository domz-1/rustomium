//! Userscript metadata parsing and data types.

use serde::{Deserialize, Serialize};

use crate::error::ExtensionError;
use crate::matcher::MatchPattern;

/// The document lifecycle phase at which a userscript should run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RunAt {
    /// Inject as soon as the document begins loading.
    DocumentStart,
    /// Inject once the DOM has been parsed.
    DocumentEnd,
    /// Inject once the page and deferred resources have finished loading.
    #[default]
    DocumentIdle,
}

/// A parsed userscript or custom CSS extension entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserScript {
    /// Stable identifier assigned to this extension.
    pub id: String,
    /// Human-readable extension name (`@name`).
    pub name: String,
    /// Extension version (`@version`).
    pub version: String,
    /// Human-readable description (`@description`).
    pub description: String,
    /// Match patterns controlling where the extension applies.
    pub matches: Vec<String>,
    /// Patterns that override and suppress matching for this extension.
    pub excludes: Vec<String>,
    /// Document phase at which JavaScript executes.
    pub run_at: RunAt,
    /// Whether the extension is currently active.
    pub enabled: bool,
    /// JavaScript source injected into matching pages.
    pub js_source: String,
    /// Optional CSS source injected into matching pages.
    pub css_source: Option<String>,
}

/// Parse a standard userscript source containing a `// ==UserScript==` block.
///
/// Recognized metadata keys are `@name`, `@version`, `@description`, `@match`,
/// `@exclude`, and `@run-at`. Unknown metadata keys are ignored. The body after
/// `// ==/UserScript==` becomes [`UserScript::js_source`].
///
/// # Errors
///
/// Returns [`ExtensionError`] when the metadata header is missing or
/// unterminated, required `@name` / `@match` entries are absent, a match
/// pattern is invalid, or `@run-at` is not a supported phase.
pub fn parse_userscript(source: &str) -> Result<UserScript, ExtensionError> {
    let normalized = source.strip_prefix('\u{feff}').unwrap_or(source);
    let lines: Vec<&str> = normalized.lines().collect();

    let start_index = lines
        .iter()
        .position(|line| is_marker(line, "==UserScript=="))
        .ok_or(ExtensionError::MissingMetadataHeader)?;

    let end_relative = lines[start_index + 1..]
        .iter()
        .position(|line| is_marker(line, "==/UserScript=="))
        .ok_or(ExtensionError::UnterminatedMetadataHeader)?;
    let end_index = start_index + 1 + end_relative;

    let mut name: Option<String> = None;
    let mut version = String::from("0.0.0");
    let mut description = String::new();
    let mut matches = Vec::new();
    let mut excludes = Vec::new();
    let mut run_at = RunAt::DocumentIdle;

    for line in &lines[start_index + 1..end_index] {
        let Some(comment) = line.trim().strip_prefix("//") else {
            continue;
        };
        let content = comment.trim();
        let Some(rest) = content.strip_prefix('@') else {
            continue;
        };
        let (key, value) = rest
            .split_once(|character: char| character.is_whitespace())
            .map_or((rest, ""), |(key, value)| (key, value.trim()));
        match key.to_ascii_lowercase().as_str() {
            "name" => {
                if !value.is_empty() {
                    name = Some(value.to_owned());
                }
            }
            "version" => {
                if !value.is_empty() {
                    value.clone_into(&mut version);
                }
            }
            "description" => value.clone_into(&mut description),
            "match" => matches.push(value.to_owned()),
            "exclude" => excludes.push(value.to_owned()),
            "run-at" => run_at = parse_run_at(value)?,
            _ => {}
        }
    }

    let name = name.ok_or(ExtensionError::MissingName)?;
    if matches.is_empty() {
        return Err(ExtensionError::MissingMatches);
    }
    for pattern in matches.iter().chain(excludes.iter()) {
        MatchPattern::parse(pattern)?;
    }

    let js_source = lines[end_index + 1..].join("\n").trim().to_owned();

    Ok(UserScript {
        id: slugify(&name, "userscript"),
        name,
        version,
        description,
        matches,
        excludes,
        run_at,
        enabled: true,
        js_source,
        css_source: None,
    })
}

/// Convert a display name into a URL- and filename-friendly identifier.
pub(crate) fn slugify(input: &str, fallback: &str) -> String {
    let mut slug = String::new();
    let mut last_was_dash = false;

    for character in input.chars() {
        if character.is_ascii_alphanumeric() {
            slug.push(character.to_ascii_lowercase());
            last_was_dash = false;
        } else if !last_was_dash && !slug.is_empty() {
            slug.push('-');
            last_was_dash = true;
        }
    }

    while slug.ends_with('-') {
        slug.pop();
    }

    if slug.is_empty() {
        fallback.to_owned()
    } else {
        slug
    }
}

fn is_marker(line: &str, marker: &str) -> bool {
    let trimmed = line.trim();
    trimmed
        .strip_prefix("//")
        .is_some_and(|comment| comment.trim() == marker)
}

fn parse_run_at(value: &str) -> Result<RunAt, ExtensionError> {
    let normalized = value.trim().to_ascii_lowercase().replace('_', "-");
    match normalized.as_str() {
        "document-start" => Ok(RunAt::DocumentStart),
        "document-end" => Ok(RunAt::DocumentEnd),
        "document-idle" => Ok(RunAt::DocumentIdle),
        _ => Err(ExtensionError::InvalidRunAt(value.to_owned())),
    }
}

#[cfg(test)]
mod tests {
    use super::{RunAt, parse_userscript};

    const SAMPLE: &str = r#"
// ==UserScript==
// @name         Example Enhancer
// @namespace    https://example.test/
// @version      1.2.3
// @description  Adds useful tweaks to Example.
// @match        *://*.example.com/*
// @match        https://example.org/dashboard*
// @exclude      *://*.example.com/admin/*
// @run-at       document-end
// @grant        none
// ==/UserScript==

(() => {
  document.body.dataset.enhanced = "yes";
})();
"#;

    #[test]
    fn parses_standard_metadata_and_body() {
        let script = parse_userscript(SAMPLE).expect("valid userscript");
        assert_eq!(script.id, "example-enhancer");
        assert_eq!(script.name, "Example Enhancer");
        assert_eq!(script.version, "1.2.3");
        assert_eq!(script.description, "Adds useful tweaks to Example.");
        assert_eq!(
            script.matches,
            vec!["*://*.example.com/*", "https://example.org/dashboard*"]
        );
        assert_eq!(script.excludes, vec!["*://*.example.com/admin/*"]);
        assert_eq!(script.run_at, RunAt::DocumentEnd);
        assert!(script.enabled);
        assert!(script.js_source.contains("dataset.enhanced"));
        assert!(script.css_source.is_none());
    }

    #[test]
    fn defaults_to_document_idle_and_empty_version() {
        let source = "\
// ==UserScript==
// @name Minimal
// @match https://example.com/*
// ==/UserScript==
console.log('hi');
";
        let script = parse_userscript(source).expect("valid userscript");
        assert_eq!(script.run_at, RunAt::DocumentIdle);
        assert_eq!(script.version, "0.0.0");
        assert_eq!(script.description, "");
        assert_eq!(script.js_source, "console.log('hi');");
    }

    #[test]
    fn accepts_bom_and_compact_markers() {
        let source = "\u{feff}//==UserScript==\n// @name BOM Test\n// @match *://*/*\n//==/UserScript==\nconsole.log(1);";
        let script = parse_userscript(source).expect("valid userscript");
        assert_eq!(script.id, "bom-test");
        assert_eq!(script.js_source, "console.log(1);");
    }

    #[test]
    fn parses_all_run_at_phases() {
        for (value, expected) in [
            ("document-start", RunAt::DocumentStart),
            ("document-end", RunAt::DocumentEnd),
            ("document-idle", RunAt::DocumentIdle),
        ] {
            let source = format!(
                "// ==UserScript==\n// @name Phase\n// @match *://*/*\n// @run-at {value}\n// ==/UserScript==\n"
            );
            let script = parse_userscript(&source).expect("valid userscript");
            assert_eq!(script.run_at, expected);
        }
    }

    #[test]
    fn rejects_missing_headers_and_required_fields() {
        assert!(parse_userscript("console.log('no header');").is_err());
        assert!(
            parse_userscript("// ==UserScript==\n// @name Only Name\n// ==/UserScript==\n")
                .is_err()
        );
        assert!(
            parse_userscript("// ==UserScript==\n// @name No Match\n// ==/UserScript==\n").is_err()
        );
        assert!(
            parse_userscript("// ==UserScript==\n// @match *://*/*\n// ==/UserScript==\n").is_err()
        );
        assert!(
            parse_userscript("// ==UserScript==\n// @name Broken\n// @match *://*/*\n").is_err()
        );
    }

    #[test]
    fn rejects_invalid_run_at_and_invalid_match_pattern() {
        let bad_run_at = "// ==UserScript==\n// @name Bad Run\n// @match *://*/*\n// @run-at soon\n// ==/UserScript==\n";
        assert!(parse_userscript(bad_run_at).is_err());

        let bad_match =
            "// ==UserScript==\n// @name Bad Match\n// @match not-a-pattern\n// ==/UserScript==\n";
        assert!(parse_userscript(bad_match).is_err());

        let bad_exclude = "// ==UserScript==\n// @name Bad Exclude\n// @match *://*/*\n// @exclude oops\n// ==/UserScript==\n";
        assert!(parse_userscript(bad_exclude).is_err());
    }
}
