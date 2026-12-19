//! Strongly typed identifiers used across Rustomium.

use std::fmt;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Defines a newtype wrapper around [`Uuid`] with the common identifier traits.
macro_rules! define_id {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(Uuid);

        impl $name {
            /// Creates a new random identifier.
            #[must_use]
            pub fn new() -> Self {
                Self(Uuid::new_v4())
            }

            /// Wraps an existing [`Uuid`].
            #[must_use]
            pub const fn from_uuid(uuid: Uuid) -> Self {
                Self(uuid)
            }

            /// Returns the wrapped [`Uuid`].
            #[must_use]
            pub const fn as_uuid(&self) -> Uuid {
                self.0
            }
        }

        impl Default for $name {
            fn default() -> Self {
                Self::new()
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                self.0.fmt(formatter)
            }
        }

        impl From<Uuid> for $name {
            fn from(uuid: Uuid) -> Self {
                Self(uuid)
            }
        }

        impl From<$name> for Uuid {
            fn from(id: $name) -> Self {
                id.0
            }
        }
    };
}

define_id! {
    /// Identifies a browser tab.
    TabId
}

define_id! {
    /// Identifies a workspace that groups tabs.
    WorkspaceId
}

define_id! {
    /// Identifies a browser profile.
    ProfileId
}

define_id! {
    /// Identifies a download.
    DownloadId
}

#[cfg(test)]
mod tests {
    use super::{DownloadId, ProfileId, TabId, WorkspaceId};

    #[test]
    fn ids_are_unique() {
        assert_ne!(TabId::new(), TabId::new());
        assert_ne!(WorkspaceId::new(), WorkspaceId::new());
        assert_ne!(ProfileId::new(), ProfileId::new());
        assert_ne!(DownloadId::new(), DownloadId::new());
    }

    #[test]
    fn id_display_matches_wrapped_uuid() {
        let id = TabId::new();
        assert_eq!(id.to_string(), id.as_uuid().to_string());
    }

    #[test]
    fn id_serializes_as_a_plain_string() {
        let id = WorkspaceId::new();
        let json = serde_json::to_string(&id).expect("identifier serializes");
        assert_eq!(json, format!("\"{id}\""));

        let decoded: WorkspaceId = serde_json::from_str(&json).expect("identifier deserializes");
        assert_eq!(decoded, id);
    }

    #[test]
    fn id_conversions_preserve_the_uuid() {
        let uuid = uuid::Uuid::new_v4();
        let id = ProfileId::from(uuid);
        assert_eq!(id.as_uuid(), uuid);
        assert_eq!(ProfileId::from_uuid(uuid), id);
        assert_eq!(uuid::Uuid::from(id), uuid);
    }
}
