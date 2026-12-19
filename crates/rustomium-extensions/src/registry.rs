//! Registry for installed userscripts and custom CSS injections.

use std::fs;
use std::path::Path;

use crate::error::ExtensionError;
use crate::manifest::parse_chrome_extension_dir;
use crate::matcher::MatchPattern;
use crate::userscript::{RunAt, UserScript, parse_userscript, slugify};

/// Extensions and styles that should be applied to a particular page.
#[derive(Debug, Clone, Default)]
pub struct PageInjection<'a> {
    /// Matching JavaScript userscripts for the requested document phase.
    pub scripts: Vec<&'a UserScript>,
    /// Matching CSS extensions. Styles apply at every document phase.
    pub styles: Vec<&'a UserScript>,
}

impl PageInjection<'_> {
    /// Return `true` when the page has no matching scripts or styles.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.scripts.is_empty() && self.styles.is_empty()
    }
}

/// In-memory collection of installed userscripts and custom CSS entries.
#[derive(Debug, Clone, Default)]
pub struct ExtensionRegistry {
    entries: Vec<UserScript>,
}

impl ExtensionRegistry {
    /// Create an empty registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Parse and install a userscript, returning its unique id.
    ///
    /// If a script with the same derived id already exists, a numeric suffix is
    /// appended so every installed extension keeps a stable, distinct id.
    ///
    /// # Errors
    ///
    /// Returns [`ExtensionError`] when the userscript metadata is invalid.
    pub fn install_userscript(&mut self, source: &str) -> Result<String, ExtensionError> {
        let mut script = parse_userscript(source)?;
        let id = self.unique_id(&script.id);
        script.id.clone_from(&id);
        self.entries.push(script);
        Ok(id)
    }

    /// Load an unpacked Chrome extension directory containing a `manifest.json`
    /// (Manifest V2 or V3) and install all declared `content_scripts`.
    ///
    /// # Errors
    ///
    /// Returns [`ExtensionError`] when `manifest.json` or any referenced JS/CSS
    /// asset cannot be read or parsed.
    pub fn load_chrome_extension_dir(&mut self, dir: &Path) -> Result<Vec<String>, ExtensionError> {
        let scripts = parse_chrome_extension_dir(dir)?;
        let mut installed_ids = Vec::with_capacity(scripts.len());
        for mut script in scripts {
            let id = self.unique_id(&script.id);
            script.id.clone_from(&id);
            self.entries.push(script);
            installed_ids.push(id);
        }
        Ok(installed_ids)
    }

    /// Install a custom CSS stylesheet scoped to a URL match pattern.
    ///
    /// Custom styles are represented as [`UserScript`] entries with an empty
    /// JavaScript source and a populated [`UserScript::css_source`].
    ///
    /// # Errors
    ///
    /// Returns [`ExtensionError::InvalidMatchPattern`] when `match_pattern` is
    /// malformed.
    pub fn install_custom_css(
        &mut self,
        name: &str,
        match_pattern: &str,
        css: &str,
    ) -> Result<String, ExtensionError> {
        MatchPattern::parse(match_pattern)?;

        let display_name = if name.trim().is_empty() {
            "Custom CSS"
        } else {
            name.trim()
        };
        let id = self.unique_id(&slugify(display_name, "custom-css"));
        self.entries.push(UserScript {
            id: id.clone(),
            name: display_name.to_owned(),
            version: String::from("1.0.0"),
            description: String::from("Custom CSS injection."),
            matches: vec![match_pattern.to_owned()],
            excludes: Vec::new(),
            run_at: RunAt::DocumentStart,
            enabled: true,
            js_source: String::new(),
            css_source: Some(css.to_owned()),
        });
        Ok(id)
    }

    /// Enable or disable an installed extension.
    ///
    /// Returns `true` when an extension with `id` was found.
    pub fn set_enabled(&mut self, id: &str, enabled: bool) -> bool {
        let Some(entry) = self.entries.iter_mut().find(|entry| entry.id == id) else {
            return false;
        };
        entry.enabled = enabled;
        true
    }

    /// Remove an installed extension.
    ///
    /// Returns `true` when an extension with `id` was removed.
    pub fn remove(&mut self, id: &str) -> bool {
        let Some(index) = self.entries.iter().position(|entry| entry.id == id) else {
            return false;
        };
        self.entries.remove(index);
        true
    }

    /// List every installed extension in installation order.
    #[must_use]
    pub fn list(&self) -> Vec<&UserScript> {
        self.entries.iter().collect()
    }

    /// Look up an installed extension by id.
    #[must_use]
    pub fn get(&self, id: &str) -> Option<&UserScript> {
        self.entries.iter().find(|entry| entry.id == id)
    }

    /// Return the number of installed extensions.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Return `true` when no extensions are installed.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Collect scripts and styles that match `url` at the requested phase.
    ///
    /// Matching entries must be enabled and satisfy at least one `@match`
    /// pattern. Any matching `@exclude` pattern takes precedence and suppresses
    /// the extension. CSS styles are returned at every phase; JavaScript is
    /// returned only when its `run_at` phase equals `run_at`.
    #[must_use]
    pub fn injections_for_url(&self, url: &str, run_at: RunAt) -> PageInjection<'_> {
        let mut injection = PageInjection::default();

        for entry in &self.entries {
            if !entry.enabled || !entry_matches(entry, url) {
                continue;
            }
            if entry
                .css_source
                .as_deref()
                .is_some_and(|css| !css.trim().is_empty())
            {
                injection.styles.push(entry);
            }
            if entry.run_at == run_at && !entry.js_source.trim().is_empty() {
                injection.scripts.push(entry);
            }
        }

        injection
    }

    /// Build a JavaScript bundle that injects matching CSS and scripts.
    ///
    /// Each style is appended through a `document.createElement('style')` block,
    /// and each userscript runs inside its own IIFE so top-level variables do not
    /// leak into the page. Returns an empty string when nothing matches.
    #[must_use]
    pub fn build_injection_bundle(&self, url: &str, run_at: RunAt) -> String {
        let injection = self.injections_for_url(url, run_at);
        let mut blocks = Vec::with_capacity(injection.styles.len() + injection.scripts.len());

        for style in &injection.styles {
            if let Some(css) = style.css_source.as_deref() {
                let css_literal =
                    serde_json::to_string(css).unwrap_or_else(|_| String::from("\"\""));
                blocks.push(format!(
                    "(function() {{\n  var style = document.createElement('style');\n  style.textContent = {css_literal};\n  (document.head || document.documentElement).appendChild(style);\n}})();"
                ));
            }
        }

        for script in &injection.scripts {
            blocks.push(format!(
                "(function() {{\n{}\n}})();",
                script.js_source.trim()
            ));
        }

        blocks.join("\n")
    }

    /// Load every `.user.js` and `.css` file from a directory.
    ///
    /// Plain `.css` files are installed as global custom styles using the
    /// `<all_urls>` match pattern, with the filename stem as their display name.
    /// Other files and subdirectories are ignored. Files are processed in sorted
    /// path order for deterministic ids.
    ///
    /// # Errors
    ///
    /// Returns [`ExtensionError`] when the directory cannot be read, a file
    /// cannot be read, or an extension file fails to parse.
    pub fn load_from_dir(&mut self, dir: &Path) -> Result<usize, ExtensionError> {
        let mut paths = Vec::new();
        for entry in fs::read_dir(dir)? {
            let path = entry?.path();
            if path.is_file() {
                paths.push(path);
            }
        }
        paths.sort();

        let mut loaded = 0;
        for path in paths {
            let Some(filename) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };

            if strip_suffix_ignore_ascii_case(filename, ".user.js").is_some() {
                let source = fs::read_to_string(&path)?;
                self.install_userscript(&source)
                    .map_err(|error| load_failed(&path, &error))?;
                loaded += 1;
            } else if let Some(stem) = strip_suffix_ignore_ascii_case(filename, ".css") {
                let css = fs::read_to_string(&path)?;
                let name = if stem.trim().is_empty() {
                    filename
                } else {
                    stem
                };
                self.install_custom_css(name, "<all_urls>", &css)
                    .map_err(|error| load_failed(&path, &error))?;
                loaded += 1;
            }
        }

        Ok(loaded)
    }

    fn unique_id(&self, base: &str) -> String {
        let base = if base.trim().is_empty() {
            "extension"
        } else {
            base
        };
        if !self.entries.iter().any(|entry| entry.id == base) {
            return base.to_owned();
        }

        let mut suffix = 2_u32;
        loop {
            let candidate = format!("{base}-{suffix}");
            if !self.entries.iter().any(|entry| entry.id == candidate) {
                return candidate;
            }
            suffix += 1;
        }
    }
}

fn entry_matches(entry: &UserScript, url: &str) -> bool {
    let included = entry
        .matches
        .iter()
        .any(|pattern| MatchPattern::parse(pattern).is_ok_and(|pattern| pattern.matches(url)));
    if !included {
        return false;
    }
    !entry
        .excludes
        .iter()
        .any(|pattern| MatchPattern::parse(pattern).is_ok_and(|pattern| pattern.matches(url)))
}

fn load_failed(path: &Path, error: &ExtensionError) -> ExtensionError {
    ExtensionError::LoadFailed {
        path: path.display().to_string(),
        message: error.to_string(),
    }
}

fn strip_suffix_ignore_ascii_case<'a>(value: &'a str, suffix: &str) -> Option<&'a str> {
    let start = value.len().checked_sub(suffix.len())?;
    if value.is_char_boundary(start) && value[start..].eq_ignore_ascii_case(suffix) {
        Some(&value[..start])
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::{ExtensionRegistry, RunAt};

    const SAMPLE_SCRIPT: &str = "\
// ==UserScript==
// @name Registry Test
// @version 2.0.0
// @description Test script.
// @match *://*.example.com/*
// @exclude *://*.example.com/admin/*
// @run-at document-start
// ==/UserScript==
window.__registryTest = true;
";

    #[test]
    fn installs_and_lists_userscripts() {
        let mut registry = ExtensionRegistry::new();
        let id = registry
            .install_userscript(SAMPLE_SCRIPT)
            .expect("script installs");

        assert_eq!(id, "registry-test");
        assert_eq!(registry.len(), 1);
        assert!(!registry.is_empty());
        assert_eq!(registry.list()[0].name, "Registry Test");
        assert_eq!(
            registry.get(&id).map(|entry| entry.version.as_str()),
            Some("2.0.0")
        );
    }

    #[test]
    fn duplicate_names_receive_unique_ids() {
        let mut registry = ExtensionRegistry::new();
        let first = registry
            .install_userscript(SAMPLE_SCRIPT)
            .expect("first installs");
        let second = registry
            .install_userscript(SAMPLE_SCRIPT)
            .expect("second installs");

        assert_eq!(first, "registry-test");
        assert_eq!(second, "registry-test-2");
        assert_eq!(registry.len(), 2);
    }

    #[test]
    fn injections_respect_match_run_at_and_excludes() {
        let mut registry = ExtensionRegistry::new();
        registry
            .install_userscript(SAMPLE_SCRIPT)
            .expect("script installs");

        let start =
            registry.injections_for_url("https://www.example.com/page", RunAt::DocumentStart);
        assert_eq!(start.scripts.len(), 1);
        assert_eq!(start.scripts[0].name, "Registry Test");

        let idle = registry.injections_for_url("https://www.example.com/page", RunAt::DocumentIdle);
        assert_eq!(idle.scripts.len(), 0);

        let excluded = registry
            .injections_for_url("https://www.example.com/admin/panel", RunAt::DocumentStart);
        assert_eq!(excluded.scripts.len(), 0);

        let other = registry.injections_for_url("https://other.test/page", RunAt::DocumentStart);
        assert_eq!(other.scripts.len(), 0);
    }

    #[test]
    fn disabling_and_reenabling_changes_injections() {
        let mut registry = ExtensionRegistry::new();
        let id = registry
            .install_userscript(SAMPLE_SCRIPT)
            .expect("script installs");

        assert!(registry.set_enabled(&id, false));
        assert_eq!(
            registry
                .injections_for_url("https://example.com/", RunAt::DocumentStart)
                .scripts
                .len(),
            0
        );

        assert!(registry.set_enabled(&id, true));
        assert_eq!(
            registry
                .injections_for_url("https://example.com/", RunAt::DocumentStart)
                .scripts
                .len(),
            1
        );
        assert!(!registry.set_enabled("missing", false));
    }

    #[test]
    fn removing_extensions_updates_registry() {
        let mut registry = ExtensionRegistry::new();
        let id = registry
            .install_userscript(SAMPLE_SCRIPT)
            .expect("script installs");

        assert!(registry.remove(&id));
        assert!(!registry.remove(&id));
        assert!(registry.is_empty());
        assert!(registry.get(&id).is_none());
    }

    #[test]
    fn custom_css_is_returned_for_every_phase() {
        let mut registry = ExtensionRegistry::new();
        let id = registry
            .install_custom_css(
                "Dark Theme",
                "*://*.example.com/*",
                "body { background: #111; color: #eee; }",
            )
            .expect("css installs");

        assert_eq!(id, "dark-theme");
        for run_at in [
            RunAt::DocumentStart,
            RunAt::DocumentEnd,
            RunAt::DocumentIdle,
        ] {
            let injection = registry.injections_for_url("https://www.example.com/", run_at);
            assert_eq!(injection.styles.len(), 1);
            assert_eq!(injection.scripts.len(), 0);
            assert_eq!(
                injection.styles[0].css_source.as_deref(),
                Some("body { background: #111; color: #eee; }")
            );
        }

        let unmatched = registry.injections_for_url("https://other.test/", RunAt::DocumentStart);
        assert!(unmatched.is_empty());
    }

    #[test]
    fn invalid_custom_css_pattern_is_rejected() {
        let mut registry = ExtensionRegistry::new();
        assert!(
            registry
                .install_custom_css("Broken", "not a pattern", "body { color: red; }")
                .is_err()
        );
        assert!(registry.is_empty());
    }

    #[test]
    fn bundle_wraps_css_and_javascript_safely() {
        let mut registry = ExtensionRegistry::new();
        registry
            .install_custom_css(
                "Quoted CSS",
                "https://example.com/*",
                "body::after { content: \"ok\"; }\n",
            )
            .expect("css installs");
        registry
            .install_userscript(SAMPLE_SCRIPT)
            .expect("script installs");

        let bundle =
            registry.build_injection_bundle("https://example.com/page", RunAt::DocumentStart);
        assert!(bundle.contains("document.createElement('style')"));
        assert!(bundle.contains("style.textContent"));
        assert!(bundle.contains("body::after"));
        assert!(bundle.contains("window.__registryTest = true;"));
        assert_eq!(bundle.matches("(function() {").count(), 2);
        assert!(bundle.contains("\"body::after { content: \\\"ok\\\"; }\\n\""));

        let other_phase =
            registry.build_injection_bundle("https://example.com/page", RunAt::DocumentEnd);
        assert!(other_phase.contains("document.createElement('style')"));
        assert!(!other_phase.contains("window.__registryTest = true;"));
    }

    #[test]
    fn empty_bundle_when_nothing_matches() {
        let registry = ExtensionRegistry::new();
        assert_eq!(
            registry.build_injection_bundle("https://example.com/", RunAt::DocumentIdle),
            ""
        );
    }

    #[test]
    fn loads_user_scripts_and_css_from_directory() {
        let temp = TempDir::new("load");
        fs::write(
            temp.path().join("alpha.user.js"),
            "// ==UserScript==\n// @name Directory Script\n// @match https://dir.example/*\n// ==/UserScript==\nwindow.directory = true;\n",
        )
        .expect("write userscript");
        fs::write(temp.path().join("theme.css"), "body { color: teal; }").expect("write css");
        fs::write(temp.path().join("ignored.txt"), "not an extension").expect("write ignored");

        let mut registry = ExtensionRegistry::new();
        let loaded = registry
            .load_from_dir(temp.path())
            .expect("directory loads");

        assert_eq!(loaded, 2);
        assert_eq!(registry.len(), 2);
        let ids: Vec<&str> = registry
            .list()
            .iter()
            .map(|entry| entry.id.as_str())
            .collect();
        assert_eq!(ids, vec!["directory-script", "theme"]);

        let injection =
            registry.injections_for_url("https://dir.example/page", RunAt::DocumentIdle);
        assert_eq!(injection.scripts.len(), 1);
        assert_eq!(injection.styles.len(), 1);
    }

    #[test]
    fn directory_load_errors_include_file_path() {
        let temp = TempDir::new("broken");
        fs::write(temp.path().join("broken.user.js"), "no metadata here")
            .expect("write broken userscript");

        let mut registry = ExtensionRegistry::new();
        let error = registry
            .load_from_dir(temp.path())
            .expect_err("invalid userscript fails");
        assert!(error.to_string().contains("broken.user.js"));
    }

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(label: &str) -> Self {
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let counter = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "rustomium-extensions-{label}-{}-{counter}",
                std::process::id()
            ));
            fs::create_dir_all(&path).expect("create temp dir");
            Self { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}
