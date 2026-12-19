//! Tab manager coordinating workspaces, tabs, split view, and RAM auto-suspension.

use std::collections::{HashMap, VecDeque};

use rustomium_core::{TabId, WorkspaceId};

use crate::error::TabError;
use crate::tab::{ClosedTabSnapshot, Tab, TabLifecycle};
use crate::workspace::{SplitView, Workspace};

/// Maximum number of closed tabs retained for `Ctrl+Shift+T` reopening.
pub const MAX_CLOSED_TAB_HISTORY: usize = 50;

/// Estimated memory reclaimed per suspended tab in megabytes.
pub const ESTIMATED_SAVED_MB_PER_TAB: usize = 80;

/// Name of the workspace created with every manager.
const DEFAULT_WORKSPACE_NAME: &str = "General";

/// Returns the current Unix timestamp in seconds.
#[must_use]
pub fn now_unix_timestamp() -> i64 {
    chrono::Utc::now().timestamp()
}

/// Stateful manager for workspaces, tabs, split view, and RAM auto-suspension.
#[derive(Debug, Clone, PartialEq)]
pub struct TabManager {
    workspaces: Vec<Workspace>,
    active_workspace_id: WorkspaceId,
    tabs: Vec<Tab>,
    active_tabs: HashMap<WorkspaceId, TabId>,
    split_view: Option<SplitView>,
    closed_tabs: VecDeque<ClosedTabSnapshot>,
}

impl Default for TabManager {
    fn default() -> Self {
        Self::new()
    }
}

impl TabManager {
    /// Creates a manager containing a single active `"General"` workspace.
    #[must_use]
    pub fn new() -> Self {
        let workspace = Workspace::new(DEFAULT_WORKSPACE_NAME, "globe", "#4F46E5");
        let active_workspace_id = workspace.id;
        Self {
            workspaces: vec![workspace],
            active_workspace_id,
            tabs: Vec::new(),
            active_tabs: HashMap::new(),
            split_view: None,
            closed_tabs: VecDeque::new(),
        }
    }

    // ---------------------------------------------------------------------
    // Workspace operations
    // ---------------------------------------------------------------------

    /// Creates a new workspace and returns its identifier.
    ///
    /// The active workspace is not changed; call [`Self::switch_workspace`] to
    /// make the new workspace active.
    #[must_use]
    pub fn create_workspace(
        &mut self,
        name: impl Into<String>,
        icon: impl Into<String>,
        color: impl Into<String>,
    ) -> WorkspaceId {
        let workspace = Workspace::new(name, icon, color);
        let id = workspace.id;
        self.workspaces.push(workspace);
        id
    }

    /// Renames an existing workspace.
    ///
    /// # Errors
    ///
    /// Returns [`TabError::WorkspaceNotFound`] when `id` does not exist.
    pub fn rename_workspace(
        &mut self,
        id: WorkspaceId,
        name: impl Into<String>,
    ) -> Result<(), TabError> {
        let workspace = self
            .workspaces
            .iter_mut()
            .find(|workspace| workspace.id == id)
            .ok_or(TabError::WorkspaceNotFound(id))?;
        workspace.name = name.into();
        Ok(())
    }

    /// Deletes a workspace, moving its tabs into the fallback workspace.
    ///
    /// Returns [`TabError::WorkspaceNotFound`] for unknown workspaces and
    /// [`TabError::CannotDeleteLastWorkspace`] when only one workspace remains.
    ///
    /// # Errors
    ///
    /// Returns an error if the workspace does not exist or is the last one.
    pub fn delete_workspace(&mut self, id: WorkspaceId) -> Result<(), TabError> {
        let position = self
            .workspaces
            .iter()
            .position(|workspace| workspace.id == id)
            .ok_or(TabError::WorkspaceNotFound(id))?;
        if self.workspaces.len() == 1 {
            return Err(TabError::CannotDeleteLastWorkspace);
        }

        let was_active = self.active_workspace_id == id;
        let fallback_id = if was_active {
            self.workspaces
                .iter()
                .find(|workspace| workspace.id != id)
                .map(|workspace| workspace.id)
                .ok_or(TabError::CannotDeleteLastWorkspace)?
        } else {
            self.active_workspace_id
        };

        if was_active {
            self.split_view = None;
        } else if let Some(split) = self.split_view {
            let references_deleted = self.tabs.iter().any(|tab| {
                tab.workspace_id == id && (tab.id == split.primary || tab.id == split.secondary)
            });
            if references_deleted {
                self.split_view = None;
            }
        }

        self.workspaces.remove(position);
        self.active_tabs.remove(&id);

        for tab in &mut self.tabs {
            if tab.workspace_id == id {
                tab.workspace_id = fallback_id;
                if tab.lifecycle.is_active() {
                    tab.lifecycle = TabLifecycle::Background;
                }
            }
        }

        if was_active {
            self.active_workspace_id = fallback_id;
            self.ensure_active_tab_for(fallback_id);
        } else if self.resolve_workspace_active(fallback_id).is_none() {
            self.ensure_active_tab_for(fallback_id);
        }
        Ok(())
    }

    /// Switches the active workspace.
    ///
    /// # Errors
    ///
    /// Returns [`TabError::WorkspaceNotFound`] when `id` does not exist.
    pub fn switch_workspace(&mut self, id: WorkspaceId) -> Result<(), TabError> {
        if !self.workspaces.iter().any(|workspace| workspace.id == id) {
            return Err(TabError::WorkspaceNotFound(id));
        }
        if self.active_workspace_id == id {
            return Ok(());
        }

        self.deactivate_active_tab();
        self.active_workspace_id = id;
        self.clear_split_if_outside_workspace(id);

        if let Some(tab_id) = self.resolve_workspace_active(id) {
            let now = now_unix_timestamp();
            self.activate_in_active_workspace(tab_id, now);
        }
        Ok(())
    }

    /// Returns all workspaces in creation order.
    #[must_use]
    pub fn workspaces(&self) -> &[Workspace] {
        &self.workspaces
    }

    /// Returns a workspace by identifier.
    #[must_use]
    pub fn workspace(&self, id: WorkspaceId) -> Option<&Workspace> {
        self.workspaces.iter().find(|workspace| workspace.id == id)
    }

    /// Returns the identifier of the active workspace.
    #[must_use]
    pub fn active_workspace_id(&self) -> WorkspaceId {
        self.active_workspace_id
    }

    // ---------------------------------------------------------------------
    // Tab operations
    // ---------------------------------------------------------------------

    /// Opens a new tab in `workspace_id`, or in the active workspace when `None`.
    ///
    /// The new tab becomes the active tab of its workspace.
    ///
    /// # Errors
    ///
    /// Returns [`TabError::WorkspaceNotFound`] when the target workspace is missing.
    pub fn open_tab(
        &mut self,
        url: impl Into<String>,
        workspace_id: Option<WorkspaceId>,
        incognito: bool,
    ) -> Result<TabId, TabError> {
        let workspace_id = workspace_id.unwrap_or(self.active_workspace_id);
        if self.workspace(workspace_id).is_none() {
            return Err(TabError::WorkspaceNotFound(workspace_id));
        }

        let now = now_unix_timestamp();
        let tab = Tab::new(TabId::new(), workspace_id, url.into(), incognito, now);
        let tab_id = tab.id;
        self.tabs.push(tab);
        if workspace_id == self.active_workspace_id {
            self.activate_in_active_workspace(tab_id, now);
        } else {
            self.active_tabs.insert(workspace_id, tab_id);
        }
        Ok(tab_id)
    }

    /// Closes a tab, records it for reopening unless incognito, and repairs state.
    ///
    /// # Errors
    ///
    /// Returns [`TabError::TabNotFound`] when `id` does not exist.
    pub fn close_tab(&mut self, id: TabId) -> Result<(), TabError> {
        let index = self
            .tabs
            .iter()
            .position(|tab| tab.id == id)
            .ok_or(TabError::TabNotFound(id))?;
        let workspace_id = self.tabs[index].workspace_id;
        let workspace_tab_ids: Vec<TabId> = self
            .tabs
            .iter()
            .filter(|tab| tab.workspace_id == workspace_id)
            .map(|tab| tab.id)
            .collect();
        let original_index = workspace_tab_ids
            .iter()
            .position(|tab_id| *tab_id == id)
            .unwrap_or(0);
        let was_workspace_active = self.active_tabs.get(&workspace_id) == Some(&id);

        if let Some(split) = self.split_view
            && (split.primary == id || split.secondary == id)
        {
            self.split_view = None;
        }

        let tab = self.tabs.remove(index);
        let incognito = tab.incognito;
        if !incognito {
            self.closed_tabs.push_back(ClosedTabSnapshot {
                tab,
                closed_at: now_unix_timestamp(),
                original_index,
            });
            while self.closed_tabs.len() > MAX_CLOSED_TAB_HISTORY {
                self.closed_tabs.pop_front();
            }
        }

        if was_workspace_active {
            let remaining: Vec<TabId> = workspace_tab_ids
                .into_iter()
                .filter(|tab_id| *tab_id != id)
                .collect();
            if let Some(replacement) =
                remaining.get(original_index.min(remaining.len().saturating_sub(1)))
            {
                if workspace_id == self.active_workspace_id {
                    let now = now_unix_timestamp();
                    if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == *replacement) {
                        tab.lifecycle = TabLifecycle::Active;
                        tab.last_active_at = now;
                    }
                }
                self.active_tabs.insert(workspace_id, *replacement);
            } else {
                self.active_tabs.remove(&workspace_id);
            }
        }
        Ok(())
    }

    /// Reopens the most recently closed non-incognito tab and activates it.
    ///
    /// Returns `None` when the closed-tab stack is empty.
    pub fn reopen_last_closed_tab(&mut self) -> Option<TabId> {
        let snapshot = self.closed_tabs.pop_back()?;
        let mut tab = snapshot.tab;
        if self.workspace(tab.workspace_id).is_none() {
            tab.workspace_id = self.active_workspace_id;
        }
        tab.lifecycle = TabLifecycle::Background;
        let tab_id = tab.id;
        let workspace_id = tab.workspace_id;

        let insert_at = self
            .tabs
            .iter()
            .enumerate()
            .filter(|(_, candidate)| candidate.workspace_id == workspace_id)
            .nth(snapshot.original_index)
            .map_or(self.tabs.len(), |(index, _)| index);
        self.tabs.insert(insert_at, tab);

        if self.active_workspace_id != workspace_id {
            self.deactivate_active_tab();
            self.active_workspace_id = workspace_id;
            self.clear_split_if_outside_workspace(workspace_id);
        }
        let now = now_unix_timestamp();
        self.activate_in_active_workspace(tab_id, now);
        Some(tab_id)
    }

    /// Activates a tab, switching workspaces if needed and resuming it if suspended.
    ///
    /// # Errors
    ///
    /// Returns [`TabError::TabNotFound`] when `id` does not exist.
    pub fn activate_tab(&mut self, id: TabId, now_ts: i64) -> Result<(), TabError> {
        let workspace_id = self
            .tabs
            .iter()
            .find(|tab| tab.id == id)
            .map(|tab| tab.workspace_id)
            .ok_or(TabError::TabNotFound(id))?;

        if self.active_workspace_id != workspace_id {
            self.deactivate_active_tab();
            self.active_workspace_id = workspace_id;
            self.clear_split_if_outside_workspace(workspace_id);
        }
        self.activate_in_active_workspace(id, now_ts);
        Ok(())
    }

    /// Navigates a tab to a new URL, pushing the previous URL onto its back history.
    ///
    /// Navigation resets scroll position and favicon, updates activity time, and
    /// resumes the tab if it was suspended.
    ///
    /// # Errors
    ///
    /// Returns [`TabError::TabNotFound`] when `id` does not exist.
    pub fn navigate_tab(
        &mut self,
        id: TabId,
        url: impl Into<String>,
        title: impl Into<String>,
        now_ts: i64,
    ) -> Result<(), TabError> {
        let is_active = self.is_globally_active(id);
        let url = url.into();
        let title = title.into();
        let tab = self.tab_mut(id)?;
        tab.history.push(url.clone());
        tab.url = url;
        tab.title = title;
        tab.favicon_url = None;
        tab.scroll_y = 0.0;
        tab.last_active_at = now_ts;
        if tab.lifecycle.is_suspended() {
            tab.lifecycle = if is_active {
                TabLifecycle::Active
            } else {
                TabLifecycle::Background
            };
        }
        Ok(())
    }

    /// Navigates a tab one entry backward in its history.
    ///
    /// Returns `true` when navigation occurred and `false` when no back entry exists.
    ///
    /// # Errors
    ///
    /// Returns [`TabError::TabNotFound`] when `id` does not exist.
    pub fn go_back(&mut self, id: TabId) -> Result<bool, TabError> {
        self.navigate_history(id, true)
    }

    /// Navigates a tab one entry forward in its history.
    ///
    /// Returns `true` when navigation occurred and `false` when no forward entry exists.
    ///
    /// # Errors
    ///
    /// Returns [`TabError::TabNotFound`] when `id` does not exist.
    pub fn go_forward(&mut self, id: TabId) -> Result<bool, TabError> {
        self.navigate_history(id, false)
    }

    /// Toggles whether a tab is pinned.
    ///
    /// # Errors
    ///
    /// Returns [`TabError::TabNotFound`] when `id` does not exist.
    pub fn toggle_pin(&mut self, id: TabId) -> Result<(), TabError> {
        let tab = self.tab_mut(id)?;
        tab.pinned = !tab.pinned;
        Ok(())
    }

    /// Toggles whether a tab is muted.
    ///
    /// # Errors
    ///
    /// Returns [`TabError::TabNotFound`] when `id` does not exist.
    pub fn toggle_mute(&mut self, id: TabId) -> Result<(), TabError> {
        let tab = self.tab_mut(id)?;
        tab.muted = !tab.muted;
        Ok(())
    }

    /// Sets whether a tab is currently producing audio.
    ///
    /// # Errors
    ///
    /// Returns [`TabError::TabNotFound`] when `id` does not exist.
    pub fn set_audible(&mut self, id: TabId, audible: bool) -> Result<(), TabError> {
        let tab = self.tab_mut(id)?;
        tab.audible = audible;
        Ok(())
    }

    /// Duplicates a tab in the same workspace and activates the copy.
    ///
    /// # Errors
    ///
    /// Returns [`TabError::TabNotFound`] when `id` does not exist.
    pub fn duplicate_tab(&mut self, id: TabId, now_ts: i64) -> Result<TabId, TabError> {
        let mut duplicate = self
            .tabs
            .iter()
            .find(|tab| tab.id == id)
            .cloned()
            .ok_or(TabError::TabNotFound(id))?;
        let new_id = TabId::new();
        let workspace_id = duplicate.workspace_id;
        duplicate.id = new_id;
        duplicate.audible = false;
        duplicate.lifecycle = TabLifecycle::Background;
        duplicate.last_active_at = now_ts;

        self.tabs.push(duplicate);
        if workspace_id == self.active_workspace_id {
            self.activate_in_active_workspace(new_id, now_ts);
        } else {
            self.active_tabs.insert(workspace_id, new_id);
        }
        Ok(new_id)
    }

    /// Moves a tab to another workspace.
    ///
    /// # Errors
    ///
    /// Returns [`TabError::TabNotFound`] or [`TabError::WorkspaceNotFound`] when
    /// either identifier does not exist.
    pub fn move_tab_to_workspace(
        &mut self,
        id: TabId,
        workspace_id: WorkspaceId,
    ) -> Result<(), TabError> {
        if self.workspace(workspace_id).is_none() {
            return Err(TabError::WorkspaceNotFound(workspace_id));
        }
        let old_workspace = self
            .tabs
            .iter()
            .find(|tab| tab.id == id)
            .map(|tab| tab.workspace_id)
            .ok_or(TabError::TabNotFound(id))?;
        if old_workspace == workspace_id {
            return Ok(());
        }

        let workspace_tab_ids: Vec<TabId> = self
            .tabs
            .iter()
            .filter(|tab| tab.workspace_id == old_workspace)
            .map(|tab| tab.id)
            .collect();
        let original_index = workspace_tab_ids
            .iter()
            .position(|tab_id| *tab_id == id)
            .unwrap_or(0);
        let was_workspace_active = self.active_tabs.get(&old_workspace) == Some(&id);

        if let Some(split) = self.split_view
            && (split.primary == id || split.secondary == id)
        {
            self.split_view = None;
        }

        if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == id) {
            tab.workspace_id = workspace_id;
            if tab.lifecycle.is_active() {
                tab.lifecycle = TabLifecycle::Background;
            }
        }

        if was_workspace_active {
            let remaining: Vec<TabId> = workspace_tab_ids
                .into_iter()
                .filter(|tab_id| *tab_id != id)
                .collect();
            if let Some(replacement) =
                remaining.get(original_index.min(remaining.len().saturating_sub(1)))
            {
                self.active_tabs.insert(old_workspace, *replacement);
                if old_workspace == self.active_workspace_id {
                    let now = now_unix_timestamp();
                    if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == *replacement) {
                        tab.lifecycle = TabLifecycle::Active;
                        tab.last_active_at = now;
                    }
                }
            } else {
                self.active_tabs.remove(&old_workspace);
            }
        }

        if self.resolve_workspace_active(workspace_id).is_none() {
            self.active_tabs.insert(workspace_id, id);
            if workspace_id == self.active_workspace_id {
                let now = now_unix_timestamp();
                if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == id) {
                    tab.lifecycle = TabLifecycle::Active;
                    tab.last_active_at = now;
                }
            }
        }
        Ok(())
    }

    /// Returns all tabs in a workspace, in tab-strip order.
    #[must_use]
    pub fn tabs_in_workspace(&self, workspace_id: WorkspaceId) -> Vec<&Tab> {
        self.tabs
            .iter()
            .filter(|tab| tab.workspace_id == workspace_id)
            .collect()
    }

    /// Returns all tabs across every workspace, in creation order.
    #[must_use]
    pub fn tabs(&self) -> &[Tab] {
        &self.tabs
    }

    /// Returns a tab by identifier.
    #[must_use]
    pub fn tab(&self, id: TabId) -> Option<&Tab> {
        self.tabs.iter().find(|tab| tab.id == id)
    }

    /// Returns the identifier of the active tab in the active workspace.
    #[must_use]
    pub fn active_tab_id(&self) -> Option<TabId> {
        let workspace_id = self.active_workspace_id;
        let id = *self.active_tabs.get(&workspace_id)?;
        self.tabs
            .iter()
            .find(|tab| tab.id == id && tab.workspace_id == workspace_id)
            .map(|tab| tab.id)
    }

    /// Returns the active tab in the active workspace.
    #[must_use]
    pub fn active_tab(&self) -> Option<&Tab> {
        let id = self.active_tab_id()?;
        self.tab(id)
    }

    // ---------------------------------------------------------------------
    // Split view operations
    // ---------------------------------------------------------------------

    /// Enables split view between two distinct tabs in the same workspace.
    ///
    /// # Errors
    ///
    /// Returns [`TabError::TabNotFound`] when a tab is missing, or
    /// [`TabError::InvalidSplitPair`] when the tabs are identical or belong to
    /// different workspaces.
    pub fn enable_split(
        &mut self,
        primary: TabId,
        secondary: TabId,
        ratio: f32,
    ) -> Result<(), TabError> {
        let primary_tab = self.tab(primary).ok_or(TabError::TabNotFound(primary))?;
        let secondary_tab = self
            .tab(secondary)
            .ok_or(TabError::TabNotFound(secondary))?;
        if primary == secondary || primary_tab.workspace_id != secondary_tab.workspace_id {
            return Err(TabError::InvalidSplitPair(primary, secondary));
        }
        self.split_view = Some(SplitView::new(primary, secondary, ratio));
        Ok(())
    }

    /// Updates the split ratio of the active split view, clamping to `[0.2, 0.8]`.
    ///
    /// # Errors
    ///
    /// Returns [`TabError::SplitViewNotActive`] when split view is not enabled.
    pub fn set_split_ratio(&mut self, ratio: f32) -> Result<(), TabError> {
        let split = self
            .split_view
            .as_mut()
            .ok_or(TabError::SplitViewNotActive)?;
        split.set_ratio(ratio);
        Ok(())
    }

    /// Disables split view if it is active.
    pub fn disable_split(&mut self) {
        self.split_view = None;
    }

    /// Returns the active split view, if any.
    #[must_use]
    pub fn split_view(&self) -> Option<&SplitView> {
        self.split_view.as_ref()
    }

    // ---------------------------------------------------------------------
    // Smart RAM auto-suspender
    // ---------------------------------------------------------------------

    /// Suspends every idle tab eligible for hibernation and returns their identifiers.
    ///
    /// A tab is suspended when its idle time is at least `idle_threshold_secs`.
    /// The active tab, tabs in the active split view, pinned tabs, audible tabs,
    /// and already-suspended tabs are exempt.
    pub fn suspend_idle_tabs(&mut self, now_ts: i64, idle_threshold_secs: i64) -> Vec<TabId> {
        let active_tab = self.active_tab_id();
        let split_pair = self
            .split_view
            .map(|split| (split.primary, split.secondary));
        let mut suspended = Vec::new();

        for tab in &mut self.tabs {
            let is_split_tab = split_pair
                .is_some_and(|(primary, secondary)| tab.id == primary || tab.id == secondary);
            if active_tab == Some(tab.id)
                || tab.lifecycle.is_active()
                || tab.lifecycle.is_suspended()
                || tab.pinned
                || tab.audible
                || is_split_tab
            {
                continue;
            }
            let idle_for = now_ts.saturating_sub(tab.last_active_at);
            if idle_for >= idle_threshold_secs {
                tab.lifecycle = TabLifecycle::Suspended {
                    suspended_at: now_ts,
                };
                suspended.push(tab.id);
            }
        }
        suspended
    }

    /// Suspends a specific tab immediately.
    ///
    /// # Errors
    ///
    /// Returns [`TabError::TabNotFound`] when `id` does not exist.
    pub fn suspend_tab(&mut self, id: TabId, now_ts: i64) -> Result<(), TabError> {
        let tab = self.tab_mut(id)?;
        tab.lifecycle = TabLifecycle::Suspended {
            suspended_at: now_ts,
        };
        Ok(())
    }

    /// Resumes a suspended tab and refreshes its activity timestamp.
    ///
    /// # Errors
    ///
    /// Returns [`TabError::TabNotFound`] when `id` does not exist.
    pub fn resume_tab(&mut self, id: TabId, now_ts: i64) -> Result<(), TabError> {
        let is_active = self.is_globally_active(id);
        let tab = self.tab_mut(id)?;
        tab.lifecycle = if is_active {
            TabLifecycle::Active
        } else {
            TabLifecycle::Background
        };
        tab.last_active_at = now_ts;
        Ok(())
    }

    /// Returns `(active_count, suspended_count, estimated_saved_mb)`.
    ///
    /// `active_count` counts resident tabs (active and background tabs that are
    /// not suspended). `estimated_saved_mb` multiplies `suspended_count` by
    /// [`ESTIMATED_SAVED_MB_PER_TAB`].
    #[must_use]
    pub fn ram_savings_summary(&self) -> (usize, usize, usize) {
        let suspended_count = self
            .tabs
            .iter()
            .filter(|tab| tab.lifecycle.is_suspended())
            .count();
        let active_count = self.tabs.len() - suspended_count;
        let estimated_saved_mb = suspended_count * ESTIMATED_SAVED_MB_PER_TAB;
        (active_count, suspended_count, estimated_saved_mb)
    }

    // ---------------------------------------------------------------------
    // Internal helpers
    // ---------------------------------------------------------------------

    fn tab_mut(&mut self, id: TabId) -> Result<&mut Tab, TabError> {
        self.tabs
            .iter_mut()
            .find(|tab| tab.id == id)
            .ok_or(TabError::TabNotFound(id))
    }

    fn is_globally_active(&self, id: TabId) -> bool {
        self.active_tab_id() == Some(id)
    }

    fn resolve_workspace_active(&self, workspace_id: WorkspaceId) -> Option<TabId> {
        if let Some(tab_id) = self.active_tabs.get(&workspace_id).copied()
            && self
                .tabs
                .iter()
                .any(|tab| tab.id == tab_id && tab.workspace_id == workspace_id)
        {
            return Some(tab_id);
        }
        self.tabs
            .iter()
            .find(|tab| tab.workspace_id == workspace_id)
            .map(|tab| tab.id)
    }

    fn ensure_active_tab_for(&mut self, workspace_id: WorkspaceId) {
        if let Some(tab_id) = self.resolve_workspace_active(workspace_id) {
            let now = now_unix_timestamp();
            self.activate_in_active_workspace(tab_id, now);
        } else {
            self.active_tabs.remove(&workspace_id);
        }
    }

    fn deactivate_active_tab(&mut self) {
        let Some(active_id) = self.active_tab_id() else {
            return;
        };
        if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == active_id)
            && tab.lifecycle.is_active()
        {
            tab.lifecycle = TabLifecycle::Background;
        }
    }

    fn activate_in_active_workspace(&mut self, tab_id: TabId, now_ts: i64) {
        self.deactivate_active_tab();
        if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == tab_id) {
            tab.lifecycle = TabLifecycle::Active;
            tab.last_active_at = now_ts;
        }
        self.active_tabs.insert(self.active_workspace_id, tab_id);
    }

    fn clear_split_if_outside_workspace(&mut self, workspace_id: WorkspaceId) {
        if let Some(split) = self.split_view {
            let primary_inside = self
                .tabs
                .iter()
                .any(|tab| tab.id == split.primary && tab.workspace_id == workspace_id);
            let secondary_inside = self
                .tabs
                .iter()
                .any(|tab| tab.id == split.secondary && tab.workspace_id == workspace_id);
            if !primary_inside || !secondary_inside {
                self.split_view = None;
            }
        }
    }

    fn navigate_history(&mut self, id: TabId, backwards: bool) -> Result<bool, TabError> {
        let is_active = self.is_globally_active(id);
        let now = now_unix_timestamp();
        let tab = self.tab_mut(id)?;
        let target = if backwards {
            tab.history.go_back()
        } else {
            tab.history.go_forward()
        };
        let Some(url) = target else {
            return Ok(false);
        };
        tab.url = url;
        tab.title.clear();
        tab.favicon_url = None;
        tab.scroll_y = 0.0;
        tab.last_active_at = now;
        if tab.lifecycle.is_suspended() {
            tab.lifecycle = if is_active {
                TabLifecycle::Active
            } else {
                TabLifecycle::Background
            };
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use rustomium_core::TabId;

    use super::{ESTIMATED_SAVED_MB_PER_TAB, MAX_CLOSED_TAB_HISTORY, TabManager};
    use crate::error::TabError;
    use crate::tab::TabLifecycle;

    fn assert_close(actual: f32, expected: f32) {
        assert!(
            (actual - expected).abs() < 1e-6,
            "expected {expected}, got {actual}"
        );
    }

    #[test]
    fn new_manager_starts_with_general_workspace() {
        let manager = TabManager::new();
        assert_eq!(manager.workspaces().len(), 1);
        let workspace = &manager.workspaces()[0];
        assert_eq!(workspace.name, "General");
        assert_eq!(manager.active_workspace_id(), workspace.id);
        assert_eq!(manager.tabs().len(), 0);
        assert!(manager.active_tab_id().is_none());
        assert!(manager.split_view().is_none());
    }

    #[test]
    fn create_rename_and_switch_workspaces() {
        let mut manager = TabManager::new();
        let general_id = manager.active_workspace_id();
        let work_id = manager.create_workspace("Work", "briefcase", "#222222");

        assert_eq!(manager.workspaces().len(), 2);
        assert_eq!(manager.active_workspace_id(), general_id);

        manager
            .rename_workspace(work_id, "Deep Work")
            .expect("workspace exists");
        assert_eq!(
            manager
                .workspace(work_id)
                .map(|workspace| workspace.name.as_str()),
            Some("Deep Work")
        );

        manager.switch_workspace(work_id).expect("workspace exists");
        assert_eq!(manager.active_workspace_id(), work_id);

        let missing = manager
            .rename_workspace(rustomium_core::WorkspaceId::new(), "Missing")
            .expect_err("unknown workspace must fail");
        assert!(matches!(missing, TabError::WorkspaceNotFound(_)));

        let missing_switch = manager
            .switch_workspace(rustomium_core::WorkspaceId::new())
            .expect_err("unknown workspace must fail");
        assert!(matches!(missing_switch, TabError::WorkspaceNotFound(_)));
    }

    #[test]
    fn delete_last_workspace_is_refused() {
        let mut manager = TabManager::new();
        let error = manager
            .delete_workspace(manager.active_workspace_id())
            .expect_err("last workspace cannot be deleted");
        assert_eq!(error, TabError::CannotDeleteLastWorkspace);
        assert_eq!(manager.workspaces().len(), 1);
    }

    #[test]
    fn delete_workspace_moves_tabs_and_switches_active() {
        let mut manager = TabManager::new();
        let general_id = manager.active_workspace_id();
        let work_id = manager.create_workspace("Work", "briefcase", "#222222");
        let first = manager
            .open_tab("https://example.com/1", Some(work_id), false)
            .expect("tab opens");
        let second = manager
            .open_tab("https://example.com/2", Some(work_id), false)
            .expect("tab opens");

        manager.switch_workspace(work_id).expect("workspace exists");
        assert_eq!(manager.active_tab_id(), Some(second));

        manager
            .delete_workspace(work_id)
            .expect("workspace is deletable");
        assert_eq!(manager.active_workspace_id(), general_id);
        assert_eq!(manager.workspaces().len(), 1);
        assert_eq!(manager.tabs_in_workspace(general_id).len(), 2);
        assert_eq!(
            manager.tab(first).map(|tab| tab.workspace_id),
            Some(general_id)
        );
        assert!(manager.tab(second).is_some());
        assert!(manager.active_tab_id().is_some());
        let active = manager.active_tab().expect("active tab restored");
        assert!(active.lifecycle.is_active());
    }

    #[test]
    fn open_tab_validates_workspace_and_activates_new_tab() {
        let mut manager = TabManager::new();
        let first = manager
            .open_tab("https://example.com", None, false)
            .expect("tab opens");
        let second = manager
            .open_tab("https://example.com/two", None, false)
            .expect("tab opens");

        assert_eq!(manager.active_tab_id(), Some(second));
        let first_tab = manager.tab(first).expect("first tab exists");
        assert_eq!(first_tab.lifecycle, TabLifecycle::Background);
        let second_tab = manager.tab(second).expect("second tab exists");
        assert_eq!(second_tab.lifecycle, TabLifecycle::Active);
        assert_eq!(second_tab.url, "https://example.com/two");

        let unknown = rustomium_core::WorkspaceId::new();
        let error = manager
            .open_tab("https://example.com", Some(unknown), false)
            .expect_err("unknown workspace must fail");
        assert_eq!(error, TabError::WorkspaceNotFound(unknown));
    }

    #[test]
    fn close_tab_updates_active_tab_and_reopens_last_closed() {
        let mut manager = TabManager::new();
        let first = manager
            .open_tab("https://example.com/1", None, false)
            .expect("tab opens");
        let second = manager
            .open_tab("https://example.com/2", None, false)
            .expect("tab opens");
        let third = manager
            .open_tab("https://example.com/3", None, false)
            .expect("tab opens");
        assert_eq!(manager.active_tab_id(), Some(third));

        manager.close_tab(third).expect("tab closes");
        assert_eq!(manager.active_tab_id(), Some(second));
        assert!(manager.tab(third).is_none());

        let reopened = manager
            .reopen_last_closed_tab()
            .expect("closed tab is available");
        assert_eq!(reopened, third);
        assert_eq!(manager.active_tab_id(), Some(third));
        assert_eq!(
            manager.tab(third).map(|tab| tab.url.as_str()),
            Some("https://example.com/3")
        );

        manager.close_tab(first).expect("tab closes");
        manager.close_tab(second).expect("tab closes");
        manager.close_tab(third).expect("tab closes");
        for _ in 0..3 {
            assert!(manager.reopen_last_closed_tab().is_some());
        }
        assert!(manager.reopen_last_closed_tab().is_none());
    }

    #[test]
    fn incognito_tabs_are_not_pushed_to_closed_stack() {
        let mut manager = TabManager::new();
        let secret = manager
            .open_tab("https://example.com/secret", None, true)
            .expect("tab opens");
        let normal = manager
            .open_tab("https://example.com/normal", None, false)
            .expect("tab opens");

        manager.close_tab(secret).expect("tab closes");
        assert!(manager.reopen_last_closed_tab().is_none());

        manager.close_tab(normal).expect("tab closes");
        assert_eq!(manager.reopen_last_closed_tab(), Some(normal));
        assert!(manager.tab(secret).is_none());
    }

    #[test]
    fn closed_tab_stack_is_bounded() {
        let mut manager = TabManager::new();
        let mut opened = Vec::new();
        for index in 0..(MAX_CLOSED_TAB_HISTORY + 5) {
            let tab_id = manager
                .open_tab(format!("https://example.com/{index}"), None, false)
                .expect("tab opens");
            manager.close_tab(tab_id).expect("tab closes");
            opened.push(tab_id);
        }

        let mut reopened = 0;
        while manager.reopen_last_closed_tab().is_some() {
            reopened += 1;
        }
        assert_eq!(reopened, MAX_CLOSED_TAB_HISTORY);
        let oldest = opened[0];
        assert!(manager.tab(oldest).is_none());
    }

    #[test]
    fn activate_suspended_tab_resumes_it() {
        let mut manager = TabManager::new();
        let first = manager
            .open_tab("https://example.com/1", None, false)
            .expect("tab opens");
        let second = manager
            .open_tab("https://example.com/2", None, false)
            .expect("tab opens");
        manager
            .navigate_tab(first, "https://example.com/1b", "One B", 100)
            .expect("tab exists");

        let suspended = manager.suspend_idle_tabs(1_000, 500);
        assert_eq!(suspended, vec![first]);
        assert!(matches!(
            manager.tab(first).map(|tab| tab.lifecycle),
            Some(TabLifecycle::Suspended {
                suspended_at: 1_000
            })
        ));

        manager.activate_tab(first, 2_000).expect("tab exists");
        let tab = manager.tab(first).expect("tab exists");
        assert_eq!(tab.lifecycle, TabLifecycle::Active);
        assert_eq!(tab.last_active_at, 2_000);
        assert_eq!(manager.active_tab_id(), Some(first));
        assert_eq!(
            manager.tab(second).map(|tab| tab.lifecycle),
            Some(TabLifecycle::Background)
        );
    }

    #[test]
    fn navigate_and_history_navigation_update_tab_state() {
        let mut manager = TabManager::new();
        let tab_id = manager
            .open_tab("https://example.com", None, false)
            .expect("tab opens");
        manager
            .navigate_tab(tab_id, "https://example.com/a", "Page A", 100)
            .expect("tab exists");

        let tab = manager.tab(tab_id).expect("tab exists");
        assert_eq!(tab.url, "https://example.com/a");
        assert_eq!(tab.title, "Page A");
        assert!(tab.history.can_go_back());
        assert!(!tab.history.can_go_forward());
        assert_eq!(tab.last_active_at, 100);

        manager
            .navigate_tab(tab_id, "https://example.com/b", "Page B", 200)
            .expect("tab exists");
        assert!(manager.go_back(tab_id).expect("tab exists"));
        let tab = manager.tab(tab_id).expect("tab exists");
        assert_eq!(tab.url, "https://example.com/a");
        assert!(tab.history.can_go_forward());

        assert!(manager.go_forward(tab_id).expect("tab exists"));
        let tab = manager.tab(tab_id).expect("tab exists");
        assert_eq!(tab.url, "https://example.com/b");

        while manager.go_back(tab_id).expect("tab exists") {}
        assert!(!manager.go_back(tab_id).expect("tab exists"));
        while manager.go_forward(tab_id).expect("tab exists") {}
        assert!(!manager.go_forward(tab_id).expect("tab exists"));

        let missing = TabId::new();
        assert_eq!(
            manager.go_back(missing).expect_err("missing tab"),
            TabError::TabNotFound(missing)
        );
        assert_eq!(
            manager.go_forward(missing).expect_err("missing tab"),
            TabError::TabNotFound(missing)
        );
    }

    #[test]
    fn navigate_resets_scroll_favicon_and_resumes() {
        let mut manager = TabManager::new();
        let tab_id = manager
            .open_tab("https://example.com", None, false)
            .expect("tab opens");
        manager.set_audible(tab_id, false).expect("tab exists");
        manager.suspend_tab(tab_id, 50).expect("tab exists");

        manager
            .navigate_tab(tab_id, "https://example.com/new", "New", 75)
            .expect("tab exists");
        let tab = manager.tab(tab_id).expect("tab exists");
        assert_eq!(tab.url, "https://example.com/new");
        assert_eq!(tab.title, "New");
        assert!(tab.favicon_url.is_none());
        assert_close(tab.scroll_y, 0.0);
        assert_eq!(tab.last_active_at, 75);
        assert!(tab.lifecycle.is_active());
    }

    #[test]
    fn pin_mute_and_audible_toggles_work() {
        let mut manager = TabManager::new();
        let tab_id = manager
            .open_tab("https://example.com", None, false)
            .expect("tab opens");

        manager.toggle_pin(tab_id).expect("tab exists");
        assert!(manager.tab(tab_id).expect("tab exists").pinned);
        manager.toggle_pin(tab_id).expect("tab exists");
        assert!(!manager.tab(tab_id).expect("tab exists").pinned);

        manager.toggle_mute(tab_id).expect("tab exists");
        assert!(manager.tab(tab_id).expect("tab exists").muted);
        manager.toggle_mute(tab_id).expect("tab exists");
        assert!(!manager.tab(tab_id).expect("tab exists").muted);

        manager.set_audible(tab_id, true).expect("tab exists");
        let tab = manager.tab(tab_id).expect("tab exists");
        assert!(tab.audible);
        assert!(!tab.muted);

        let missing = TabId::new();
        assert_eq!(
            manager.toggle_pin(missing).expect_err("missing tab"),
            TabError::TabNotFound(missing)
        );
        assert_eq!(
            manager.toggle_mute(missing).expect_err("missing tab"),
            TabError::TabNotFound(missing)
        );
        assert_eq!(
            manager.set_audible(missing, true).expect_err("missing tab"),
            TabError::TabNotFound(missing)
        );
    }

    #[test]
    fn duplicate_tab_copies_state_and_activates_copy() {
        let mut manager = TabManager::new();
        let original = manager
            .open_tab("https://example.com/docs", None, false)
            .expect("tab opens");
        manager
            .navigate_tab(original, "https://example.com/docs/v2", "Docs", 100)
            .expect("tab exists");
        manager.toggle_pin(original).expect("tab exists");
        manager.toggle_mute(original).expect("tab exists");
        manager.set_audible(original, true).expect("tab exists");

        let copy = manager.duplicate_tab(original, 300).expect("tab exists");
        assert_ne!(copy, original);
        let duplicate = manager.tab(copy).expect("copy exists");
        let source = manager.tab(original).expect("source exists");
        assert_eq!(duplicate.url, source.url);
        assert_eq!(duplicate.title, "Docs");
        assert_eq!(duplicate.workspace_id, source.workspace_id);
        assert_eq!(duplicate.pinned, source.pinned);
        assert_eq!(duplicate.muted, source.muted);
        assert!(!duplicate.audible);
        assert_eq!(duplicate.last_active_at, 300);
        assert_eq!(duplicate.lifecycle, TabLifecycle::Active);
        assert!(duplicate.history.can_go_back());
        assert_eq!(manager.active_tab_id(), Some(copy));
        assert_eq!(source.lifecycle, TabLifecycle::Background);

        let missing = TabId::new();
        assert_eq!(
            manager
                .duplicate_tab(missing, 400)
                .expect_err("missing tab"),
            TabError::TabNotFound(missing)
        );
    }

    #[test]
    fn move_tab_between_workspaces_updates_active_and_split() {
        let mut manager = TabManager::new();
        let general_id = manager.active_workspace_id();
        let work_id = manager.create_workspace("Work", "briefcase", "#222222");
        let first = manager
            .open_tab("https://example.com/1", None, false)
            .expect("tab opens");
        let second = manager
            .open_tab("https://example.com/2", None, false)
            .expect("tab opens");
        manager
            .enable_split(first, second, 0.5)
            .expect("split enabled");

        manager
            .move_tab_to_workspace(second, work_id)
            .expect("move succeeds");
        assert!(manager.split_view().is_none());
        assert_eq!(
            manager.tab(second).map(|tab| tab.workspace_id),
            Some(work_id)
        );
        assert_eq!(manager.active_tab_id(), Some(first));
        assert_eq!(manager.tabs_in_workspace(work_id).len(), 1);
        assert_eq!(manager.tabs_in_workspace(general_id).len(), 1);

        manager
            .move_tab_to_workspace(first, work_id)
            .expect("move succeeds");
        assert_eq!(manager.tabs_in_workspace(general_id).len(), 0);
        assert_eq!(manager.tabs_in_workspace(work_id).len(), 2);
        assert!(manager.active_tab_id().is_none());

        let missing_tab = TabId::new();
        assert_eq!(
            manager
                .move_tab_to_workspace(missing_tab, work_id)
                .expect_err("missing tab"),
            TabError::TabNotFound(missing_tab)
        );
        let missing_workspace = rustomium_core::WorkspaceId::new();
        assert_eq!(
            manager
                .move_tab_to_workspace(first, missing_workspace)
                .expect_err("missing workspace"),
            TabError::WorkspaceNotFound(missing_workspace)
        );
    }

    #[test]
    fn split_view_validates_pair_and_workspace() {
        let mut manager = TabManager::new();
        let general_id = manager.active_workspace_id();
        let work_id = manager.create_workspace("Work", "briefcase", "#222222");
        let first = manager
            .open_tab("https://example.com/1", None, false)
            .expect("tab opens");
        let second = manager
            .open_tab("https://example.com/2", None, false)
            .expect("tab opens");
        let other = manager
            .open_tab("https://example.com/3", Some(work_id), false)
            .expect("tab opens");

        let same_tab = manager
            .enable_split(first, first, 0.5)
            .expect_err("same tab is invalid");
        assert_eq!(same_tab, TabError::InvalidSplitPair(first, first));

        let cross_workspace = manager
            .enable_split(first, other, 0.5)
            .expect_err("cross-workspace pair is invalid");
        assert_eq!(cross_workspace, TabError::InvalidSplitPair(first, other));

        let missing = TabId::new();
        assert_eq!(
            manager
                .enable_split(first, missing, 0.5)
                .expect_err("missing tab"),
            TabError::TabNotFound(missing)
        );
        assert_eq!(
            manager
                .enable_split(missing, first, 0.5)
                .expect_err("missing tab"),
            TabError::TabNotFound(missing)
        );

        manager
            .enable_split(first, second, 0.5)
            .expect("valid pair");
        let split = manager.split_view().expect("split exists");
        assert_eq!(split.primary, first);
        assert_eq!(split.secondary, second);
        assert_eq!(manager.split_view().map(|view| view.primary), Some(first));
        assert_eq!(manager.active_workspace_id(), general_id);
    }

    #[test]
    fn split_ratio_is_clamped_and_requires_active_split() {
        let mut manager = TabManager::new();
        assert_eq!(
            manager.set_split_ratio(0.5).expect_err("no split active"),
            TabError::SplitViewNotActive
        );

        let first = manager
            .open_tab("https://example.com/1", None, false)
            .expect("tab opens");
        let second = manager
            .open_tab("https://example.com/2", None, false)
            .expect("tab opens");
        manager
            .enable_split(first, second, 0.95)
            .expect("split enabled");
        assert_close(manager.split_view().expect("split exists").ratio, 0.8);

        manager.set_split_ratio(0.05).expect("split active");
        assert_close(manager.split_view().expect("split exists").ratio, 0.2);

        manager.set_split_ratio(f32::NAN).expect("split active");
        assert_close(manager.split_view().expect("split exists").ratio, 0.5);

        manager.disable_split();
        assert!(manager.split_view().is_none());
    }

    #[test]
    fn closing_split_tab_clears_split_view() {
        let mut manager = TabManager::new();
        let first = manager
            .open_tab("https://example.com/1", None, false)
            .expect("tab opens");
        let second = manager
            .open_tab("https://example.com/2", None, false)
            .expect("tab opens");
        manager
            .enable_split(first, second, 0.5)
            .expect("split enabled");

        manager.close_tab(second).expect("tab closes");
        assert!(manager.split_view().is_none());
        assert_eq!(manager.active_tab_id(), Some(first));
    }

    #[test]
    fn switching_workspace_clears_split_from_other_workspace() {
        let mut manager = TabManager::new();
        let general_id = manager.active_workspace_id();
        let work_id = manager.create_workspace("Work", "briefcase", "#222222");
        let first = manager
            .open_tab("https://example.com/1", None, false)
            .expect("tab opens");
        let second = manager
            .open_tab("https://example.com/2", None, false)
            .expect("tab opens");
        manager
            .enable_split(first, second, 0.5)
            .expect("split enabled");

        manager.switch_workspace(work_id).expect("workspace exists");
        assert!(manager.split_view().is_none());
        assert_eq!(manager.active_workspace_id(), work_id);

        manager
            .switch_workspace(general_id)
            .expect("workspace exists");
        assert_eq!(manager.active_tab_id(), Some(second));
    }

    #[test]
    fn idle_sweep_suspends_only_old_background_tabs() {
        let mut manager = TabManager::new();
        let old_tab = manager
            .open_tab("https://example.com/old", None, false)
            .expect("tab opens");
        let recent_tab = manager
            .open_tab("https://example.com/recent", None, false)
            .expect("tab opens");
        let active_tab = manager
            .open_tab("https://example.com/active", None, false)
            .expect("tab opens");
        manager
            .navigate_tab(old_tab, "https://example.com/old", "Old", 100)
            .expect("tab exists");
        manager
            .navigate_tab(recent_tab, "https://example.com/recent", "Recent", 900)
            .expect("tab exists");

        let suspended = manager.suspend_idle_tabs(1_000, 500);
        assert_eq!(suspended, vec![old_tab]);
        assert!(matches!(
            manager.tab(old_tab).map(|tab| tab.lifecycle),
            Some(TabLifecycle::Suspended {
                suspended_at: 1_000
            })
        ));
        assert_eq!(
            manager.tab(recent_tab).map(|tab| tab.lifecycle),
            Some(TabLifecycle::Background)
        );
        assert_eq!(
            manager.tab(active_tab).map(|tab| tab.lifecycle),
            Some(TabLifecycle::Active)
        );
        assert!(!suspended.contains(&active_tab));
    }

    #[test]
    fn idle_sweep_exempts_split_pinned_audible_and_suspended_tabs() {
        let mut manager = TabManager::new();
        let split_primary = manager
            .open_tab("https://example.com/primary", None, false)
            .expect("tab opens");
        let split_secondary = manager
            .open_tab("https://example.com/secondary", None, false)
            .expect("tab opens");
        let pinned = manager
            .open_tab("https://example.com/pinned", None, false)
            .expect("tab opens");
        let audible = manager
            .open_tab("https://example.com/audible", None, false)
            .expect("tab opens");
        let already_suspended = manager
            .open_tab("https://example.com/suspended", None, false)
            .expect("tab opens");
        let snoozed = manager
            .open_tab("https://example.com/snoozed", None, false)
            .expect("tab opens");
        let active_tab = manager
            .open_tab("https://example.com/active", None, false)
            .expect("tab opens");

        for tab_id in [
            split_primary,
            split_secondary,
            pinned,
            audible,
            already_suspended,
            snoozed,
        ] {
            manager
                .navigate_tab(tab_id, "https://example.com/page", "Page", 100)
                .expect("tab exists");
        }
        manager
            .navigate_tab(active_tab, "https://example.com/active", "Active", 100)
            .expect("tab exists");
        manager
            .enable_split(split_primary, split_secondary, 0.5)
            .expect("split enabled");
        manager.toggle_pin(pinned).expect("tab exists");
        manager.set_audible(audible, true).expect("tab exists");
        manager
            .suspend_tab(already_suspended, 50)
            .expect("tab exists");

        let suspended = manager.suspend_idle_tabs(1_000, 100);
        assert_eq!(suspended, vec![snoozed]);
        assert!(
            manager
                .tab(split_primary)
                .is_some_and(|tab| !tab.lifecycle.is_suspended())
        );
        assert!(
            manager
                .tab(split_secondary)
                .is_some_and(|tab| !tab.lifecycle.is_suspended())
        );
        assert!(
            manager
                .tab(pinned)
                .is_some_and(|tab| !tab.lifecycle.is_suspended())
        );
        assert!(
            manager
                .tab(audible)
                .is_some_and(|tab| !tab.lifecycle.is_suspended())
        );
        assert!(matches!(
            manager.tab(already_suspended).map(|tab| tab.lifecycle),
            Some(TabLifecycle::Suspended { suspended_at: 50 })
        ));
        assert_eq!(
            manager.tab(active_tab).map(|tab| tab.lifecycle),
            Some(TabLifecycle::Active)
        );
    }

    #[test]
    fn manual_suspend_resume_and_ram_summary() {
        let mut manager = TabManager::new();
        let first = manager
            .open_tab("https://example.com/1", None, false)
            .expect("tab opens");
        let second = manager
            .open_tab("https://example.com/2", None, false)
            .expect("tab opens");
        assert_eq!(manager.ram_savings_summary(), (2, 0, 0));

        manager.suspend_tab(first, 400).expect("tab exists");
        assert!(matches!(
            manager.tab(first).map(|tab| tab.lifecycle),
            Some(TabLifecycle::Suspended { suspended_at: 400 })
        ));
        assert_eq!(
            manager.ram_savings_summary(),
            (1, 1, ESTIMATED_SAVED_MB_PER_TAB)
        );

        manager.resume_tab(first, 500).expect("tab exists");
        let resumed = manager.tab(first).expect("tab exists");
        assert_eq!(resumed.lifecycle, TabLifecycle::Background);
        assert_eq!(resumed.last_active_at, 500);
        assert_eq!(manager.ram_savings_summary(), (2, 0, 0));

        manager.suspend_tab(second, 600).expect("tab exists");
        manager.resume_tab(second, 700).expect("tab exists");

        let missing = TabId::new();
        assert_eq!(
            manager.suspend_tab(missing, 100).expect_err("missing tab"),
            TabError::TabNotFound(missing)
        );
        assert_eq!(
            manager.resume_tab(missing, 100).expect_err("missing tab"),
            TabError::TabNotFound(missing)
        );
    }

    #[test]
    fn resume_active_tab_keeps_it_active() {
        let mut manager = TabManager::new();
        let tab_id = manager
            .open_tab("https://example.com", None, false)
            .expect("tab opens");
        manager.suspend_tab(tab_id, 100).expect("tab exists");
        manager.resume_tab(tab_id, 200).expect("tab exists");
        let tab = manager.tab(tab_id).expect("tab exists");
        assert_eq!(tab.lifecycle, TabLifecycle::Active);
        assert_eq!(tab.last_active_at, 200);
    }
}
