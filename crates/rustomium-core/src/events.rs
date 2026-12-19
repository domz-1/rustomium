//! Typed browser lifecycle events shared between subsystems and the UI.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::{DownloadId, TabId, settings::BrowserSettings};

/// Lifecycle state of a download.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DownloadState {
    /// Queued but not started.
    Pending,
    /// Actively transferring bytes.
    InProgress,
    /// Finished successfully.
    Completed,
    /// Stopped because of an error.
    Failed,
    /// Cancelled by the user.
    Cancelled,
}

/// Events emitted by browser subsystems.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum BrowserEvent {
    /// A tab was opened.
    TabCreated {
        /// Identifier of the new tab.
        tab_id: TabId,
        /// Initial URL or pending input.
        url: String,
    },
    /// A tab was closed.
    TabClosed {
        /// Identifier of the closed tab.
        tab_id: TabId,
    },
    /// A tab navigated to a new URL.
    TabNavigated {
        /// Identifier of the navigating tab.
        tab_id: TabId,
        /// Destination URL.
        url: String,
        /// Page title once known.
        title: Option<String>,
    },
    /// A tab was hibernated to free memory.
    TabSuspended {
        /// Identifier of the suspended tab.
        tab_id: TabId,
    },
    /// A suspended tab was restored.
    TabResumed {
        /// Identifier of the resumed tab.
        tab_id: TabId,
    },
    /// The shield blocked requests on a tab.
    ShieldBlocked {
        /// Identifier of the affected tab.
        tab_id: TabId,
        /// Page URL where requests were blocked.
        url: String,
        /// Number of requests blocked in this batch.
        count: u32,
    },
    /// A download changed state or progress.
    DownloadUpdated {
        /// Identifier of the download.
        download_id: DownloadId,
        /// Bytes transferred so far.
        received_bytes: u64,
        /// Total size when known.
        total_bytes: Option<u64>,
        /// Current lifecycle state.
        state: DownloadState,
        /// Time this progress update was produced.
        updated_at: DateTime<Utc>,
    },
    /// Browser or profile settings changed.
    SettingsChanged {
        /// The complete new settings snapshot.
        settings: BrowserSettings,
    },
}

#[cfg(test)]
mod tests {
    use super::{BrowserEvent, DownloadState};
    use crate::{BrowserSettings, DownloadId, TabId};

    #[test]
    fn events_round_trip_through_json() {
        let tab_id = TabId::new();
        let events = vec![
            BrowserEvent::TabCreated {
                tab_id,
                url: "https://example.com".to_owned(),
            },
            BrowserEvent::TabClosed { tab_id },
            BrowserEvent::TabNavigated {
                tab_id,
                url: "https://example.com/docs".to_owned(),
                title: Some("Docs".to_owned()),
            },
            BrowserEvent::TabSuspended { tab_id },
            BrowserEvent::TabResumed { tab_id },
            BrowserEvent::ShieldBlocked {
                tab_id,
                url: "https://example.com".to_owned(),
                count: 4,
            },
            BrowserEvent::DownloadUpdated {
                download_id: DownloadId::new(),
                received_bytes: 512,
                total_bytes: Some(2048),
                state: DownloadState::InProgress,
                updated_at: chrono::Utc::now(),
            },
            BrowserEvent::SettingsChanged {
                settings: BrowserSettings::default(),
            },
        ];

        for event in events {
            let json = serde_json::to_string(&event).expect("event serializes");
            let decoded: BrowserEvent = serde_json::from_str(&json).expect("event deserializes");
            assert_eq!(decoded, event);
        }
    }

    #[test]
    fn events_use_tagged_json() {
        let tab_id = TabId::new();
        let value = serde_json::to_value(BrowserEvent::TabClosed { tab_id })
            .expect("event converts to JSON value");

        assert_eq!(value["type"], "tab_closed");
        assert_eq!(value["tab_id"], tab_id.to_string());
    }

    #[test]
    fn download_states_serialize_as_snake_case() {
        for (state, expected) in [
            (DownloadState::Pending, "\"pending\""),
            (DownloadState::InProgress, "\"in_progress\""),
            (DownloadState::Completed, "\"completed\""),
            (DownloadState::Failed, "\"failed\""),
            (DownloadState::Cancelled, "\"cancelled\""),
        ] {
            assert_eq!(
                serde_json::to_string(&state).expect("state serializes"),
                expected
            );
        }
    }
}
