//! Browser profiles and incognito mode.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::{ids::ProfileId, settings::BrowserSettings};

/// How a profile isolates and persists data.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProfileKind {
    /// Persistent profile backed by an on-disk data directory.
    Standard,
    /// Ephemeral profile whose data is discarded when it closes.
    Incognito,
}

/// A named browser profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileConfig {
    /// Stable profile identifier.
    pub id: ProfileId,
    /// Display name shown in the profile switcher.
    pub name: String,
    /// Persistence mode.
    pub kind: ProfileKind,
    /// Optional data directory; `None` means the application default.
    pub data_dir: Option<PathBuf>,
    /// Settings applied to this profile.
    pub settings: BrowserSettings,
}

impl ProfileConfig {
    /// Creates the standard profile with default settings.
    #[must_use]
    pub fn default_profile() -> Self {
        Self {
            id: ProfileId::new(),
            name: "Default".to_owned(),
            kind: ProfileKind::Standard,
            data_dir: None,
            settings: BrowserSettings::default(),
        }
    }

    /// Creates an ephemeral incognito profile with default settings.
    #[must_use]
    pub fn incognito() -> Self {
        Self {
            id: ProfileId::new(),
            name: "Incognito".to_owned(),
            kind: ProfileKind::Incognito,
            data_dir: None,
            settings: BrowserSettings::default(),
        }
    }

    /// Returns `true` when this profile discards its data on close.
    #[must_use]
    pub fn is_incognito(&self) -> bool {
        self.kind == ProfileKind::Incognito
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::{ProfileConfig, ProfileKind};

    #[test]
    fn default_profile_is_standard_and_named() {
        let profile = ProfileConfig::default_profile();
        assert_eq!(profile.name, "Default");
        assert_eq!(profile.kind, ProfileKind::Standard);
        assert!(profile.data_dir.is_none());
        assert!(!profile.is_incognito());
    }

    #[test]
    fn incognito_profile_is_ephemeral() {
        let profile = ProfileConfig::incognito();
        assert_eq!(profile.name, "Incognito");
        assert_eq!(profile.kind, ProfileKind::Incognito);
        assert!(profile.data_dir.is_none());
        assert!(profile.is_incognito());
    }

    #[test]
    fn profile_helpers_create_unique_ids() {
        assert_ne!(
            ProfileConfig::default_profile().id,
            ProfileConfig::default_profile().id
        );
        assert_ne!(ProfileConfig::incognito().id, ProfileConfig::incognito().id);
    }

    #[test]
    fn profile_round_trips_through_json() {
        let profile = ProfileConfig {
            data_dir: Some(PathBuf::from("/tmp/rustomium/profile")),
            ..ProfileConfig::default_profile()
        };

        let json = serde_json::to_string(&profile).expect("profile serializes");
        let decoded: ProfileConfig = serde_json::from_str(&json).expect("profile deserializes");
        assert_eq!(decoded, profile);
    }
}
