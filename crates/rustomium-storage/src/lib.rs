#![forbid(unsafe_code)]

//! Bundled `SQLite` persistence for history, bookmarks, downloads, and sessions.
//!
//! [`BrowserStore`] wraps a single `rusqlite::Connection`. Open a file-backed
//! database with [`BrowserStore::open`] or a throwaway in-memory database with
//! [`BrowserStore::open_in_memory`] for incognito mode and tests.

mod db;
mod error;
mod models;

pub use db::BrowserStore;
pub use error::StorageError;
pub use models::{
    AutofillProfile, Bookmark, DownloadRecord, DownloadStatus, HistoryEntry, PasswordEntry,
    SavedTab, new_download_id,
};
