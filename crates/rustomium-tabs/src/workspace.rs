//! Workspaces and split-view layout types.

use rustomium_core::{TabId, WorkspaceId};
use serde::{Deserialize, Serialize};

/// Minimum allowed split-view ratio for the primary pane.
pub const MIN_SPLIT_RATIO: f32 = 0.2;
/// Maximum allowed split-view ratio for the primary pane.
pub const MAX_SPLIT_RATIO: f32 = 0.8;
/// Default split-view ratio used when a supplied ratio is not a number.
pub const DEFAULT_SPLIT_RATIO: f32 = 0.5;

/// Clamps a split ratio to the supported `[0.2, 0.8]` range.
///
/// Non-finite `NaN` input falls back to [`DEFAULT_SPLIT_RATIO`]; infinity is
/// clamped to the nearest bound.
#[must_use]
pub fn clamp_split_ratio(ratio: f32) -> f32 {
    if ratio.is_nan() {
        DEFAULT_SPLIT_RATIO
    } else {
        ratio.clamp(MIN_SPLIT_RATIO, MAX_SPLIT_RATIO)
    }
}

/// A named workspace grouping related tabs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Workspace {
    /// Unique workspace identifier.
    pub id: WorkspaceId,
    /// Display name shown in the workspace switcher.
    pub name: String,
    /// Icon identifier or emoji displayed next to the name.
    pub icon: String,
    /// Accent color used for the workspace indicator.
    pub color: String,
}

impl Workspace {
    /// Creates a new workspace with a fresh identifier.
    #[must_use]
    pub fn new(name: impl Into<String>, icon: impl Into<String>, color: impl Into<String>) -> Self {
        Self {
            id: WorkspaceId::new(),
            name: name.into(),
            icon: icon.into(),
            color: color.into(),
        }
    }
}

/// Side-by-side split view pairing two tabs.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SplitView {
    /// Tab shown in the primary (left/top) pane.
    pub primary: TabId,
    /// Tab shown in the secondary (right/bottom) pane.
    pub secondary: TabId,
    /// Fraction of space allocated to the primary pane, clamped to `[0.2, 0.8]`.
    pub ratio: f32,
}

impl SplitView {
    /// Creates a split view with the ratio clamped to the valid range.
    #[must_use]
    pub fn new(primary: TabId, secondary: TabId, ratio: f32) -> Self {
        Self {
            primary,
            secondary,
            ratio: clamp_split_ratio(ratio),
        }
    }

    /// Updates the split ratio, clamping it to the valid range.
    pub fn set_ratio(&mut self, ratio: f32) {
        self.ratio = clamp_split_ratio(ratio);
    }
}

#[cfg(test)]
mod tests {
    use rustomium_core::TabId;

    use super::{
        DEFAULT_SPLIT_RATIO, MAX_SPLIT_RATIO, MIN_SPLIT_RATIO, SplitView, Workspace,
        clamp_split_ratio,
    };

    fn assert_close(actual: f32, expected: f32) {
        assert!(
            (actual - expected).abs() < 1e-6,
            "expected {expected}, got {actual}"
        );
    }

    #[test]
    fn workspace_new_sets_fields_and_unique_id() {
        let first = Workspace::new("Work", "briefcase", "#111111");
        let second = Workspace::new("Work", "briefcase", "#111111");

        assert_eq!(first.name, "Work");
        assert_eq!(first.icon, "briefcase");
        assert_eq!(first.color, "#111111");
        assert_ne!(first.id, second.id);
    }

    #[test]
    fn split_ratio_is_clamped_to_bounds() {
        assert_close(clamp_split_ratio(0.0), MIN_SPLIT_RATIO);
        assert_close(clamp_split_ratio(1.0), MAX_SPLIT_RATIO);
        assert_close(clamp_split_ratio(0.5), DEFAULT_SPLIT_RATIO);
        assert_close(clamp_split_ratio(f32::NAN), DEFAULT_SPLIT_RATIO);
        assert_close(clamp_split_ratio(f32::INFINITY), MAX_SPLIT_RATIO);
        assert_close(clamp_split_ratio(f32::NEG_INFINITY), MIN_SPLIT_RATIO);
    }

    #[test]
    fn split_view_new_and_set_ratio_clamp() {
        let primary = TabId::new();
        let secondary = TabId::new();

        let mut split = SplitView::new(primary, secondary, 0.95);
        assert_eq!(split.primary, primary);
        assert_eq!(split.secondary, secondary);
        assert_close(split.ratio, MAX_SPLIT_RATIO);

        split.set_ratio(0.05);
        assert_close(split.ratio, MIN_SPLIT_RATIO);

        split.set_ratio(0.65);
        assert_close(split.ratio, 0.65);
    }
}
