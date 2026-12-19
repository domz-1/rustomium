//! Serializable data models persisted by [`crate::BrowserStore`].

use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::error::StorageError;

/// A single browsing-history entry aggregated per URL.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryEntry {
    /// Primary key.
    pub id: i64,
    /// Visited URL.
    pub url: String,
    /// Most recent page title.
    pub title: String,
    /// Number of times the URL has been visited.
    pub visit_count: i64,
    /// Unix timestamp (seconds) of the most recent visit.
    pub last_visited_at: i64,
}

/// A saved bookmark.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bookmark {
    /// Primary key.
    pub id: i64,
    /// Display title.
    pub title: String,
    /// Bookmarked URL.
    pub url: String,
    /// Folder name; empty string means the root folder.
    pub folder: String,
    /// Unix timestamp (seconds) when the bookmark was created.
    pub created_at: i64,
}

/// Lifecycle state of a download.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DownloadStatus {
    /// Download is currently running.
    InProgress,
    /// Download finished successfully.
    Completed,
    /// Download failed.
    Failed,
    /// Download was cancelled by the user.
    Cancelled,
}

impl DownloadStatus {
    /// Returns the stable lowercase name used in the database and JSON.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::InProgress => "in_progress",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }
}

impl FromStr for DownloadStatus {
    type Err = StorageError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "in_progress" => Ok(Self::InProgress),
            "completed" => Ok(Self::Completed),
            "failed" => Ok(Self::Failed),
            "cancelled" => Ok(Self::Cancelled),
            other => Err(StorageError::InvalidData(format!(
                "unknown download status: {other}"
            ))),
        }
    }
}

/// Persisted state of a download.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DownloadRecord {
    /// Caller-provided identifier (typically a `UUID`).
    pub id: String,
    /// Source URL.
    pub url: String,
    /// Destination file path on disk.
    pub file_path: String,
    /// Expected total size in bytes, if known.
    pub total_bytes: Option<u64>,
    /// Bytes downloaded so far.
    pub downloaded_bytes: u64,
    /// Current download status.
    pub status: DownloadStatus,
    /// Unix timestamp (seconds) of the last update.
    pub updated_at: i64,
}

/// Generates a random identifier suitable for [`DownloadRecord::id`].
#[must_use]
pub fn new_download_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// A saved login credential for an origin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PasswordEntry {
    /// Primary key.
    pub id: i64,
    /// Origin the credential belongs to, for example `https://example.com`.
    pub origin: String,
    /// Username or account identifier.
    pub username: String,
    /// Obfuscated password bytes encoded as lowercase hex.
    pub password_obfuscated: String,
    /// Unix timestamp (seconds) of the last update.
    pub updated_at: i64,
}

/// A saved autofill profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutofillProfile {
    /// Primary key.
    pub id: i64,
    /// Full name.
    pub full_name: String,
    /// Email address.
    pub email: String,
    /// Phone number.
    pub phone: String,
    /// Street address.
    pub address: String,
    /// Unix timestamp (seconds) of the last update.
    pub updated_at: i64,
}

/// A tab persisted as part of the browser session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedTab {
    /// Tab URL.
    pub url: String,
    /// Tab title.
    pub title: String,
    /// Workspace the tab belongs to.
    pub workspace: String,
    /// Whether the tab is pinned.
    pub pinned: bool,
    /// Whether the tab is the active tab.
    pub active: bool,
}
