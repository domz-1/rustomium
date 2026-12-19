//! Tab data model, lifecycle states, navigation history, and closed-tab snapshots.

use rustomium_core::{TabId, WorkspaceId};
use serde::{Deserialize, Serialize};

/// Lifecycle state of a tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TabLifecycle {
    /// The tab is currently displayed as the active tab.
    Active,
    /// The tab is loaded in memory but not focused.
    Background,
    /// The tab's renderer was discarded to reclaim memory.
    Suspended {
        /// Unix timestamp in seconds when the tab was suspended.
        suspended_at: i64,
    },
}

impl TabLifecycle {
    /// Returns `true` when the tab is suspended.
    #[must_use]
    pub const fn is_suspended(&self) -> bool {
        matches!(self, Self::Suspended { .. })
    }

    /// Returns `true` when the tab is active.
    #[must_use]
    pub const fn is_active(&self) -> bool {
        matches!(self, Self::Active)
    }
}

/// Back/forward navigation history for a single tab.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TabHistory {
    back: Vec<String>,
    current: Option<String>,
    forward: Vec<String>,
}

impl TabHistory {
    /// Creates an empty history rooted at `initial_url`.
    #[must_use]
    pub fn new(initial_url: impl Into<String>) -> Self {
        Self {
            back: Vec::new(),
            current: Some(initial_url.into()),
            forward: Vec::new(),
        }
    }

    /// Records a navigation to `url`.
    ///
    /// Pushing the current URL again is a no-op. Any forward history is
    /// discarded, matching standard browser behavior.
    pub fn push(&mut self, url: impl Into<String>) {
        let url = url.into();
        if self.current.as_deref() == Some(url.as_str()) {
            return;
        }
        if let Some(previous) = self.current.replace(url) {
            self.back.push(previous);
        }
        self.forward.clear();
    }

    /// Moves back one entry and returns the URL navigated to, if any.
    pub fn go_back(&mut self) -> Option<String> {
        let target = self.back.pop()?;
        if let Some(current) = self.current.replace(target.clone()) {
            self.forward.push(current);
        }
        Some(target)
    }

    /// Moves forward one entry and returns the URL navigated to, if any.
    pub fn go_forward(&mut self) -> Option<String> {
        let target = self.forward.pop()?;
        if let Some(current) = self.current.replace(target.clone()) {
            self.back.push(current);
        }
        Some(target)
    }

    /// Returns `true` if a back entry is available.
    #[must_use]
    pub fn can_go_back(&self) -> bool {
        !self.back.is_empty()
    }

    /// Returns `true` if a forward entry is available.
    #[must_use]
    pub fn can_go_forward(&self) -> bool {
        !self.forward.is_empty()
    }

    /// Returns the current URL, if the history has been initialized.
    #[must_use]
    pub fn current(&self) -> Option<&str> {
        self.current.as_deref()
    }
}

/// A browser tab managed by [`crate::TabManager`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "tab flags mirror independent browser state required by the public API"
)]
pub struct Tab {
    /// Unique tab identifier.
    pub id: TabId,
    /// Workspace that owns the tab.
    pub workspace_id: WorkspaceId,
    /// Current page URL.
    pub url: String,
    /// Current page title.
    pub title: String,
    /// Optional favicon URL for the page.
    pub favicon_url: Option<String>,
    /// Whether the tab is pinned.
    pub pinned: bool,
    /// Whether the tab is muted.
    pub muted: bool,
    /// Whether the tab is currently producing audio.
    pub audible: bool,
    /// Whether the tab belongs to an incognito session.
    pub incognito: bool,
    /// Current lifecycle state used by the RAM auto-suspender.
    pub lifecycle: TabLifecycle,
    /// Unix timestamp in seconds of the tab's most recent activity.
    pub last_active_at: i64,
    /// Vertical scroll offset in CSS pixels.
    pub scroll_y: f32,
    /// Back/forward navigation history.
    pub history: TabHistory,
}

impl Tab {
    /// Creates a new background tab rooted at `url`.
    pub(crate) fn new(
        id: TabId,
        workspace_id: WorkspaceId,
        url: String,
        incognito: bool,
        now_ts: i64,
    ) -> Self {
        let history = TabHistory::new(url.clone());
        Self {
            id,
            workspace_id,
            url,
            title: String::new(),
            favicon_url: None,
            pinned: false,
            muted: false,
            audible: false,
            incognito,
            lifecycle: TabLifecycle::Background,
            last_active_at: now_ts,
            scroll_y: 0.0,
            history,
        }
    }
}

/// Snapshot of a closed tab retained for `Ctrl+Shift+T` reopening.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClosedTabSnapshot {
    /// The tab state at the moment it was closed.
    pub tab: Tab,
    /// Unix timestamp in seconds when the tab was closed.
    pub closed_at: i64,
    /// Zero-based position of the tab among its workspace's tabs when closed.
    pub original_index: usize,
}

#[cfg(test)]
mod tests {
    use super::{TabHistory, TabLifecycle};

    #[test]
    fn history_tracks_back_and_forward_transitions() {
        let mut history = TabHistory::new("https://example.com");
        assert_eq!(history.current(), Some("https://example.com"));
        assert!(!history.can_go_back());
        assert!(!history.can_go_forward());

        history.push("https://example.com/a");
        history.push("https://example.com/b");
        assert!(history.can_go_back());
        assert!(!history.can_go_forward());

        assert_eq!(history.go_back().as_deref(), Some("https://example.com/a"));
        assert_eq!(history.current(), Some("https://example.com/a"));
        assert!(history.can_go_forward());

        assert_eq!(
            history.go_forward().as_deref(),
            Some("https://example.com/b")
        );
        assert!(!history.can_go_forward());
    }

    #[test]
    fn history_push_clears_forward_entries() {
        let mut history = TabHistory::new("https://example.com");
        history.push("https://example.com/a");
        history.push("https://example.com/b");
        assert_eq!(history.go_back().as_deref(), Some("https://example.com/a"));
        assert!(history.can_go_forward());

        history.push("https://example.com/c");
        assert!(!history.can_go_forward());
        assert_eq!(history.current(), Some("https://example.com/c"));
    }

    #[test]
    fn history_ignores_duplicate_consecutive_navigation() {
        let mut history = TabHistory::new("https://example.com");
        history.push("https://example.com");
        history.push("https://example.com/a");
        history.push("https://example.com/a");

        assert_eq!(history.go_back().as_deref(), Some("https://example.com"));
        assert!(!history.can_go_back());
    }

    #[test]
    fn history_returns_none_at_the_edges() {
        let mut history = TabHistory::new("https://example.com");
        assert!(history.go_back().is_none());
        assert!(history.go_forward().is_none());
        assert_eq!(history.current(), Some("https://example.com"));
    }

    #[test]
    fn lifecycle_helpers_report_state() {
        assert!(TabLifecycle::Active.is_active());
        assert!(!TabLifecycle::Active.is_suspended());
        assert!(!TabLifecycle::Background.is_active());
        assert!(!TabLifecycle::Background.is_suspended());
        let suspended = TabLifecycle::Suspended { suspended_at: 42 };
        assert!(suspended.is_suspended());
        assert!(!suspended.is_active());
    }
}
