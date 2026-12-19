//! Core types, Omnibox resolver, settings, profiles, and browser events for Rustomium.
//!
//! This crate contains the pure, deterministic foundation shared by every
//! Rustomium subsystem. It is fully safe Rust (`#![forbid(unsafe_code)]`) and
//! has no runtime side effects.

#![forbid(unsafe_code)]

pub mod error;
pub mod events;
pub mod ids;
pub mod omnibox;
pub mod profile;
pub mod settings;

pub use error::CoreError;
pub use events::{BrowserEvent, DownloadState};
pub use ids::{DownloadId, ProfileId, TabId, WorkspaceId};
pub use omnibox::{OmniboxResolver, ResolvedNavigation, SearchEngine, url_encode_query};
pub use profile::{ProfileConfig, ProfileKind};
pub use settings::{AiProviderConfig, BrowserSettings, TabLayout, ThemeMode};
