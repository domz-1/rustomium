//! In-memory download tracking and streamed file downloads.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use rustomium_core::{DownloadId, DownloadState};
use serde::{Deserialize, Serialize};
use tokio::io::AsyncWriteExt;

use crate::client::NetClient;
use crate::error::NetError;

const CANCEL_POLL_INTERVAL: Duration = Duration::from_millis(25);

/// A tracked download and its latest progress.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DownloadProgress {
    /// Unique identifier of the download.
    pub id: DownloadId,
    /// The original request URL.
    pub url: String,
    /// Destination path where the downloaded bytes are written.
    pub file_path: PathBuf,
    /// Number of bytes written so far.
    pub downloaded_bytes: u64,
    /// Total expected bytes when known from the response.
    pub total_bytes: Option<u64>,
    /// Current lifecycle state.
    pub state: DownloadState,
}

/// Tracks active and historical downloads in memory and streams downloads to
/// disk through a shield-aware [`NetClient`].
#[derive(Debug, Default)]
pub struct DownloadManager {
    downloads: Mutex<HashMap<DownloadId, DownloadProgress>>,
}

impl DownloadManager {
    /// Creates an empty download manager.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a new pending download and returns its identifier.
    pub fn register_download(
        &self,
        url: impl Into<String>,
        file_path: impl Into<PathBuf>,
    ) -> DownloadId {
        let id = DownloadId::new();
        let progress = DownloadProgress {
            id,
            url: url.into(),
            file_path: file_path.into(),
            downloaded_bytes: 0,
            total_bytes: None,
            state: DownloadState::Pending,
        };
        self.lock_downloads().insert(id, progress);
        id
    }

    /// Updates a download's byte counters and moves it to
    /// [`DownloadState::InProgress`].
    ///
    /// # Errors
    ///
    /// Returns [`NetError::DownloadNotFound`] when `id` is unknown, or
    /// [`NetError::Cancelled`] when the download has been cancelled.
    pub fn update_progress(
        &self,
        id: DownloadId,
        downloaded_bytes: u64,
        total_bytes: Option<u64>,
    ) -> Result<(), NetError> {
        let mut downloads = self.lock_downloads();
        let progress = downloads
            .get_mut(&id)
            .ok_or(NetError::DownloadNotFound(id))?;
        match progress.state {
            DownloadState::Cancelled => return Err(NetError::Cancelled),
            DownloadState::Completed | DownloadState::Failed => return Ok(()),
            DownloadState::Pending | DownloadState::InProgress => {}
        }
        progress.downloaded_bytes = downloaded_bytes;
        if total_bytes.is_some() {
            progress.total_bytes = total_bytes;
        }
        progress.state = DownloadState::InProgress;
        Ok(())
    }

    /// Marks a download as successfully completed.
    ///
    /// # Errors
    ///
    /// Returns [`NetError::DownloadNotFound`] when `id` is unknown, or
    /// [`NetError::Cancelled`] when the download was cancelled before
    /// completion.
    pub fn mark_completed(&self, id: DownloadId) -> Result<(), NetError> {
        let mut downloads = self.lock_downloads();
        let progress = downloads
            .get_mut(&id)
            .ok_or(NetError::DownloadNotFound(id))?;
        if progress.state == DownloadState::Cancelled {
            return Err(NetError::Cancelled);
        }
        progress.state = DownloadState::Completed;
        Ok(())
    }

    /// Marks a download as failed. Cancelled downloads keep their cancelled
    /// state.
    ///
    /// # Errors
    ///
    /// Returns [`NetError::DownloadNotFound`] when `id` is unknown.
    pub fn mark_failed(&self, id: DownloadId) -> Result<(), NetError> {
        let mut downloads = self.lock_downloads();
        let progress = downloads
            .get_mut(&id)
            .ok_or(NetError::DownloadNotFound(id))?;
        if progress.state != DownloadState::Cancelled {
            progress.state = DownloadState::Failed;
        }
        Ok(())
    }

    /// Cancels a tracked download.
    ///
    /// # Errors
    ///
    /// Returns [`NetError::DownloadNotFound`] when `id` is unknown.
    pub fn cancel_download(&self, id: DownloadId) -> Result<(), NetError> {
        let mut downloads = self.lock_downloads();
        let progress = downloads
            .get_mut(&id)
            .ok_or(NetError::DownloadNotFound(id))?;
        progress.state = DownloadState::Cancelled;
        Ok(())
    }

    /// Returns a snapshot of every tracked download, sorted deterministically.
    #[must_use]
    pub fn list_downloads(&self) -> Vec<DownloadProgress> {
        let mut downloads: Vec<DownloadProgress> =
            self.lock_downloads().values().cloned().collect();
        downloads.sort_by(|left, right| {
            left.url
                .cmp(&right.url)
                .then_with(|| left.file_path.cmp(&right.file_path))
        });
        downloads
    }

    /// Returns a snapshot of one tracked download.
    #[must_use]
    pub fn get_download(&self, id: DownloadId) -> Option<DownloadProgress> {
        self.lock_downloads().get(&id).cloned()
    }

    /// Downloads `url` to `dest_path` while streaming chunks to disk and
    /// updating progress in the manager.
    ///
    /// The request is evaluated by the shield before any network call or file
    /// creation happens. Cancelling the tracked download stops the transfer
    /// and removes the partial file.
    ///
    /// # Errors
    ///
    /// Returns [`NetError::InvalidUrl`] for an unparseable URL,
    /// [`NetError::BlockedByShield`] when the shield blocks the request,
    /// [`NetError::Http`] on transport errors, [`NetError::Io`] on filesystem
    /// errors, or [`NetError::Cancelled`] when cancelled during transfer.
    pub async fn download_to_file(
        &self,
        client: &NetClient,
        url: &str,
        dest_path: PathBuf,
    ) -> Result<DownloadProgress, NetError> {
        let allowed = client.authorize(url, None).await?;
        let id = self.register_download(url, dest_path.clone());

        let result = self
            .stream_download(id, client, &allowed.cleaned_url, &dest_path)
            .await;

        match result {
            Ok(()) => match self.mark_completed(id) {
                Ok(()) => self.get_download(id).ok_or(NetError::DownloadNotFound(id)),
                Err(error) => {
                    self.cleanup_failure(id, &dest_path, &error).await;
                    Err(error)
                }
            },
            Err(error) => {
                self.cleanup_failure(id, &dest_path, &error).await;
                Err(error)
            }
        }
    }

    async fn stream_download(
        &self,
        id: DownloadId,
        client: &NetClient,
        cleaned_url: &str,
        dest_path: &Path,
    ) -> Result<(), NetError> {
        self.ensure_not_cancelled(id)?;

        if let Some(parent) = dest_path.parent()
            && !parent.as_os_str().is_empty()
        {
            tokio::fs::create_dir_all(parent).await?;
        }

        let mut response = client.send_cleaned(cleaned_url).await?;
        let total_bytes = response.content_length();
        self.update_progress(id, 0, total_bytes)?;

        let mut file = tokio::fs::File::create(dest_path).await?;
        let mut downloaded = 0_u64;

        loop {
            self.ensure_not_cancelled(id)?;
            let maybe_chunk = tokio::select! {
                chunk = response.chunk() => chunk?,
                () = tokio::time::sleep(CANCEL_POLL_INTERVAL) => continue,
            };
            let Some(chunk) = maybe_chunk else {
                break;
            };
            self.ensure_not_cancelled(id)?;
            file.write_all(&chunk).await?;
            downloaded = downloaded.saturating_add(u64::try_from(chunk.len()).unwrap_or(u64::MAX));
            self.update_progress(id, downloaded, total_bytes)?;
        }

        file.flush().await?;
        Ok(())
    }

    fn ensure_not_cancelled(&self, id: DownloadId) -> Result<(), NetError> {
        let downloads = self.lock_downloads();
        match downloads.get(&id) {
            None => Err(NetError::DownloadNotFound(id)),
            Some(progress) if progress.state == DownloadState::Cancelled => {
                Err(NetError::Cancelled)
            }
            Some(_) => Ok(()),
        }
    }

    async fn cleanup_failure(&self, id: DownloadId, dest_path: &Path, error: &NetError) {
        if matches!(error, NetError::Cancelled) {
            let _ = self.cancel_download(id);
        } else {
            let _ = self.mark_failed(id);
        }
        let _ = tokio::fs::remove_file(dest_path).await;
    }

    fn lock_downloads(&self) -> MutexGuard<'_, HashMap<DownloadId, DownloadProgress>> {
        self.downloads
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::time::Duration;

    use rustomium_core::{DownloadId, DownloadState};
    use rustomium_shield::ShieldEngine;
    use tokio::time::timeout;

    use super::DownloadManager;
    use crate::NetClient;
    use crate::error::NetError;
    use crate::test_util::{spawn_chunked_server, spawn_static_server};

    struct TempDirGuard {
        path: PathBuf,
    }

    impl TempDirGuard {
        fn new(label: &str) -> (Self, PathBuf) {
            let dir =
                std::env::temp_dir().join(format!("rustomium-net-{label}-{}", DownloadId::new()));
            let file = dir.join("download.bin");
            (Self { path: dir }, file)
        }
    }

    impl Drop for TempDirGuard {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    #[test]
    fn download_manager_tracks_lifecycle_states() {
        let manager = DownloadManager::new();
        let first = manager.register_download(
            "https://example.com/first.bin",
            PathBuf::from("/tmp/first.bin"),
        );
        let second = manager.register_download(
            "https://example.com/second.bin",
            PathBuf::from("/tmp/second.bin"),
        );
        let third = manager.register_download(
            "https://example.com/third.bin",
            PathBuf::from("/tmp/third.bin"),
        );

        let pending = manager.get_download(first).expect("registered download");
        assert_eq!(pending.state, DownloadState::Pending);
        assert_eq!(pending.downloaded_bytes, 0);
        assert_eq!(pending.total_bytes, None);

        manager
            .update_progress(first, 256, Some(1024))
            .expect("progress updates");
        let active = manager.get_download(first).expect("tracked download");
        assert_eq!(active.state, DownloadState::InProgress);
        assert_eq!(active.downloaded_bytes, 256);
        assert_eq!(active.total_bytes, Some(1024));

        manager.mark_completed(first).expect("download completes");
        assert_eq!(
            manager.get_download(first).expect("tracked").state,
            DownloadState::Completed
        );

        manager.cancel_download(second).expect("download cancels");
        assert_eq!(
            manager.get_download(second).expect("tracked").state,
            DownloadState::Cancelled
        );
        assert!(matches!(
            manager.update_progress(second, 1, None),
            Err(NetError::Cancelled)
        ));

        manager.mark_failed(third).expect("download fails");
        assert_eq!(
            manager.get_download(third).expect("tracked").state,
            DownloadState::Failed
        );
        assert_eq!(manager.list_downloads().len(), 3);
    }

    #[test]
    fn download_manager_reports_missing_ids() {
        let manager = DownloadManager::new();
        let missing = DownloadId::new();

        assert!(manager.get_download(missing).is_none());
        assert!(matches!(
            manager.update_progress(missing, 1, None),
            Err(NetError::DownloadNotFound(id)) if id == missing
        ));
        assert!(matches!(
            manager.mark_completed(missing),
            Err(NetError::DownloadNotFound(id)) if id == missing
        ));
        assert!(matches!(
            manager.mark_failed(missing),
            Err(NetError::DownloadNotFound(id)) if id == missing
        ));
        assert!(matches!(
            manager.cancel_download(missing),
            Err(NetError::DownloadNotFound(id)) if id == missing
        ));
    }

    #[tokio::test]
    async fn download_to_file_streams_to_disk_and_completes() {
        let body = "streamed file contents for rustomium";
        let server = spawn_static_server(body, "application/octet-stream").await;
        let client = NetClient::new(ShieldEngine::empty()).expect("client builds");
        let manager = DownloadManager::new();
        let (_guard, dest) = TempDirGuard::new("success");
        let url = server.url("/file.bin?utm_source=tracker");

        let progress = manager
            .download_to_file(&client, &url, dest.clone())
            .await
            .expect("download succeeds");

        let body_len = u64::try_from(body.len()).expect("body length fits in u64");
        assert_eq!(progress.state, DownloadState::Completed);
        assert_eq!(progress.url, url);
        assert_eq!(progress.file_path, dest);
        assert_eq!(progress.downloaded_bytes, body_len);
        assert_eq!(progress.total_bytes, Some(body_len));
        assert_eq!(
            tokio::fs::read(&dest).await.expect("read downloaded file"),
            body.as_bytes()
        );
        assert_eq!(server.request_targets(), vec!["/file.bin".to_owned()]);
        assert_eq!(manager.list_downloads().len(), 1);
        assert_eq!(
            manager
                .get_download(progress.id)
                .expect("history retained")
                .state,
            DownloadState::Completed
        );
    }

    #[tokio::test]
    async fn download_blocked_by_shield_creates_no_file_or_request() {
        let server = spawn_static_server("blocked", "text/plain").await;
        let mut shield = ShieldEngine::empty();
        assert!(shield.add_rule_str("/secret"));
        let client = NetClient::new(shield).expect("client builds");
        let manager = DownloadManager::new();
        let (_guard, dest) = TempDirGuard::new("blocked");
        let url = server.url("/secret/file.bin");

        let error = manager
            .download_to_file(&client, &url, dest.clone())
            .await
            .expect_err("download is blocked");

        assert!(matches!(error, NetError::BlockedByShield { .. }));
        assert_eq!(server.connection_count(), 0);
        assert_eq!(
            manager.list_downloads(),
            Vec::<super::DownloadProgress>::new()
        );
        assert!(!dest.exists());
    }

    #[tokio::test]
    async fn download_to_file_respects_cancellation_mid_stream() {
        let chunks = vec![
            b"first-chunk-".as_slice(),
            b"second-chunk".as_slice(),
            b"third-chunk!".as_slice(),
        ];
        let server = spawn_chunked_server(chunks, Duration::from_millis(120)).await;
        let client = Arc::new(NetClient::new(ShieldEngine::empty()).expect("client builds"));
        let manager = Arc::new(DownloadManager::new());
        let (_guard, dest) = TempDirGuard::new("cancel");
        let url = server.url("/slow.bin");

        let task = {
            let client = Arc::clone(&client);
            let manager = Arc::clone(&manager);
            let url = url.clone();
            let dest = dest.clone();
            tokio::spawn(async move { manager.download_to_file(&client, &url, dest).await })
        };

        let mut cancelled_id = None;
        for _ in 0..200 {
            if let Some(progress) = manager
                .list_downloads()
                .into_iter()
                .find(|progress| progress.url == url)
                && progress.downloaded_bytes > 0
            {
                assert_eq!(progress.state, DownloadState::InProgress);
                manager
                    .cancel_download(progress.id)
                    .expect("cancel tracked download");
                cancelled_id = Some(progress.id);
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }

        let id = cancelled_id.expect("download should report progress before cancel");
        let joined = timeout(Duration::from_secs(3), task)
            .await
            .expect("download task finishes promptly")
            .expect("download task does not panic");
        assert!(matches!(joined, Err(NetError::Cancelled)));

        let progress = manager.get_download(id).expect("history is retained");
        assert_eq!(progress.state, DownloadState::Cancelled);
        assert!(!dest.exists());
    }
}
