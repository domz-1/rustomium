//! Async Rust network client, shield integration, and download manager for
//! Rustomium.
//!
//! [`NetClient`] evaluates every request through the shared
//! [`ShieldEngine`] before performing any network I/O, applying HTTPS
//! upgrades and tracking-parameter removal to allowed URLs. [`DownloadManager`]
//! streams checked downloads to disk while tracking byte progress and
//! supporting cancellation.
//!
//! The crate is fully safe Rust (`#![forbid(unsafe_code)]`) and requires no
//! external network access for its test suite.

#![forbid(unsafe_code)]

mod client;
mod downloads;
mod error;

#[cfg(test)]
mod test_util;

pub use client::{FetchResponse, NetClient};
pub use downloads::{DownloadManager, DownloadProgress};
pub use error::NetError;

pub use rustomium_core::{DownloadId, DownloadState};
pub use rustomium_shield::{BlockReason, ShieldDecision, ShieldEngine};
