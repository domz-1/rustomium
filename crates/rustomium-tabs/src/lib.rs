//! Tab manager, workspaces, split view, and smart RAM auto-suspender.
//!
//! This crate provides a pure, deterministic model for browser tab state:
//! workspaces group tabs, split view pairs two tabs with a bounded ratio,
//! history supports back/forward navigation, and the RAM auto-suspender
//! hibernates idle background tabs while protecting active, split, pinned,
//! audible, and already-suspended tabs.
//!
//! All public state types are serializable with `serde` and the crate is
//! fully safe Rust (`#![forbid(unsafe_code)]`).

#![forbid(unsafe_code)]

pub mod error;
pub mod manager;
pub mod tab;
pub mod workspace;

pub use error::TabError;
pub use manager::{
    ESTIMATED_SAVED_MB_PER_TAB, MAX_CLOSED_TAB_HISTORY, TabManager, now_unix_timestamp,
};
pub use tab::{ClosedTabSnapshot, Tab, TabHistory, TabLifecycle};
pub use workspace::{
    DEFAULT_SPLIT_RATIO, MAX_SPLIT_RATIO, MIN_SPLIT_RATIO, SplitView, Workspace, clamp_split_ratio,
};
