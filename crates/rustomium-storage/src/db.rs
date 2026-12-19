//! Embedded `SQLite` storage engine for browser state.

use std::path::Path;
use std::str::FromStr;
use std::time::Duration;

use chrono::Utc;
use rusqlite::{Connection, Row, params};

use crate::error::StorageError;
use crate::models::{
    AutofillProfile, Bookmark, DownloadRecord, DownloadStatus, HistoryEntry, PasswordEntry,
    SavedTab,
};

/// Ordered list of schema migrations. Index + 1 is the schema version.
const SCHEMA_MIGRATIONS: &[&str] = &[MIGRATION_V1, MIGRATION_V2];

const MIGRATION_V1: &str = r"
CREATE TABLE IF NOT EXISTS history (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    url             TEXT    NOT NULL UNIQUE,
    title           TEXT    NOT NULL,
    visit_count     INTEGER NOT NULL DEFAULT 1,
    last_visited_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_history_last_visited
    ON history (last_visited_at DESC);

CREATE INDEX IF NOT EXISTS idx_history_visit_count
    ON history (visit_count DESC);

CREATE TABLE IF NOT EXISTS bookmarks (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    title      TEXT    NOT NULL,
    url        TEXT    NOT NULL,
    folder     TEXT    NOT NULL DEFAULT '',
    created_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_bookmarks_folder
    ON bookmarks (folder);

CREATE TABLE IF NOT EXISTS downloads (
    id               TEXT    PRIMARY KEY,
    url              TEXT    NOT NULL,
    file_path        TEXT    NOT NULL,
    total_bytes      INTEGER,
    downloaded_bytes INTEGER NOT NULL DEFAULT 0,
    status           TEXT    NOT NULL,
    updated_at       INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_downloads_updated
    ON downloads (updated_at DESC);

CREATE TABLE IF NOT EXISTS session_tabs (
    position  INTEGER PRIMARY KEY,
    url       TEXT    NOT NULL,
    title     TEXT    NOT NULL,
    workspace TEXT    NOT NULL,
    pinned    INTEGER NOT NULL DEFAULT 0,
    active    INTEGER NOT NULL DEFAULT 0
);
";

const MIGRATION_V2: &str = r"
CREATE TABLE IF NOT EXISTS store_meta (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS passwords (
    id                  INTEGER PRIMARY KEY AUTOINCREMENT,
    origin              TEXT    NOT NULL,
    username            TEXT    NOT NULL,
    password_obfuscated TEXT    NOT NULL,
    updated_at          INTEGER NOT NULL,
    UNIQUE (origin, username)
);

CREATE INDEX IF NOT EXISTS idx_passwords_origin
    ON passwords (origin);

CREATE TABLE IF NOT EXISTS autofill_profiles (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    full_name  TEXT    NOT NULL,
    email      TEXT    NOT NULL,
    phone      TEXT    NOT NULL,
    address    TEXT    NOT NULL,
    updated_at INTEGER NOT NULL
);
";

const OBFUSCATION_KEY_META: &str = "obfuscation_key";

/// A handle to the embedded `SQLite` browser database.
///
/// The store owns a single [`rusqlite::Connection`] and is therefore meant to
/// live behind a lock or inside a single owner thread. Use
/// [`BrowserStore::open_in_memory`] for incognito sessions and tests.
#[derive(Debug)]
pub struct BrowserStore {
    conn: Connection,
    obfuscation_key: String,
}

impl BrowserStore {
    /// Opens (or creates) a database file and applies pending migrations.
    ///
    /// The connection runs in `WAL` mode with foreign keys enabled and a
    /// five-second busy timeout.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::Sqlite`] when the file cannot be opened or a
    /// migration fails.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, StorageError> {
        let conn = Connection::open(path)?;
        configure_connection(&conn, true)?;
        Self::from_connection(conn)
    }

    /// Opens a private in-memory database, used for incognito mode and tests.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::Sqlite`] when the database cannot be created or
    /// a migration fails.
    pub fn open_in_memory() -> Result<Self, StorageError> {
        let conn = Connection::open_in_memory()?;
        configure_connection(&conn, false)?;
        Self::from_connection(conn)
    }

    fn from_connection(conn: Connection) -> Result<Self, StorageError> {
        let mut store = Self {
            conn,
            obfuscation_key: String::new(),
        };
        store.migrate()?;
        store.obfuscation_key = store.load_or_create_obfuscation_key()?;
        Ok(store)
    }

    /// Loads the persisted per-store obfuscation key, generating one on first use.
    fn load_or_create_obfuscation_key(&self) -> Result<String, StorageError> {
        let generated = uuid::Uuid::new_v4().to_string();
        self.conn.execute(
            "INSERT OR IGNORE INTO store_meta (key, value) VALUES (?1, ?2)",
            params![OBFUSCATION_KEY_META, generated],
        )?;
        let key: String = self.conn.query_row(
            "SELECT value FROM store_meta WHERE key = ?1",
            [OBFUSCATION_KEY_META],
            |row| row.get(0),
        )?;
        if key.is_empty() {
            return Err(StorageError::InvalidData(
                "store obfuscation key is empty".to_owned(),
            ));
        }
        Ok(key)
    }

    /// Applies every migration newer than the current `PRAGMA user_version`.
    fn migrate(&mut self) -> Result<(), StorageError> {
        let version: i64 = self
            .conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))?;
        let applied = usize::try_from(version).unwrap_or(0);
        if applied >= SCHEMA_MIGRATIONS.len() {
            return Ok(());
        }

        let tx = self.conn.transaction()?;
        for (index, migration) in SCHEMA_MIGRATIONS.iter().enumerate().skip(applied) {
            tx.execute_batch(migration)?;
            let next = i64::try_from(index + 1).map_err(|_| {
                StorageError::InvalidData("schema version does not fit in i64".to_owned())
            })?;
            tx.pragma_update(None, "user_version", next)?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Records a visit, creating the history entry or incrementing its counter.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::Sqlite`] when the write fails.
    pub fn record_visit(&self, url: &str, title: &str) -> Result<HistoryEntry, StorageError> {
        self.record_visit_at(url, title, now_timestamp())
    }

    fn record_visit_at(
        &self,
        url: &str,
        title: &str,
        timestamp: i64,
    ) -> Result<HistoryEntry, StorageError> {
        self.conn
            .query_row(
                "INSERT INTO history (url, title, visit_count, last_visited_at)
                 VALUES (?1, ?2, 1, ?3)
                 ON CONFLICT(url) DO UPDATE SET
                     title = excluded.title,
                     visit_count = history.visit_count + 1,
                     last_visited_at = excluded.last_visited_at
                 RETURNING id, url, title, visit_count, last_visited_at",
                params![url, title, timestamp],
                history_from_row,
            )
            .map_err(StorageError::from)
    }

    /// Searches history by URL or title, best and most recent matches first.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::Sqlite`] when the query fails.
    pub fn search_history(
        &self,
        query: &str,
        limit: usize,
    ) -> Result<Vec<HistoryEntry>, StorageError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, url, title, visit_count, last_visited_at
             FROM history
             WHERE url LIKE ?1 ESCAPE '\\' OR title LIKE ?1 ESCAPE '\\'
             ORDER BY visit_count DESC, last_visited_at DESC, id DESC
             LIMIT ?2",
        )?;
        let rows = stmt.query_map(
            params![like_pattern(query), sql_limit(limit)],
            history_from_row,
        )?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// Returns the most recently visited history entries.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::Sqlite`] when the query fails.
    pub fn recent_history(&self, limit: usize) -> Result<Vec<HistoryEntry>, StorageError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, url, title, visit_count, last_visited_at
             FROM history
             ORDER BY last_visited_at DESC, id DESC
             LIMIT ?1",
        )?;
        let rows = stmt.query_map([sql_limit(limit)], history_from_row)?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// Deletes every history entry for `url`.
    ///
    /// Returns `true` when at least one row was removed.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::Sqlite`] when the delete fails.
    pub fn delete_history_url(&self, url: &str) -> Result<bool, StorageError> {
        let removed = self
            .conn
            .execute("DELETE FROM history WHERE url = ?1", [url])?;
        Ok(removed > 0)
    }

    /// Removes all history entries and returns how many were deleted.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::Sqlite`] when the delete fails.
    pub fn clear_history(&self) -> Result<usize, StorageError> {
        Ok(self.conn.execute("DELETE FROM history", [])?)
    }

    /// Adds a bookmark and returns the stored record.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::Sqlite`] when the insert fails.
    pub fn add_bookmark(
        &self,
        title: &str,
        url: &str,
        folder: &str,
    ) -> Result<Bookmark, StorageError> {
        let created_at = now_timestamp();
        self.conn.execute(
            "INSERT INTO bookmarks (title, url, folder, created_at)
             VALUES (?1, ?2, ?3, ?4)",
            params![title, url, folder, created_at],
        )?;
        Ok(Bookmark {
            id: self.conn.last_insert_rowid(),
            title: title.to_owned(),
            url: url.to_owned(),
            folder: folder.to_owned(),
            created_at,
        })
    }

    /// Removes a bookmark by id.
    ///
    /// Returns `true` when the bookmark existed.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::Sqlite`] when the delete fails.
    pub fn remove_bookmark(&self, id: i64) -> Result<bool, StorageError> {
        let removed = self
            .conn
            .execute("DELETE FROM bookmarks WHERE id = ?1", [id])?;
        Ok(removed > 0)
    }

    /// Lists bookmarks, optionally restricted to a single folder.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::Sqlite`] when the query fails.
    pub fn list_bookmarks(&self, folder: Option<&str>) -> Result<Vec<Bookmark>, StorageError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, title, url, folder, created_at
             FROM bookmarks
             WHERE ?1 IS NULL OR folder = ?1
             ORDER BY id ASC",
        )?;
        let rows = stmt.query_map([folder], bookmark_from_row)?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// Searches bookmarks by title, URL, or folder.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::Sqlite`] when the query fails.
    pub fn search_bookmarks(
        &self,
        query: &str,
        limit: usize,
    ) -> Result<Vec<Bookmark>, StorageError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, title, url, folder, created_at
             FROM bookmarks
             WHERE title LIKE ?1 ESCAPE '\\'
                OR url LIKE ?1 ESCAPE '\\'
                OR folder LIKE ?1 ESCAPE '\\'
             ORDER BY id ASC
             LIMIT ?2",
        )?;
        let rows = stmt.query_map(
            params![like_pattern(query), sql_limit(limit)],
            bookmark_from_row,
        )?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// Serializes every bookmark as a pretty-printed JSON array.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::Sqlite`] when the query fails and
    /// [`StorageError::Serialization`] when encoding fails.
    pub fn export_bookmarks_json(&self) -> Result<String, StorageError> {
        let bookmarks = self.list_bookmarks(None)?;
        Ok(serde_json::to_string_pretty(&bookmarks)?)
    }

    /// Imports bookmarks from a JSON array produced by
    /// [`BrowserStore::export_bookmarks_json`].
    ///
    /// Records with an existing id are replaced, so restoring a backup is
    /// idempotent. Returns the number of bookmarks imported.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::Serialization`] when the JSON is invalid and
    /// [`StorageError::InvalidData`] when a bookmark has an empty URL.
    pub fn import_bookmarks_json(&self, json: &str) -> Result<usize, StorageError> {
        let bookmarks: Vec<Bookmark> = serde_json::from_str(json)?;
        if let Some(bookmark) = bookmarks
            .iter()
            .find(|bookmark| bookmark.url.trim().is_empty())
        {
            return Err(StorageError::InvalidData(format!(
                "bookmark {} has an empty url",
                bookmark.id
            )));
        }

        let tx = self.conn.unchecked_transaction()?;
        {
            let mut stmt = tx.prepare(
                "INSERT OR REPLACE INTO bookmarks (id, title, url, folder, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
            )?;
            for bookmark in &bookmarks {
                stmt.execute(params![
                    bookmark.id,
                    bookmark.title,
                    bookmark.url,
                    bookmark.folder,
                    bookmark.created_at
                ])?;
            }
        }
        tx.commit()?;
        Ok(bookmarks.len())
    }

    /// Inserts or updates a download record by id.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::Sqlite`] when the write fails and
    /// [`StorageError::InvalidData`] when a byte count exceeds `i64::MAX`.
    pub fn upsert_download(&self, record: &DownloadRecord) -> Result<(), StorageError> {
        let total_bytes = record
            .total_bytes
            .map(|value| i64_from_u64(value, "total_bytes"))
            .transpose()?;
        let downloaded_bytes = i64_from_u64(record.downloaded_bytes, "downloaded_bytes")?;
        self.conn.execute(
            "INSERT INTO downloads
                 (id, url, file_path, total_bytes, downloaded_bytes, status, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(id) DO UPDATE SET
                 url = excluded.url,
                 file_path = excluded.file_path,
                 total_bytes = excluded.total_bytes,
                 downloaded_bytes = excluded.downloaded_bytes,
                 status = excluded.status,
                 updated_at = excluded.updated_at",
            params![
                record.id,
                record.url,
                record.file_path,
                total_bytes,
                downloaded_bytes,
                record.status.as_str(),
                record.updated_at
            ],
        )?;
        Ok(())
    }

    /// Lists downloads, most recently updated first.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::Sqlite`] when the query fails and
    /// [`StorageError::InvalidData`] when a stored record is malformed.
    pub fn list_downloads(&self, limit: usize) -> Result<Vec<DownloadRecord>, StorageError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, url, file_path, total_bytes, downloaded_bytes, status, updated_at
             FROM downloads
             ORDER BY updated_at DESC, id ASC
             LIMIT ?1",
        )?;
        let rows = stmt.query_map([sql_limit(limit)], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, Option<i64>>(3)?,
                row.get::<_, i64>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, i64>(6)?,
            ))
        })?;

        let mut downloads = Vec::new();
        for row in rows {
            let (id, url, file_path, total_bytes, downloaded_bytes, status, updated_at) = row?;
            downloads.push(DownloadRecord {
                id,
                url,
                file_path,
                total_bytes: total_bytes
                    .map(|value| u64_from_i64(value, "total_bytes"))
                    .transpose()?,
                downloaded_bytes: u64_from_i64(downloaded_bytes, "downloaded_bytes")?,
                status: DownloadStatus::from_str(&status)?,
                updated_at,
            });
        }
        Ok(downloads)
    }

    /// Removes a download by id.
    ///
    /// Returns `true` when the record existed.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::Sqlite`] when the delete fails.
    pub fn delete_download(&self, id: &str) -> Result<bool, StorageError> {
        let removed = self
            .conn
            .execute("DELETE FROM downloads WHERE id = ?1", [id])?;
        Ok(removed > 0)
    }

    /// Replaces the saved session with `tabs`, preserving their order.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::Sqlite`] when the write fails and
    /// [`StorageError::InvalidData`] when the tab count exceeds `i64::MAX`.
    pub fn save_session(&self, tabs: &[SavedTab]) -> Result<(), StorageError> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("DELETE FROM session_tabs", [])?;
        {
            let mut stmt = tx.prepare(
                "INSERT INTO session_tabs (position, url, title, workspace, pinned, active)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            )?;
            for (position, tab) in tabs.iter().enumerate() {
                let position = i64::try_from(position).map_err(|_| {
                    StorageError::InvalidData("session has too many tabs".to_owned())
                })?;
                stmt.execute(params![
                    position,
                    tab.url,
                    tab.title,
                    tab.workspace,
                    tab.pinned,
                    tab.active
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Loads the saved session in tab order.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::Sqlite`] when the query fails.
    pub fn load_session(&self) -> Result<Vec<SavedTab>, StorageError> {
        let mut stmt = self.conn.prepare(
            "SELECT url, title, workspace, pinned, active
             FROM session_tabs
             ORDER BY position ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(SavedTab {
                url: row.get(0)?,
                title: row.get(1)?,
                workspace: row.get(2)?,
                pinned: row.get(3)?,
                active: row.get(4)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// Deletes every saved tab.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::Sqlite`] when the delete fails.
    pub fn clear_session(&self) -> Result<(), StorageError> {
        self.conn.execute("DELETE FROM session_tabs", [])?;
        Ok(())
    }

    /// Saves a password for `(origin, username)`, replacing any existing entry.
    ///
    /// The password is stored XOR-obfuscated with the store's persisted key,
    /// encoded as lowercase hex. Returns the row id.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::Sqlite`] when the write fails.
    pub fn save_password(
        &self,
        origin: &str,
        username: &str,
        plaintext_password: &str,
    ) -> Result<i64, StorageError> {
        let obfuscated = obfuscate_password(&self.obfuscation_key, plaintext_password);
        let updated_at = now_timestamp();
        let id = self.conn.query_row(
            "INSERT INTO passwords (origin, username, password_obfuscated, updated_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(origin, username) DO UPDATE SET
                 password_obfuscated = excluded.password_obfuscated,
                 updated_at = excluded.updated_at
             RETURNING id",
            params![origin, username, obfuscated, updated_at],
            |row| row.get(0),
        )?;
        Ok(id)
    }

    /// Lists saved passwords, optionally restricted to an exact `origin`.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::Sqlite`] when the query fails.
    pub fn list_passwords(
        &self,
        origin_filter: Option<&str>,
    ) -> Result<Vec<PasswordEntry>, StorageError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, origin, username, password_obfuscated, updated_at
             FROM passwords
             WHERE ?1 IS NULL OR origin = ?1
             ORDER BY origin ASC, username ASC, id ASC",
        )?;
        let rows = stmt.query_map([origin_filter], password_from_row)?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// Decodes the plaintext password from a stored entry.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::InvalidData`] when the stored obfuscated value
    /// is malformed or does not decode to valid UTF-8.
    pub fn reveal_password(&self, entry: &PasswordEntry) -> Result<String, StorageError> {
        deobfuscate_password(&self.obfuscation_key, &entry.password_obfuscated)
    }

    /// Deletes a saved password by id.
    ///
    /// Returns `true` when the entry existed.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::Sqlite`] when the delete fails.
    pub fn delete_password(&self, id: i64) -> Result<bool, StorageError> {
        let removed = self
            .conn
            .execute("DELETE FROM passwords WHERE id = ?1", [id])?;
        Ok(removed > 0)
    }

    /// Saves a new autofill profile and returns its row id.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::Sqlite`] when the insert fails.
    pub fn save_autofill_profile(
        &self,
        full_name: &str,
        email: &str,
        phone: &str,
        address: &str,
    ) -> Result<i64, StorageError> {
        let updated_at = now_timestamp();
        let id = self.conn.query_row(
            "INSERT INTO autofill_profiles (full_name, email, phone, address, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             RETURNING id",
            params![full_name, email, phone, address, updated_at],
            |row| row.get(0),
        )?;
        Ok(id)
    }

    /// Lists every saved autofill profile in creation order.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::Sqlite`] when the query fails.
    pub fn list_autofill_profiles(&self) -> Result<Vec<AutofillProfile>, StorageError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, full_name, email, phone, address, updated_at
             FROM autofill_profiles
             ORDER BY id ASC",
        )?;
        let rows = stmt.query_map([], autofill_profile_from_row)?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// Deletes an autofill profile by id.
    ///
    /// Returns `true` when the profile existed.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::Sqlite`] when the delete fails.
    pub fn delete_autofill_profile(&self, id: i64) -> Result<bool, StorageError> {
        let removed = self
            .conn
            .execute("DELETE FROM autofill_profiles WHERE id = ?1", [id])?;
        Ok(removed > 0)
    }
}

/// Configures pragmas shared by file-backed and in-memory databases.
fn configure_connection(conn: &Connection, file_backed: bool) -> Result<(), StorageError> {
    conn.busy_timeout(Duration::from_secs(5))?;
    conn.execute_batch("PRAGMA foreign_keys = ON;")?;
    if file_backed {
        let _mode: String = conn.query_row("PRAGMA journal_mode = WAL", [], |row| row.get(0))?;
    }
    Ok(())
}

fn now_timestamp() -> i64 {
    Utc::now().timestamp()
}

/// Converts a `usize` limit into a non-negative `i64`, saturating if needed.
fn sql_limit(limit: usize) -> i64 {
    i64::try_from(limit).unwrap_or(i64::MAX)
}

/// Builds a `LIKE` pattern that treats `%`, `_`, and `\` in `query` literally.
fn like_pattern(query: &str) -> String {
    let mut pattern = String::with_capacity(query.len() + 2);
    pattern.push('%');
    for character in query.chars() {
        if matches!(character, '%' | '_' | '\\') {
            pattern.push('\\');
        }
        pattern.push(character);
    }
    pattern.push('%');
    pattern
}

fn i64_from_u64(value: u64, field: &str) -> Result<i64, StorageError> {
    i64::try_from(value)
        .map_err(|_| StorageError::InvalidData(format!("{field} value {value} exceeds i64::MAX")))
}

fn u64_from_i64(value: i64, field: &str) -> Result<u64, StorageError> {
    u64::try_from(value)
        .map_err(|_| StorageError::InvalidData(format!("{field} value {value} is negative")))
}

fn history_from_row(row: &Row<'_>) -> rusqlite::Result<HistoryEntry> {
    Ok(HistoryEntry {
        id: row.get(0)?,
        url: row.get(1)?,
        title: row.get(2)?,
        visit_count: row.get(3)?,
        last_visited_at: row.get(4)?,
    })
}

fn bookmark_from_row(row: &Row<'_>) -> rusqlite::Result<Bookmark> {
    Ok(Bookmark {
        id: row.get(0)?,
        title: row.get(1)?,
        url: row.get(2)?,
        folder: row.get(3)?,
        created_at: row.get(4)?,
    })
}

fn password_from_row(row: &Row<'_>) -> rusqlite::Result<PasswordEntry> {
    Ok(PasswordEntry {
        id: row.get(0)?,
        origin: row.get(1)?,
        username: row.get(2)?,
        password_obfuscated: row.get(3)?,
        updated_at: row.get(4)?,
    })
}

fn autofill_profile_from_row(row: &Row<'_>) -> rusqlite::Result<AutofillProfile> {
    Ok(AutofillProfile {
        id: row.get(0)?,
        full_name: row.get(1)?,
        email: row.get(2)?,
        phone: row.get(3)?,
        address: row.get(4)?,
        updated_at: row.get(5)?,
    })
}

/// XORs `data` with `key` bytes in a repeating cycle.
fn xor_with_key(data: &[u8], key: &[u8]) -> Vec<u8> {
    data.iter()
        .zip(key.iter().cycle())
        .map(|(byte, key_byte)| byte ^ key_byte)
        .collect()
}

const HEX_DIGITS: &[u8; 16] = b"0123456789abcdef";

fn hex_encode(bytes: &[u8]) -> String {
    let mut encoded = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        encoded.push(char::from(HEX_DIGITS[usize::from(byte >> 4)]));
        encoded.push(char::from(HEX_DIGITS[usize::from(byte & 0x0f)]));
    }
    encoded
}

fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn hex_decode(encoded: &str) -> Result<Vec<u8>, StorageError> {
    let (pairs, remainder) = encoded.as_bytes().as_chunks::<2>();
    if !remainder.is_empty() {
        return Err(StorageError::InvalidData(
            "stored password has odd hex length".to_owned(),
        ));
    }
    let mut decoded = Vec::with_capacity(pairs.len());
    for pair in pairs {
        let high = hex_nibble(pair[0]).ok_or_else(|| {
            StorageError::InvalidData("invalid hex in stored password".to_owned())
        })?;
        let low = hex_nibble(pair[1]).ok_or_else(|| {
            StorageError::InvalidData("invalid hex in stored password".to_owned())
        })?;
        decoded.push((high << 4) | low);
    }
    Ok(decoded)
}

/// Obfuscates a plaintext password with the store key and hex-encodes it.
///
/// This is deterministic obfuscation, not cryptographic encryption; it keeps
/// passwords from being stored as trivial plaintext without adding crypto
/// dependencies.
fn obfuscate_password(key: &str, plaintext: &str) -> String {
    hex_encode(&xor_with_key(plaintext.as_bytes(), key.as_bytes()))
}

fn deobfuscate_password(key: &str, obfuscated: &str) -> Result<String, StorageError> {
    let bytes = hex_decode(obfuscated)?;
    let plaintext = xor_with_key(&bytes, key.as_bytes());
    String::from_utf8(plaintext).map_err(|error| {
        StorageError::InvalidData(format!("stored password is not valid UTF-8: {error}"))
    })
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::BrowserStore;
    use crate::error::StorageError;
    use crate::models::{DownloadRecord, DownloadStatus, SavedTab};

    fn temp_db_path() -> PathBuf {
        std::env::temp_dir().join(format!(
            "rustomium-storage-{}.sqlite3",
            uuid::Uuid::new_v4()
        ))
    }

    fn remove_db_files(path: &Path) {
        let _ = std::fs::remove_file(path);
        let _ = std::fs::remove_file(format!("{}-wal", path.display()));
        let _ = std::fs::remove_file(format!("{}-shm", path.display()));
    }

    fn tab(url: &str, title: &str, workspace: &str, pinned: bool, active: bool) -> SavedTab {
        SavedTab {
            url: url.to_owned(),
            title: title.to_owned(),
            workspace: workspace.to_owned(),
            pinned,
            active,
        }
    }

    fn download(id: &str, updated_at: i64) -> DownloadRecord {
        DownloadRecord {
            id: id.to_owned(),
            url: format!("https://example.com/{id}"),
            file_path: format!("/tmp/{id}.bin"),
            total_bytes: Some(1_024),
            downloaded_bytes: 0,
            status: DownloadStatus::InProgress,
            updated_at,
        }
    }

    #[test]
    fn migrations_are_idempotent_on_reopen() -> Result<(), StorageError> {
        let path = temp_db_path();
        {
            let store = BrowserStore::open(&path)?;
            store.record_visit("https://example.com", "Example")?;
            let version: i64 = store
                .conn
                .query_row("PRAGMA user_version", [], |row| row.get(0))?;
            assert_eq!(version, 2);
        }
        {
            let store = BrowserStore::open(&path)?;
            let version: i64 = store
                .conn
                .query_row("PRAGMA user_version", [], |row| row.get(0))?;
            assert_eq!(version, 2);
            assert_eq!(store.recent_history(10)?.len(), 1);
        }
        remove_db_files(&path);
        Ok(())
    }

    #[test]
    fn in_memory_database_is_ready() -> Result<(), StorageError> {
        let store = BrowserStore::open_in_memory()?;
        let version: i64 = store
            .conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))?;
        assert_eq!(version, 2);
        assert_eq!(store.recent_history(10)?, Vec::new());
        assert_eq!(store.list_bookmarks(None)?, Vec::new());
        assert_eq!(store.list_passwords(None)?, Vec::new());
        assert_eq!(store.list_autofill_profiles()?, Vec::new());
        Ok(())
    }

    #[test]
    fn record_visit_upserts_and_increments() -> Result<(), StorageError> {
        let store = BrowserStore::open_in_memory()?;
        let first = store.record_visit_at("https://example.com", "Example", 100)?;
        assert_eq!(first.visit_count, 1);
        assert_eq!(first.last_visited_at, 100);

        let second = store.record_visit_at("https://example.com", "Example 2", 200)?;
        assert_eq!(second.id, first.id);
        assert_eq!(second.visit_count, 2);
        assert_eq!(second.title, "Example 2");
        assert_eq!(second.last_visited_at, 200);
        assert_eq!(store.recent_history(10)?.len(), 1);
        Ok(())
    }

    #[test]
    fn search_history_matches_url_and_title() -> Result<(), StorageError> {
        let store = BrowserStore::open_in_memory()?;
        store.record_visit_at("https://www.rust-lang.org", "Rust Programming", 100)?;
        store.record_visit_at("https://example.com", "Example", 200)?;

        assert_eq!(store.search_history("rust", 10)?.len(), 1);
        assert_eq!(store.search_history("RUST", 10)?.len(), 1);
        assert_eq!(store.search_history("example.com", 10)?.len(), 1);
        assert_eq!(store.search_history("example", 10)?.len(), 1);
        assert_eq!(store.search_history("missing", 10)?, Vec::new());
        assert_eq!(store.search_history("", 10)?.len(), 2);
        Ok(())
    }

    #[test]
    fn search_history_escapes_like_wildcards() -> Result<(), StorageError> {
        let store = BrowserStore::open_in_memory()?;
        store.record_visit_at("https://example.com/100%25", "Percent", 100)?;
        store.record_visit_at("https://example.com/100X", "Other", 200)?;
        store.record_visit_at("https://example.com/a_b", "Underscore", 300)?;

        let percent = store.search_history("100%", 10)?;
        assert_eq!(percent.len(), 1);
        assert_eq!(percent[0].url, "https://example.com/100%25");

        let underscore = store.search_history("a_b", 10)?;
        assert_eq!(underscore.len(), 1);
        assert_eq!(underscore[0].url, "https://example.com/a_b");
        Ok(())
    }

    #[test]
    fn search_history_orders_by_visits_then_recency() -> Result<(), StorageError> {
        let store = BrowserStore::open_in_memory()?;
        store.record_visit_at("https://frequent.example", "Frequent", 100)?;
        store.record_visit_at("https://frequent.example", "Frequent", 200)?;
        store.record_visit_at("https://frequent.example", "Frequent", 300)?;
        store.record_visit_at("https://recent.example", "Recent", 400)?;

        let results = store.search_history("example", 10)?;
        assert_eq!(results.len(), 2);
        assert_eq!(results[0].url, "https://frequent.example");
        assert_eq!(results[0].visit_count, 3);
        assert_eq!(results[1].url, "https://recent.example");
        Ok(())
    }

    #[test]
    fn search_history_respects_limit() -> Result<(), StorageError> {
        let store = BrowserStore::open_in_memory()?;
        store.record_visit_at("https://one.example", "One", 100)?;
        store.record_visit_at("https://two.example", "Two", 200)?;
        store.record_visit_at("https://three.example", "Three", 300)?;

        assert_eq!(store.search_history("example", 2)?.len(), 2);
        assert_eq!(store.search_history("example", 0)?.len(), 0);
        assert_eq!(store.recent_history(1)?.len(), 1);
        Ok(())
    }

    #[test]
    fn recent_history_orders_by_recency() -> Result<(), StorageError> {
        let store = BrowserStore::open_in_memory()?;
        store.record_visit_at("https://old.example", "Old", 100)?;
        store.record_visit_at("https://new.example", "New", 300)?;
        store.record_visit_at("https://middle.example", "Middle", 200)?;

        let recent = store.recent_history(10)?;
        let urls: Vec<&str> = recent.iter().map(|entry| entry.url.as_str()).collect();
        assert_eq!(
            urls,
            [
                "https://new.example",
                "https://middle.example",
                "https://old.example"
            ]
        );
        Ok(())
    }

    #[test]
    fn delete_history_url_removes_only_that_url() -> Result<(), StorageError> {
        let store = BrowserStore::open_in_memory()?;
        store.record_visit("https://keep.example", "Keep")?;
        store.record_visit("https://drop.example", "Drop")?;

        assert!(store.delete_history_url("https://drop.example")?);
        assert!(!store.delete_history_url("https://drop.example")?);
        let remaining = store.recent_history(10)?;
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].url, "https://keep.example");
        Ok(())
    }

    #[test]
    fn clear_history_removes_everything() -> Result<(), StorageError> {
        let store = BrowserStore::open_in_memory()?;
        store.record_visit("https://one.example", "One")?;
        store.record_visit("https://two.example", "Two")?;
        store.record_visit("https://three.example", "Three")?;

        assert_eq!(store.clear_history()?, 3);
        assert_eq!(store.recent_history(10)?, Vec::new());
        assert_eq!(store.clear_history()?, 0);
        Ok(())
    }

    #[test]
    fn bookmarks_crud_and_folder_filter() -> Result<(), StorageError> {
        let store = BrowserStore::open_in_memory()?;
        let work = store.add_bookmark("Rust", "https://rust-lang.org", "Work")?;
        let docs = store.add_bookmark("Docs", "https://docs.rs", "Work")?;
        let root = store.add_bookmark("Home", "https://example.com", "")?;
        assert!(work.id > 0);
        assert_eq!(work.folder, "Work");

        assert_eq!(store.list_bookmarks(None)?.len(), 3);
        let work_bookmarks = store.list_bookmarks(Some("Work"))?;
        assert_eq!(work_bookmarks.len(), 2);
        assert_eq!(work_bookmarks[0].id, work.id);
        assert_eq!(work_bookmarks[1].id, docs.id);

        let root_bookmarks = store.list_bookmarks(Some(""))?;
        assert_eq!(root_bookmarks.len(), 1);
        assert_eq!(root_bookmarks[0].id, root.id);

        assert!(store.remove_bookmark(docs.id)?);
        assert!(!store.remove_bookmark(docs.id)?);
        assert_eq!(store.list_bookmarks(None)?.len(), 2);
        Ok(())
    }

    #[test]
    fn search_bookmarks_matches_fields() -> Result<(), StorageError> {
        let store = BrowserStore::open_in_memory()?;
        store.add_bookmark("Rust Book", "https://doc.rust-lang.org/book", "Learning")?;
        store.add_bookmark("News", "https://news.example", "Daily")?;

        assert_eq!(store.search_bookmarks("rust", 10)?.len(), 1);
        assert_eq!(store.search_bookmarks("news.example", 10)?.len(), 1);
        assert_eq!(store.search_bookmarks("daily", 10)?.len(), 1);
        assert_eq!(store.search_bookmarks("e", 1)?.len(), 1);
        assert_eq!(store.search_bookmarks("absent", 10)?, Vec::new());
        Ok(())
    }

    #[test]
    fn bookmark_json_round_trip() -> Result<(), StorageError> {
        let source = BrowserStore::open_in_memory()?;
        source.add_bookmark("Rust", "https://rust-lang.org", "Work")?;
        source.add_bookmark("Docs", "https://docs.rs", "Work")?;
        source.add_bookmark("Home", "https://example.com", "")?;

        let json = source.export_bookmarks_json()?;
        let target = BrowserStore::open_in_memory()?;
        assert_eq!(target.import_bookmarks_json(&json)?, 3);
        assert_eq!(target.list_bookmarks(None)?, source.list_bookmarks(None)?);
        Ok(())
    }

    #[test]
    fn import_bookmarks_replaces_existing_and_rejects_bad_input() -> Result<(), StorageError> {
        let store = BrowserStore::open_in_memory()?;
        store.add_bookmark("Old", "https://old.example", "Inbox")?;
        let json = r#"[
            {"id": 1, "title": "New", "url": "https://new.example", "folder": "Inbox", "created_at": 10}
        ]"#;

        assert_eq!(store.import_bookmarks_json(json)?, 1);
        assert_eq!(store.import_bookmarks_json(json)?, 1);
        let bookmarks = store.list_bookmarks(None)?;
        assert_eq!(bookmarks.len(), 1);
        assert_eq!(bookmarks[0].title, "New");

        assert!(matches!(
            store.import_bookmarks_json("not json"),
            Err(StorageError::Serialization(_))
        ));
        assert!(matches!(
            store.import_bookmarks_json(
                r#"[{"id": 2, "title": "", "url": " ", "folder": "", "created_at": 0}]"#
            ),
            Err(StorageError::InvalidData(_))
        ));
        Ok(())
    }

    #[test]
    fn downloads_upsert_and_status_updates() -> Result<(), StorageError> {
        let store = BrowserStore::open_in_memory()?;
        let mut record = download("dl-1", 100);
        store.upsert_download(&record)?;

        let stored = store.list_downloads(10)?;
        assert_eq!(stored.len(), 1);
        assert_eq!(stored[0], record);

        record.downloaded_bytes = 1_024;
        record.status = DownloadStatus::Completed;
        record.updated_at = 200;
        store.upsert_download(&record)?;

        let stored = store.list_downloads(10)?;
        assert_eq!(stored.len(), 1);
        assert_eq!(stored[0].status, DownloadStatus::Completed);
        assert_eq!(stored[0].downloaded_bytes, 1_024);
        assert_eq!(stored[0].updated_at, 200);
        Ok(())
    }

    #[test]
    fn list_downloads_limits_and_deletes() -> Result<(), StorageError> {
        let store = BrowserStore::open_in_memory()?;
        store.upsert_download(&download("old", 100))?;
        store.upsert_download(&download("middle", 200))?;
        store.upsert_download(&download("new", 300))?;

        let limited = store.list_downloads(2)?;
        assert_eq!(limited.len(), 2);
        assert_eq!(limited[0].id, "new");
        assert_eq!(limited[1].id, "middle");

        assert!(store.delete_download("middle")?);
        assert!(!store.delete_download("middle")?);
        assert_eq!(store.list_downloads(10)?.len(), 2);
        Ok(())
    }

    #[test]
    fn download_total_bytes_can_be_unknown() -> Result<(), StorageError> {
        let store = BrowserStore::open_in_memory()?;
        let mut record = download("stream", 100);
        record.total_bytes = None;
        record.status = DownloadStatus::Failed;
        store.upsert_download(&record)?;

        let stored = store.list_downloads(10)?;
        assert_eq!(stored[0].total_bytes, None);
        assert_eq!(stored[0].status, DownloadStatus::Failed);
        Ok(())
    }

    #[test]
    fn unknown_download_status_is_rejected() -> Result<(), StorageError> {
        let store = BrowserStore::open_in_memory()?;
        store.conn.execute(
            "INSERT INTO downloads
                 (id, url, file_path, total_bytes, downloaded_bytes, status, updated_at)
             VALUES ('bad', 'https://example.com', '/tmp/bad', NULL, 0, 'bogus', 100)",
            [],
        )?;

        assert!(matches!(
            store.list_downloads(10),
            Err(StorageError::InvalidData(_))
        ));
        Ok(())
    }

    #[test]
    fn session_save_load_and_clear() -> Result<(), StorageError> {
        let store = BrowserStore::open_in_memory()?;
        let tabs = [
            tab("https://one.example", "One", "Work", true, false),
            tab("https://two.example", "Two", "Personal", false, true),
        ];
        store.save_session(&tabs)?;
        assert_eq!(store.load_session()?, tabs);

        store.clear_session()?;
        assert_eq!(store.load_session()?, Vec::new());
        Ok(())
    }

    #[test]
    fn session_save_replaces_previous_session() -> Result<(), StorageError> {
        let store = BrowserStore::open_in_memory()?;
        store.save_session(&[
            tab("https://one.example", "One", "Work", false, true),
            tab("https://two.example", "Two", "Work", false, false),
        ])?;

        let replacement = [tab(
            "https://three.example",
            "Three",
            "Personal",
            true,
            true,
        )];
        store.save_session(&replacement)?;
        assert_eq!(store.load_session()?, replacement);
        Ok(())
    }

    #[test]
    fn password_save_and_reveal_round_trip() -> Result<(), StorageError> {
        let store = BrowserStore::open_in_memory()?;
        let id = store.save_password("https://example.com", "alice", "s3cret!")?;
        let entries = store.list_passwords(None)?;
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].id, id);
        assert_eq!(entries[0].origin, "https://example.com");
        assert_eq!(entries[0].username, "alice");
        assert_ne!(entries[0].password_obfuscated, "s3cret!");

        let stored_raw: String = store.conn.query_row(
            "SELECT password_obfuscated FROM passwords WHERE id = ?1",
            [id],
            |row| row.get(0),
        )?;
        assert_eq!(stored_raw, entries[0].password_obfuscated);
        assert!(!stored_raw.contains("s3cret!"));
        assert_eq!(store.reveal_password(&entries[0])?, "s3cret!");
        Ok(())
    }

    #[test]
    fn password_upsert_replaces_same_origin_and_username() -> Result<(), StorageError> {
        let store = BrowserStore::open_in_memory()?;
        let first_id = store.save_password("https://example.com", "alice", "old-pass")?;
        let second_id = store.save_password("https://example.com", "alice", "new-pass")?;
        assert_eq!(first_id, second_id);
        let separate_id = store.save_password("https://example.com", "bob", "bob-pass")?;
        assert_ne!(first_id, separate_id);

        let entries = store.list_passwords(None)?;
        assert_eq!(entries.len(), 2);
        let alice = entries
            .iter()
            .find(|entry| entry.username == "alice")
            .ok_or_else(|| StorageError::InvalidData("missing alice".to_owned()))?;
        assert_eq!(alice.id, first_id);
        assert_eq!(store.reveal_password(alice)?, "new-pass");
        Ok(())
    }

    #[test]
    fn list_passwords_filters_by_origin() -> Result<(), StorageError> {
        let store = BrowserStore::open_in_memory()?;
        store.save_password("https://a.example", "alice", "a-pass")?;
        store.save_password("https://b.example", "bob", "b-pass")?;
        store.save_password("https://a.example", "carol", "c-pass")?;

        assert_eq!(store.list_passwords(None)?.len(), 3);
        let filtered = store.list_passwords(Some("https://a.example"))?;
        assert_eq!(filtered.len(), 2);
        assert!(
            filtered
                .iter()
                .all(|entry| entry.origin == "https://a.example")
        );
        assert_eq!(filtered[0].username, "alice");
        assert_eq!(filtered[1].username, "carol");
        assert_eq!(
            store.list_passwords(Some("https://missing.example"))?,
            Vec::new()
        );
        Ok(())
    }

    #[test]
    fn delete_password_removes_entry() -> Result<(), StorageError> {
        let store = BrowserStore::open_in_memory()?;
        let id = store.save_password("https://example.com", "alice", "pass")?;
        assert!(store.delete_password(id)?);
        assert!(!store.delete_password(id)?);
        assert_eq!(store.list_passwords(None)?, Vec::new());
        Ok(())
    }

    #[test]
    fn reveal_password_rejects_corrupted_data() -> Result<(), StorageError> {
        let store = BrowserStore::open_in_memory()?;
        let id = store.save_password("https://example.com", "alice", "pass")?;
        store.conn.execute(
            "UPDATE passwords SET password_obfuscated = 'zz' WHERE id = ?1",
            [id],
        )?;
        let entry = store
            .list_passwords(None)?
            .into_iter()
            .next()
            .ok_or_else(|| StorageError::InvalidData("missing entry".to_owned()))?;
        assert!(matches!(
            store.reveal_password(&entry),
            Err(StorageError::InvalidData(_))
        ));
        Ok(())
    }

    #[test]
    fn password_obfuscation_round_trips_unicode_and_empty() -> Result<(), StorageError> {
        let store = BrowserStore::open_in_memory()?;
        let unicode = "p@ss-🔐-密码-ünïcode";
        store.save_password("https://unicode.example", "u", unicode)?;
        store.save_password("https://empty.example", "e", "")?;
        let entries = store.list_passwords(None)?;
        assert_eq!(entries.len(), 2);
        for entry in &entries {
            let expected = if entry.origin == "https://unicode.example" {
                unicode
            } else {
                ""
            };
            assert_eq!(store.reveal_password(entry)?, expected);
        }
        Ok(())
    }

    #[test]
    fn saved_password_survives_reopen_with_persisted_key() -> Result<(), StorageError> {
        let path = temp_db_path();
        let obfuscated = {
            let store = BrowserStore::open(&path)?;
            store.save_password("https://example.com", "alice", "persisted-secret")?;
            store.list_passwords(None)?[0].password_obfuscated.clone()
        };
        {
            let store = BrowserStore::open(&path)?;
            let entries = store.list_passwords(None)?;
            assert_eq!(entries.len(), 1);
            assert_eq!(entries[0].password_obfuscated, obfuscated);
            assert_eq!(store.reveal_password(&entries[0])?, "persisted-secret");
        }
        remove_db_files(&path);
        Ok(())
    }

    #[test]
    fn autofill_profiles_crud() -> Result<(), StorageError> {
        let store = BrowserStore::open_in_memory()?;
        let first = store.save_autofill_profile(
            "Alice Example",
            "alice@example.com",
            "+1-555-0100",
            "1 Main St",
        )?;
        let second = store.save_autofill_profile(
            "Bob Example",
            "bob@example.com",
            "+1-555-0101",
            "2 Side St",
        )?;
        assert!(first > 0 && second > first);

        let profiles = store.list_autofill_profiles()?;
        assert_eq!(profiles.len(), 2);
        assert_eq!(profiles[0].id, first);
        assert_eq!(profiles[0].full_name, "Alice Example");
        assert_eq!(profiles[0].email, "alice@example.com");
        assert_eq!(profiles[0].phone, "+1-555-0100");
        assert_eq!(profiles[0].address, "1 Main St");
        assert_eq!(profiles[1].id, second);

        assert!(store.delete_autofill_profile(first)?);
        assert!(!store.delete_autofill_profile(first)?);
        let remaining = store.list_autofill_profiles()?;
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].id, second);
        Ok(())
    }
}
