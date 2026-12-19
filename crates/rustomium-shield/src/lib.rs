//! High-speed Rust ad/tracker blocker and HTTPS upgrader.
//!
//! The shield evaluates each request with a set of regex-free domain, path,
//! and exception rules. Domain lookups cost one hash lookup per host label,
//! tracking query parameters are removed from allowed URLs, and plain `http`
//! requests are upgraded to `https` except on local or internal hosts.
//!
//! ```
//! use rustomium_shield::{ShieldDecision, ShieldEngine};
//!
//! let mut shield = ShieldEngine::with_defaults();
//! let decision = shield.evaluate("https://doubleclick.net/ad.js", None);
//! assert!(matches!(decision, ShieldDecision::Block { .. }));
//! ```

pub mod defaults;
pub mod engine;
pub mod rules;

pub use defaults::{DEFAULT_BLOCK_RULES, DEFAULT_TRACKING_PARAMS};
pub use engine::{BlockReason, ShieldDecision, ShieldEngine, ShieldError, ShieldStats};
pub use rules::FilterRule;
