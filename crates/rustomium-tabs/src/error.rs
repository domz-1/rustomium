//! Error types for tab and workspace management.

use rustomium_core::{TabId, WorkspaceId};
use thiserror::Error;

/// Errors returned by [`crate::TabManager`] operations.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum TabError {
    /// A lookup referenced a tab that does not exist.
    #[error("tab not found: {0}")]
    TabNotFound(TabId),
    /// A lookup referenced a workspace that does not exist.
    #[error("workspace not found: {0}")]
    WorkspaceNotFound(WorkspaceId),
    /// The caller attempted to delete the only remaining workspace.
    #[error("cannot delete the last workspace")]
    CannotDeleteLastWorkspace,
    /// Split view requires two distinct tabs that share a workspace.
    #[error("invalid split view pair: {0} and {1}")]
    InvalidSplitPair(TabId, TabId),
    /// A split ratio was changed while no split view is active.
    #[error("no active split view")]
    SplitViewNotActive,
}

#[cfg(test)]
mod tests {
    use rustomium_core::{TabId, WorkspaceId};

    use super::TabError;

    #[test]
    fn errors_render_actionable_messages() {
        let tab_id = TabId::new();
        let workspace_id = WorkspaceId::new();

        assert_eq!(
            TabError::TabNotFound(tab_id).to_string(),
            format!("tab not found: {tab_id}")
        );
        assert_eq!(
            TabError::WorkspaceNotFound(workspace_id).to_string(),
            format!("workspace not found: {workspace_id}")
        );
        assert_eq!(
            TabError::CannotDeleteLastWorkspace.to_string(),
            "cannot delete the last workspace"
        );
        assert_eq!(
            TabError::InvalidSplitPair(tab_id, tab_id).to_string(),
            format!("invalid split view pair: {tab_id} and {tab_id}")
        );
        assert_eq!(
            TabError::SplitViewNotActive.to_string(),
            "no active split view"
        );
    }
}
