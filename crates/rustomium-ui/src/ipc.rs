//! Typed bidirectional IPC protocol between the `WebView` UI and Rust.
//!
//! Commands flow from the `WebView` to Rust as tagged `JSON` objects tagged with
//! `"type"`, while [`UiStateSnapshot`] flows the other way to render the
//! browser chrome.

use rustomium_core::{TabId, TabLayout, ThemeMode, WorkspaceId};
use rustomium_shield::ShieldStats;
use rustomium_storage::{Bookmark, DownloadRecord, HistoryEntry};
use rustomium_tabs::Workspace;
use serde::{Deserialize, Serialize};

use crate::error::UiError;

/// A command sent from the `WebView` UI to the Rust backend.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum UiCommand {
    /// Opens a new tab, optionally at a URL and in incognito mode.
    NewTab {
        /// Optional URL to open; `None` opens the configured new-tab page.
        url: Option<String>,
        /// Whether the tab belongs to an incognito session.
        incognito: bool,
    },
    /// Closes the tab with the given identifier.
    CloseTab {
        /// Identifier of the tab to close.
        tab_id: TabId,
    },
    /// Reopens the most recently closed tab.
    ReopenClosedTab,
    /// Activates the tab with the given identifier.
    ActivateTab {
        /// Identifier of the tab to activate.
        tab_id: TabId,
    },
    /// Navigates the active tab using raw user input.
    Navigate {
        /// Omnibox text or URL entered by the user.
        input: String,
    },
    /// Navigates the active tab back in its history.
    GoBack,
    /// Navigates the active tab forward in its history.
    GoForward,
    /// Reloads the active tab.
    Reload,
    /// Toggles whether a tab is pinned.
    TogglePin {
        /// Identifier of the tab to pin or unpin.
        tab_id: TabId,
    },
    /// Toggles whether a tab is muted.
    ToggleMute {
        /// Identifier of the tab to mute or unmute.
        tab_id: TabId,
    },
    /// Suspends a tab to reclaim memory.
    SuspendTab {
        /// Identifier of the tab to suspend.
        tab_id: TabId,
    },
    /// Switches the active workspace.
    SwitchWorkspace {
        /// Identifier of the workspace to activate.
        workspace_id: WorkspaceId,
    },
    /// Creates a new workspace.
    CreateWorkspace {
        /// Display name of the workspace.
        name: String,
        /// Icon identifier or emoji for the workspace.
        icon: String,
        /// Accent color for the workspace indicator.
        color: String,
    },
    /// Switches the tab strip between horizontal and vertical layouts.
    ToggleTabLayout,
    /// Toggles the Rustomium Shield on or off.
    ToggleShield,
    /// Toggles a bookmark for the given URL.
    ToggleBookmark {
        /// URL to bookmark or remove from bookmarks.
        url: String,
        /// Display title for the bookmark.
        title: String,
    },
    /// Requests Omnibox autocomplete suggestions for a query.
    SearchOmnibox {
        /// Query typed into the Omnibox.
        query: String,
    },
    /// Sends a prompt to the AI sidebar.
    AiPrompt {
        /// AI action to perform.
        action: AiAction,
        /// Optional free-form prompt for chat or custom actions.
        prompt: Option<String>,
    },
    /// Opens a slide-over side panel, or closes it with [`SidePanel::None`].
    OpenPanel {
        /// Panel to open.
        panel: SidePanel,
    },
    /// Runs a built-in command selected from the `Ctrl+K` command palette.
    RunCommandPalette {
        /// Stable identifier of the command to run.
        command_id: String,
    },
}

/// The AI action requested from the sidebar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AiAction {
    /// Summarizes the active page.
    Summarize,
    /// Extracts key points from the active page.
    KeyPoints,
    /// Translates the active page into another language.
    Translate {
        /// Target language identifier or display name.
        target_lang: String,
    },
    /// Free-form chat about the active page.
    Chat,
}

/// A slide-over side panel in the browser chrome.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SidePanel {
    /// No side panel is open.
    #[default]
    None,
    /// AI assistant sidebar.
    Ai,
    /// Bookmarks list.
    Bookmarks,
    /// Browsing history list.
    History,
    /// Downloads list.
    Downloads,
    /// Userscripts and CSS extensions.
    Extensions,
    /// Browser settings.
    Settings,
}

/// Where an Omnibox suggestion came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SuggestionSource {
    /// A match from browsing history.
    History,
    /// A saved bookmark.
    Bookmark,
    /// A web search suggestion.
    Search,
    /// An already-open tab.
    OpenTab,
}

/// A single Omnibox autocomplete suggestion.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OmniboxSuggestion {
    /// Primary text shown in the suggestion row.
    pub title: String,
    /// Destination URL opened when the suggestion is chosen.
    pub url: String,
    /// Where the suggestion originated.
    pub source: SuggestionSource,
}

/// Compact representation of a tab for rendering the chrome UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "tab flags mirror independent browser state required by the UI protocol"
)]
pub struct TabSummary {
    /// Unique tab identifier.
    pub id: TabId,
    /// Workspace that owns the tab.
    pub workspace_id: WorkspaceId,
    /// Current page title.
    pub title: String,
    /// Current page URL.
    pub url: String,
    /// Whether the tab is pinned.
    pub pinned: bool,
    /// Whether the tab is muted.
    pub muted: bool,
    /// Whether the tab is currently producing audio.
    pub audible: bool,
    /// Whether the tab belongs to an incognito session.
    pub incognito: bool,
    /// Whether the tab renderer is suspended.
    pub suspended: bool,
    /// Whether the tab is the active tab.
    pub active: bool,
}

/// Aggregate shield counters shown in the toolbar badge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ShieldSummary {
    /// Whether the shield is enabled.
    pub enabled: bool,
    /// Total requests blocked across the session.
    pub total_blocked: u64,
    /// Requests blocked on the active site.
    pub site_blocked: u64,
    /// Requests upgraded from `http` to `https`.
    pub upgraded_https: u64,
    /// Tracking query parameters stripped from URLs.
    pub stripped_params: u64,
}

impl ShieldSummary {
    /// Builds a UI summary from aggregate [`ShieldStats`] and site counters.
    #[must_use]
    pub const fn from_stats(enabled: bool, site_blocked: u64, stats: &ShieldStats) -> Self {
        Self {
            enabled,
            total_blocked: stats.blocked_requests,
            site_blocked,
            upgraded_https: stats.upgraded_https,
            stripped_params: stats.stripped_params,
        }
    }
}

/// RAM Saver counters shown in the toolbar badge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct RamSummary {
    /// Number of tabs resident in memory.
    pub active_tabs: usize,
    /// Number of suspended tabs.
    pub suspended_tabs: usize,
    /// Estimated memory saved in megabytes.
    pub estimated_saved_mb: usize,
}

impl RamSummary {
    /// Builds a RAM summary from the counts returned by `TabManager::ram_savings_summary`.
    #[must_use]
    pub const fn from_counts(
        active_tabs: usize,
        suspended_tabs: usize,
        estimated_saved_mb: usize,
    ) -> Self {
        Self {
            active_tabs,
            suspended_tabs,
            estimated_saved_mb,
        }
    }
}

/// Complete serializable browser chrome state rendered by the `WebView`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct UiStateSnapshot {
    /// Display name of the active profile.
    pub profile_name: String,
    /// Whether the current profile is incognito.
    pub incognito: bool,
    /// Current tab strip orientation.
    pub tab_layout: TabLayout,
    /// Current color theme preference.
    pub theme: ThemeMode,
    /// All workspaces available in the profile.
    pub workspaces: Vec<Workspace>,
    /// Identifier of the active workspace.
    pub active_workspace_id: WorkspaceId,
    /// Tabs belonging to the active workspace (or all tabs to render).
    pub tabs: Vec<TabSummary>,
    /// URL of the active tab.
    pub active_url: String,
    /// Title of the active tab.
    pub active_title: String,
    /// Whether the active tab can navigate back.
    pub can_go_back: bool,
    /// Whether the active tab can navigate forward.
    pub can_go_forward: bool,
    /// Shield state and counters.
    pub shield: ShieldSummary,
    /// RAM Saver counters.
    pub ram: RamSummary,
    /// Currently open side panel.
    pub open_panel: SidePanel,
    /// Omnibox autocomplete suggestions.
    pub suggestions: Vec<OmniboxSuggestion>,
    /// Saved bookmarks.
    pub bookmarks: Vec<Bookmark>,
    /// Browsing history entries.
    pub history: Vec<HistoryEntry>,
    /// Download records.
    pub downloads: Vec<DownloadRecord>,
}

/// Parses a raw `JSON` command received from the `WebView`.
///
/// # Errors
///
/// Returns [`UiError::InvalidIpcJson`] when `raw_json` is malformed `JSON` or
/// does not match a [`UiCommand`] variant.
pub fn parse_command(raw_json: &str) -> Result<UiCommand, UiError> {
    serde_json::from_str(raw_json).map_err(UiError::InvalidIpcJson)
}

/// Serializes a [`UiStateSnapshot`] into `JSON` suitable for the `WebView`.
///
/// # Errors
///
/// Returns [`UiError::Serialization`] when the snapshot cannot be serialized.
pub fn serialize_snapshot(snapshot: &UiStateSnapshot) -> Result<String, UiError> {
    serde_json::to_string(snapshot).map_err(UiError::Serialization)
}

#[cfg(test)]
mod tests {
    use rustomium_core::{TabId, TabLayout, ThemeMode, WorkspaceId};
    use rustomium_shield::ShieldStats;
    use rustomium_storage::{Bookmark, DownloadRecord, DownloadStatus, HistoryEntry};
    use rustomium_tabs::Workspace;
    use serde::Serialize;
    use serde_json::json;

    use super::{
        AiAction, OmniboxSuggestion, RamSummary, ShieldSummary, SidePanel, SuggestionSource,
        TabSummary, UiCommand, UiStateSnapshot, parse_command, serialize_snapshot,
    };
    use crate::error::UiError;

    fn round_trip<T>(value: &T) -> T
    where
        T: Serialize + serde::de::DeserializeOwned,
    {
        let raw = serde_json::to_string(value).expect("value serializes");
        serde_json::from_str(&raw).expect("value deserializes")
    }

    fn tab_id() -> TabId {
        TabId::new()
    }

    fn workspace_id() -> WorkspaceId {
        WorkspaceId::new()
    }

    fn all_commands() -> Vec<UiCommand> {
        let tab = tab_id();
        let workspace = workspace_id();
        vec![
            UiCommand::NewTab {
                url: Some("https://example.com".to_owned()),
                incognito: false,
            },
            UiCommand::NewTab {
                url: None,
                incognito: true,
            },
            UiCommand::CloseTab { tab_id: tab },
            UiCommand::ReopenClosedTab,
            UiCommand::ActivateTab { tab_id: tab },
            UiCommand::Navigate {
                input: "rust async".to_owned(),
            },
            UiCommand::GoBack,
            UiCommand::GoForward,
            UiCommand::Reload,
            UiCommand::TogglePin { tab_id: tab },
            UiCommand::ToggleMute { tab_id: tab },
            UiCommand::SuspendTab { tab_id: tab },
            UiCommand::SwitchWorkspace {
                workspace_id: workspace,
            },
            UiCommand::CreateWorkspace {
                name: "Research".to_owned(),
                icon: "flask".to_owned(),
                color: "#7c9cff".to_owned(),
            },
            UiCommand::ToggleTabLayout,
            UiCommand::ToggleShield,
            UiCommand::ToggleBookmark {
                url: "https://rust-lang.org".to_owned(),
                title: "Rust".to_owned(),
            },
            UiCommand::SearchOmnibox {
                query: "rust".to_owned(),
            },
            UiCommand::AiPrompt {
                action: AiAction::Summarize,
                prompt: None,
            },
            UiCommand::AiPrompt {
                action: AiAction::KeyPoints,
                prompt: None,
            },
            UiCommand::AiPrompt {
                action: AiAction::Translate {
                    target_lang: "Arabic".to_owned(),
                },
                prompt: None,
            },
            UiCommand::AiPrompt {
                action: AiAction::Chat,
                prompt: Some("What is this page about?".to_owned()),
            },
            UiCommand::OpenPanel {
                panel: SidePanel::Ai,
            },
            UiCommand::RunCommandPalette {
                command_id: "toggle_shield".to_owned(),
            },
        ]
    }

    fn sample_snapshot() -> UiStateSnapshot {
        let workspace_id = WorkspaceId::new();
        let tab_id = TabId::new();
        UiStateSnapshot {
            profile_name: "Default".to_owned(),
            incognito: false,
            tab_layout: TabLayout::Vertical,
            theme: ThemeMode::Dark,
            workspaces: vec![Workspace {
                id: workspace_id,
                name: "Work".to_owned(),
                icon: "briefcase".to_owned(),
                color: "#7c9cff".to_owned(),
            }],
            active_workspace_id: workspace_id,
            tabs: vec![TabSummary {
                id: tab_id,
                workspace_id,
                title: "Rust".to_owned(),
                url: "https://rust-lang.org".to_owned(),
                pinned: true,
                muted: false,
                audible: true,
                incognito: false,
                suspended: false,
                active: true,
            }],
            active_url: "https://rust-lang.org".to_owned(),
            active_title: "Rust".to_owned(),
            can_go_back: true,
            can_go_forward: false,
            shield: ShieldSummary {
                enabled: true,
                total_blocked: 42,
                site_blocked: 3,
                upgraded_https: 5,
                stripped_params: 7,
            },
            ram: RamSummary {
                active_tabs: 2,
                suspended_tabs: 4,
                estimated_saved_mb: 320,
            },
            open_panel: SidePanel::Ai,
            suggestions: vec![OmniboxSuggestion {
                title: "Rust".to_owned(),
                url: "https://rust-lang.org".to_owned(),
                source: SuggestionSource::Bookmark,
            }],
            bookmarks: vec![Bookmark {
                id: 1,
                title: "Rust".to_owned(),
                url: "https://rust-lang.org".to_owned(),
                folder: "Dev".to_owned(),
                created_at: 1_700_000_000,
            }],
            history: vec![HistoryEntry {
                id: 2,
                url: "https://docs.rs".to_owned(),
                title: "docs.rs".to_owned(),
                visit_count: 3,
                last_visited_at: 1_700_000_100,
            }],
            downloads: vec![DownloadRecord {
                id: "download-1".to_owned(),
                url: "https://example.com/file.zip".to_owned(),
                file_path: "/tmp/file.zip".to_owned(),
                total_bytes: Some(1024),
                downloaded_bytes: 512,
                status: DownloadStatus::InProgress,
                updated_at: 1_700_000_200,
            }],
        }
    }

    #[test]
    fn every_ui_command_round_trips_through_json() {
        for command in all_commands() {
            let raw = serde_json::to_string(&command).expect("command serializes");
            let parsed = parse_command(&raw).expect("command parses");
            assert_eq!(parsed, command);
        }
    }

    #[test]
    fn commands_use_expected_type_tags() {
        let cases = [
            (UiCommand::ReopenClosedTab, "reopen_closed_tab"),
            (UiCommand::GoBack, "go_back"),
            (UiCommand::GoForward, "go_forward"),
            (UiCommand::Reload, "reload"),
            (UiCommand::ToggleTabLayout, "toggle_tab_layout"),
            (UiCommand::ToggleShield, "toggle_shield"),
        ];
        for (command, expected) in cases {
            let value = serde_json::to_value(&command).expect("command serializes");
            assert_eq!(value, json!({ "type": expected }));
        }
    }

    #[test]
    fn new_tab_supports_null_and_string_urls() {
        let with_url = parse_command(
            r#"{"type":"new_tab","url":"https://example.com","incognito":true}"#,
        )
        .expect("new_tab parses");
        assert_eq!(
            with_url,
            UiCommand::NewTab {
                url: Some("https://example.com".to_owned()),
                incognito: true,
            }
        );

        let without_url =
            parse_command(r#"{"type":"new_tab","url":null,"incognito":false}"#)
                .expect("new_tab with null url parses");
        assert_eq!(
            without_url,
            UiCommand::NewTab {
                url: None,
                incognito: false,
            }
        );
    }

    #[test]
    fn tab_id_commands_parse_uuid_strings() {
        let tab = tab_id();
        for (command_type, expected) in [
            ("close_tab", UiCommand::CloseTab { tab_id: tab }),
            ("activate_tab", UiCommand::ActivateTab { tab_id: tab }),
            ("toggle_pin", UiCommand::TogglePin { tab_id: tab }),
            ("toggle_mute", UiCommand::ToggleMute { tab_id: tab }),
            ("suspend_tab", UiCommand::SuspendTab { tab_id: tab }),
        ] {
            let raw = format!(r#"{{"type":"{command_type}","tab_id":"{tab}"}}"#);
            let parsed = parse_command(&raw).expect("tab command parses");
            assert_eq!(parsed, expected);
        }
    }

    #[test]
    fn navigate_accepts_raw_user_input() {
        let parsed = parse_command(r#"{"type":"navigate","input":"localhost:3000"}"#)
            .expect("navigate parses");
        assert_eq!(
            parsed,
            UiCommand::Navigate {
                input: "localhost:3000".to_owned(),
            }
        );
    }

    #[test]
    fn workspace_commands_round_trip() {
        let workspace = workspace_id();
        let switch_raw = format!(r#"{{"type":"switch_workspace","workspace_id":"{workspace}"}}"#);
        assert_eq!(
            parse_command(&switch_raw).expect("switch_workspace parses"),
            UiCommand::SwitchWorkspace {
                workspace_id: workspace,
            }
        );

        let create_raw =
            r##"{"type":"create_workspace","name":"Study","icon":"book","color":"#22c55e"}"##;
        assert_eq!(
            parse_command(create_raw).expect("create_workspace parses"),
            UiCommand::CreateWorkspace {
                name: "Study".to_owned(),
                icon: "book".to_owned(),
                color: "#22c55e".to_owned(),
            }
        );
    }

    #[test]
    fn toggle_bookmark_and_omnibox_search_round_trip() {
        let bookmark_raw =
            r#"{"type":"toggle_bookmark","url":"https://example.com","title":"Example"}"#;
        assert_eq!(
            parse_command(bookmark_raw).expect("toggle_bookmark parses"),
            UiCommand::ToggleBookmark {
                url: "https://example.com".to_owned(),
                title: "Example".to_owned(),
            }
        );

        let search_raw = r#"{"type":"search_omnibox","query":"rust tui"}"#;
        assert_eq!(
            parse_command(search_raw).expect("search_omnibox parses"),
            UiCommand::SearchOmnibox {
                query: "rust tui".to_owned(),
            }
        );
    }

    #[test]
    fn all_ai_actions_round_trip() {
        let actions = [
            (AiAction::Summarize, "summarize", None, None),
            (AiAction::KeyPoints, "key_points", None, None),
            (
                AiAction::Translate {
                    target_lang: "French".to_owned(),
                },
                "translate",
                Some("French"),
                None,
            ),
            (
                AiAction::Chat,
                "chat",
                None,
                Some("Summarize the article"),
            ),
        ];

        for (action, kind, lang, prompt) in actions {
            let command = UiCommand::AiPrompt {
                action: action.clone(),
                prompt: prompt.map(str::to_owned),
            };
            let raw = serde_json::to_string(&command).expect("ai_prompt serializes");
            assert_eq!(parse_command(&raw).expect("ai_prompt parses"), command);

            let mut payload = serde_json::Map::new();
            payload.insert("type".to_owned(), json!("ai_prompt"));
            let mut action_json = serde_json::Map::new();
            action_json.insert("kind".to_owned(), json!(kind));
            if let Some(target) = lang {
                action_json.insert("target_lang".to_owned(), json!(target));
            }
            payload.insert("action".to_owned(), serde_json::Value::Object(action_json));
            if let Some(text) = prompt {
                payload.insert("prompt".to_owned(), json!(text));
            } else {
                payload.insert("prompt".to_owned(), serde_json::Value::Null);
            }
            let parsed = parse_command(
                &serde_json::Value::Object(payload).to_string(),
            )
            .expect("manual ai_prompt parses");
            assert_eq!(parsed, command);
        }
    }

    #[test]
    fn all_side_panels_round_trip() {
        let panels = [
            (SidePanel::None, "none"),
            (SidePanel::Ai, "ai"),
            (SidePanel::Bookmarks, "bookmarks"),
            (SidePanel::History, "history"),
            (SidePanel::Downloads, "downloads"),
            (SidePanel::Extensions, "extensions"),
            (SidePanel::Settings, "settings"),
        ];
        for (panel, name) in panels {
            let command = UiCommand::OpenPanel { panel };
            let raw = serde_json::to_string(&command).expect("open_panel serializes");
            assert_eq!(raw, format!(r#"{{"type":"open_panel","panel":"{name}"}}"#));
            assert_eq!(parse_command(&raw).expect("open_panel parses"), command);
        }
    }

    #[test]
    fn palette_command_round_trips() {
        let command = UiCommand::RunCommandPalette {
            command_id: "open_ai".to_owned(),
        };
        let raw = serde_json::to_string(&command).expect("palette command serializes");
        assert_eq!(
            raw,
            r#"{"type":"run_command_palette","command_id":"open_ai"}"#
        );
        assert_eq!(parse_command(&raw).expect("palette command parses"), command);
    }

    #[test]
    fn invalid_json_returns_invalid_ipc_json_error() {
        for raw in ["{", "not json", "", "{ \"type\": }"] {
            let error = parse_command(raw).expect_err("invalid JSON must fail");
            assert!(matches!(error, UiError::InvalidIpcJson(_)));
            assert!(error.to_string().starts_with("invalid IPC JSON: "));
        }
    }

    #[test]
    fn unknown_command_type_is_rejected() {
        let error = parse_command(r#"{"type":"launch_missiles"}"#)
            .expect_err("unknown command must fail");
        assert!(matches!(error, UiError::InvalidIpcJson(_)));
    }

    #[test]
    fn missing_required_fields_are_rejected() {
        let error = parse_command(r#"{"type":"close_tab"}"#)
            .expect_err("missing tab_id must fail");
        assert!(matches!(error, UiError::InvalidIpcJson(_)));

        let error = parse_command(r#"{"type":"navigate"}"#)
            .expect_err("missing input must fail");
        assert!(matches!(error, UiError::InvalidIpcJson(_)));
    }

    #[test]
    fn parse_command_rejects_trailing_data() {
        let error = parse_command(r#"{"type":"go_back"} trailing"#)
            .expect_err("trailing data must fail");
        assert!(matches!(error, UiError::InvalidIpcJson(_)));
    }

    #[test]
    fn snapshot_serialization_contains_every_field() {
        let snapshot = sample_snapshot();
        let raw = serialize_snapshot(&snapshot).expect("snapshot serializes");
        let value: serde_json::Value = serde_json::from_str(&raw).expect("snapshot is valid JSON");

        let object = value.as_object().expect("snapshot is an object");
        for key in [
            "profile_name",
            "incognito",
            "tab_layout",
            "theme",
            "workspaces",
            "active_workspace_id",
            "tabs",
            "active_url",
            "active_title",
            "can_go_back",
            "can_go_forward",
            "shield",
            "ram",
            "open_panel",
            "suggestions",
            "bookmarks",
            "history",
            "downloads",
        ] {
            assert!(object.contains_key(key), "missing snapshot field: {key}");
        }
        assert_eq!(value["tab_layout"], json!("vertical"));
        assert_eq!(value["theme"], json!("dark"));
        assert_eq!(value["open_panel"], json!("ai"));
        assert_eq!(value["shield"]["total_blocked"], json!(42));
        assert_eq!(value["ram"]["estimated_saved_mb"], json!(320));
        assert_eq!(value["suggestions"][0]["source"], json!("bookmark"));
    }

    #[test]
    fn snapshot_round_trips_through_json() {
        let snapshot = sample_snapshot();
        let decoded: UiStateSnapshot = round_trip(&snapshot);
        assert_eq!(decoded, snapshot);
    }

    #[test]
    fn shield_summary_builds_from_shield_stats() {
        let stats = ShieldStats {
            blocked_requests: 120,
            upgraded_https: 4,
            stripped_params: 9,
        };
        let summary = ShieldSummary::from_stats(true, 11, &stats);
        assert_eq!(
            summary,
            ShieldSummary {
                enabled: true,
                total_blocked: 120,
                site_blocked: 11,
                upgraded_https: 4,
                stripped_params: 9,
            }
        );
    }

    #[test]
    fn ram_summary_builds_from_counts() {
        let summary = RamSummary::from_counts(5, 2, 160);
        assert_eq!(
            summary,
            RamSummary {
                active_tabs: 5,
                suspended_tabs: 2,
                estimated_saved_mb: 160,
            }
        );
        assert_eq!(RamSummary::default(), RamSummary::from_counts(0, 0, 0));
    }

    #[test]
    fn suggestion_sources_serialize_as_snake_case() {
        let sources = [
            (SuggestionSource::History, "\"history\""),
            (SuggestionSource::Bookmark, "\"bookmark\""),
            (SuggestionSource::Search, "\"search\""),
            (SuggestionSource::OpenTab, "\"open_tab\""),
        ];
        for (source, expected) in sources {
            assert_eq!(
                serde_json::to_string(&source).expect("source serializes"),
                expected
            );
        }
    }
}
