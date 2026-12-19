//! Chrome Manifest V2 / V3 (`manifest.json`) unpacked extension loader.

use std::fs;
use std::io::{self, Cursor};
use std::path::{Component, Path, PathBuf};

use serde::Deserialize;
use zip::ZipArchive;

use crate::error::ExtensionError;
use crate::matcher::MatchPattern;
use crate::userscript::{RunAt, UserScript, slugify};

/// Subset of Chrome Extension `manifest.json` (MV2 & MV3) supported by Rustomium.
#[derive(Debug, Deserialize)]
struct ChromeManifest {
    name: String,
    #[serde(default = "default_version")]
    version: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    content_scripts: Vec<ChromeContentScript>,
}

#[derive(Debug, Deserialize)]
struct ChromeContentScript {
    #[serde(default)]
    matches: Vec<String>,
    #[serde(default)]
    exclude_matches: Vec<String>,
    #[serde(default)]
    js: Vec<String>,
    #[serde(default)]
    css: Vec<String>,
    #[serde(default)]
    run_at: Option<String>,
}

fn default_version() -> String {
    String::from("1.0.0")
}

fn parse_manifest_run_at(raw: Option<&str>) -> Result<RunAt, ExtensionError> {
    match raw.map(str::trim) {
        None | Some("" | "document_idle") => Ok(RunAt::DocumentIdle),
        Some("document_start") => Ok(RunAt::DocumentStart),
        Some("document_end") => Ok(RunAt::DocumentEnd),
        Some(other) => Err(ExtensionError::InvalidRunAt(other.to_owned())),
    }
}

fn resolve_safe_asset_path(base_dir: &Path, relative: &str) -> Result<PathBuf, ExtensionError> {
    let trimmed = relative.trim().trim_start_matches('/');
    let rel_path = Path::new(trimmed);
    if trimmed.is_empty()
        || rel_path.is_absolute()
        || rel_path
            .components()
            .any(|component| matches!(component, Component::ParentDir))
    {
        return Err(ExtensionError::LoadFailed {
            path: base_dir.display().to_string(),
            message: format!("unsafe extension asset path `{relative}`"),
        });
    }
    Ok(base_dir.join(rel_path))
}

/// Parse an unpacked Chrome extension directory containing `manifest.json` into
/// one or more [`UserScript`] entries ready to be installed in the registry.
///
/// # Errors
///
/// Returns [`ExtensionError`] when `manifest.json` is missing, malformed, has
/// invalid match patterns, or references missing/unsafe script or stylesheet files.
pub fn parse_chrome_extension_dir(dir: &Path) -> Result<Vec<UserScript>, ExtensionError> {
    let manifest_path = dir.join("manifest.json");
    let raw_manifest =
        fs::read_to_string(&manifest_path).map_err(|error| ExtensionError::LoadFailed {
            path: manifest_path.display().to_string(),
            message: format!("could not read manifest.json: {error}"),
        })?;

    let manifest: ChromeManifest =
        serde_json::from_str(&raw_manifest).map_err(|error| ExtensionError::LoadFailed {
            path: manifest_path.display().to_string(),
            message: format!("invalid manifest.json: {error}"),
        })?;

    let ext_name = manifest.name.trim();
    if ext_name.is_empty() {
        return Err(ExtensionError::MissingName);
    }

    if manifest.content_scripts.is_empty() {
        return Err(ExtensionError::LoadFailed {
            path: manifest_path.display().to_string(),
            message: String::from(
                "manifest.json does not declare any `content_scripts` entries to inject",
            ),
        });
    }

    let total_scripts = manifest.content_scripts.len();
    let mut results = Vec::with_capacity(total_scripts);

    for (index, entry) in manifest.content_scripts.into_iter().enumerate() {
        if entry.matches.is_empty() {
            return Err(ExtensionError::MissingMatches);
        }
        for pattern in &entry.matches {
            MatchPattern::parse(pattern)?;
        }
        for pattern in &entry.exclude_matches {
            MatchPattern::parse(pattern)?;
        }

        let run_at = parse_manifest_run_at(entry.run_at.as_deref())?;

        let mut js_parts = Vec::with_capacity(entry.js.len());
        for js_rel in &entry.js {
            let asset_path = resolve_safe_asset_path(dir, js_rel)?;
            let contents =
                fs::read_to_string(&asset_path).map_err(|error| ExtensionError::LoadFailed {
                    path: asset_path.display().to_string(),
                    message: format!("could not read content script `{js_rel}`: {error}"),
                })?;
            js_parts.push(contents);
        }

        let mut css_parts = Vec::with_capacity(entry.css.len());
        for css_rel in &entry.css {
            let asset_path = resolve_safe_asset_path(dir, css_rel)?;
            let contents =
                fs::read_to_string(&asset_path).map_err(|error| ExtensionError::LoadFailed {
                    path: asset_path.display().to_string(),
                    message: format!("could not read content stylesheet `{css_rel}`: {error}"),
                })?;
            css_parts.push(contents);
        }

        let display_name = if total_scripts == 1 {
            ext_name.to_owned()
        } else {
            format!("{ext_name} (#{})", index + 1)
        };
        let id = slugify(&display_name, "chrome-ext");
        let css_source = if css_parts.is_empty() {
            None
        } else {
            Some(css_parts.join("\n"))
        };

        results.push(UserScript {
            id,
            name: display_name,
            version: manifest.version.clone(),
            description: if manifest.description.trim().is_empty() {
                String::from("Chrome unpacked extension (manifest.json)")
            } else {
                manifest.description.clone()
            },
            matches: entry.matches,
            excludes: entry.exclude_matches,
            run_at,
            enabled: true,
            js_source: js_parts.join("\n"),
            css_source,
        });
    }

    Ok(results)
}

/// Returns `true` when `candidate` is a valid 32-character Chrome extension id (`a..=p`).
#[must_use]
pub fn is_chrome_extension_id(candidate: &str) -> bool {
    candidate.len() == 32 && candidate.bytes().all(|byte| matches!(byte, b'a'..=b'p'))
}

/// Extracts a 32-character Chrome extension identifier from a Chrome Web Store
/// URL (`https://chromewebstore.google.com/detail/<slug>/<id>`) or raw id string.
///
/// # Errors
///
/// Returns [`ExtensionError::LoadFailed`] when no valid 32-character extension
/// id can be extracted.
pub fn parse_chrome_web_store_id(url_or_id: &str) -> Result<String, ExtensionError> {
    let trimmed = url_or_id.trim();
    if is_chrome_extension_id(trimmed) {
        return Ok(trimmed.to_owned());
    }
    if let Ok(parsed) = url::Url::parse(trimmed)
        && let Some(segments) = parsed.path_segments()
    {
        for segment in segments.rev() {
            if is_chrome_extension_id(segment) {
                return Ok(segment.to_owned());
            }
        }
    }
    Err(ExtensionError::LoadFailed {
        path: trimmed.to_owned(),
        message: String::from(
            "expected a Chrome Web Store URL (chromewebstore.google.com/detail/.../<32-char-id>) or 32-char extension ID",
        ),
    })
}

/// Builds the official Chrome Web Store CRX3 download URL for `extension_id`.
#[must_use]
pub fn chrome_web_store_crx_url(extension_id: &str) -> String {
    format!(
        "https://clients2.google.com/service/update2/crx?response=redirect&prodversion=131.0.0.0&acceptformat=crx2,crx3&x=id%3D{extension_id}%26uc"
    )
}

/// Extracts a Chrome CRX2/CRX3 package (or raw ZIP archive) into `dest_dir`
/// while rejecting zip-slip path traversal entries.
///
/// # Errors
///
/// Returns [`ExtensionError`] when no ZIP payload is found inside `crx_bytes`
/// or extraction fails.
pub fn extract_crx_to_dir(crx_bytes: &[u8], dest_dir: &Path) -> Result<(), ExtensionError> {
    const ZIP_LOCAL_HEADER: &[u8; 4] = b"PK\x03\x04";
    let zip_offset = crx_bytes
        .windows(ZIP_LOCAL_HEADER.len())
        .position(|window| window == ZIP_LOCAL_HEADER)
        .ok_or_else(|| ExtensionError::LoadFailed {
            path: dest_dir.display().to_string(),
            message: String::from("CRX payload does not contain a valid ZIP archive"),
        })?;

    let mut archive = ZipArchive::new(Cursor::new(&crx_bytes[zip_offset..])).map_err(|error| {
        ExtensionError::LoadFailed {
            path: dest_dir.display().to_string(),
            message: format!("failed to open CRX zip archive: {error}"),
        }
    })?;

    fs::create_dir_all(dest_dir)?;

    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|error| ExtensionError::LoadFailed {
                path: dest_dir.display().to_string(),
                message: format!("failed to read CRX zip entry #{index}: {error}"),
            })?;

        let Some(rel_path) = entry.enclosed_name() else {
            continue;
        };
        let out_path = dest_dir.join(rel_path);
        if entry.is_dir() {
            fs::create_dir_all(&out_path)?;
        } else {
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut out_file = fs::File::create(&out_path)?;
            io::copy(&mut entry, &mut out_file)?;
        }
    }

    Ok(())
}
