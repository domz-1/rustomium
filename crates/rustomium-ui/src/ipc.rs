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
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
    /// Searches the active page for a query string, continuing forward or backward.
    FindInPage {
        /// Text to locate in the active page.
        query: String,
        /// Whether to search forward from the current match.
        forward: bool,
    },
    /// Clears the active find-in-page query and its highlights.
    ClearFind,
    /// Sets the active page zoom factor to an explicit level.
    SetZoom {
        /// Zoom multiplier where `1.0` represents 100%.
        level: f64,
    },
    /// Increases the active page zoom by one step.
    ZoomIn,
    /// Decreases the active page zoom by one step.
    ZoomOut,
    /// Resets the active page zoom to 100%.
    ZoomReset,
    /// Toggles developer tools for the active page.
    ToggleDevTools,
    /// Toggles visibility of the bookmarks bar under the toolbar.
    ToggleBookmarkBar,
    /// Toggles reader mode for the active page.
    ToggleReaderMode,
    /// Saves a site credential for autofill.
    SavePassword {
        /// Origin associated with the credential.
        origin: String,
        /// Account username for the origin.
        username: String,
        /// Plaintext password submitted to the backend for secure storage only.
        password: String,
    },
    /// Deletes a saved credential by identifier.
    DeletePassword {
        /// Identifier of the stored credential to remove.
        id: i64,
    },
    /// Opens the print dialog for the active page.
    PrintPage,
    /// Saves the active page to disk.
    SavePage,
    /// Loads an unpacked Chrome extension directory containing `manifest.json`.
    InstallChromeExtension {
        /// Local filesystem path to the unpacked extension directory.
        dir_path: String,
    },
    /// Downloads and installs an extension directly from the Chrome Web Store.
    InstallChromeWebStore {
        /// Chrome Web Store URL (`chromewebstore.google.com/detail/.../<id>`) or 32-char id.
        url_or_id: String,
    },
    /// Installs a `// ==UserScript==` directly from source text.
    InstallUserscript {
        /// Raw userscript source including metadata header.
        source: String,
    },
    /// Enables or disables an installed extension.
    ToggleExtension {
        /// Unique extension identifier.
        id: String,
        /// Target enabled state.
        enabled: bool,
    },
    /// Removes an installed extension by identifier.
    RemoveExtension {
        /// Unique extension identifier.
        id: String,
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
    /// Saved site credentials.
    Passwords,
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
    /// Optional favicon URL for the tab.
    #[serde(default)]
    pub favicon_url: Option<String>,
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

/// Safe public metadata for a saved credential.
///
/// Plaintext passwords are never included in [`UiStateSnapshot`] or exposed to
/// the `WebView`; only this display metadata crosses the IPC boundary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct PasswordSummary {
    /// Identifier of the stored credential.
    pub id: i64,
    /// Origin the credential applies to.
    pub origin: String,
    /// Username associated with the credential.
    pub username: String,
    /// Unix timestamp in seconds of the last credential update.
    pub updated_at: i64,
}

/// Display metadata for an installed Chrome extension or userscript.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ExtensionSummary {
    /// Unique extension identifier.
    pub id: String,
    /// Display name from `manifest.json` or `@name`.
    pub name: String,
    /// Extension version string.
    pub version: String,
    /// Short description of what the extension does.
    pub description: String,
    /// Whether the extension is currently enabled.
    pub enabled: bool,
    /// Number of URL match patterns declared by the extension.
    pub matches_count: usize,
}

const fn default_zoom_level() -> f64 {
    1.0
}

const fn default_show_bookmarks_bar() -> bool {
    true
}

/// Complete serializable browser chrome state rendered by the `WebView`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "snapshot flags mirror independent browser UI toggles required by the protocol"
)]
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
    /// Active page zoom multiplier where `1.0` is 100%.
    #[serde(default = "default_zoom_level")]
    pub zoom_level: f64,
    /// Whether the bookmarks bar is visible below the toolbar.
    #[serde(default = "default_show_bookmarks_bar")]
    pub show_bookmarks_bar: bool,
    /// Whether reader mode is active for the current page.
    #[serde(default)]
    pub reader_mode: bool,
    /// Active find-in-page query, if a search is open.
    #[serde(default)]
    pub find_query: Option<String>,
    /// Safe metadata for saved passwords; never contains plaintext secrets.
    #[serde(default)]
    pub passwords: Vec<PasswordSummary>,
    /// Installed Chrome extensions and userscripts.
    #[serde(default)]
    pub extensions: Vec<ExtensionSummary>,
}

impl Default for UiStateSnapshot {
    fn default() -> Self {
        Self {
            profile_name: String::new(),
            incognito: false,
            tab_layout: TabLayout::default(),
            theme: ThemeMode::default(),
            workspaces: Vec::new(),
            active_workspace_id: WorkspaceId::default(),
            tabs: Vec::new(),
            active_url: String::new(),
            active_title: String::new(),
            can_go_back: false,
            can_go_forward: false,
            shield: ShieldSummary::default(),
            ram: RamSummary::default(),
            open_panel: SidePanel::default(),
            suggestions: Vec::new(),
            bookmarks: Vec::new(),
            history: Vec::new(),
            downloads: Vec::new(),
            zoom_level: default_zoom_level(),
            show_bookmarks_bar: default_show_bookmarks_bar(),
            reader_mode: false,
            find_query: None,
            passwords: Vec::new(),
            extensions: Vec::new(),
        }
    }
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
        AiAction, OmniboxSuggestion, PasswordSummary, RamSummary, ShieldSummary, SidePanel,
        SuggestionSource, TabSummary, UiCommand, UiStateSnapshot, parse_command,
        serialize_snapshot,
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
            UiCommand::FindInPage {
                query: "rustomium".to_owned(),
                forward: true,
            },
            UiCommand::FindInPage {
                query: "rustomium".to_owned(),
                forward: false,
            },
            UiCommand::ClearFind,
            UiCommand::SetZoom { level: 1.25 },
            UiCommand::ZoomIn,
            UiCommand::ZoomOut,
            UiCommand::ZoomReset,
            UiCommand::ToggleDevTools,
            UiCommand::ToggleBookmarkBar,
            UiCommand::ToggleReaderMode,
            UiCommand::SavePassword {
                origin: "https://example.com".to_owned(),
                username: "alice".to_owned(),
                password: "correct horse battery staple".to_owned(),
            },
            UiCommand::DeletePassword { id: 7 },
            UiCommand::PrintPage,
            UiCommand::SavePage,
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
                favicon_url: Some("https://rust-lang.org/favicon.ico".to_owned()),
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
            zoom_level: 1.25,
            show_bookmarks_bar: true,
            reader_mode: true,
            find_query: Some("rust".to_owned()),
            passwords: vec![PasswordSummary {
                id: 7,
                origin: "https://example.com".to_owned(),
                username: "alice".to_owned(),
                updated_at: 1_700_000_300,
            }],
            extensions: Vec::new(),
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
            (UiCommand::ClearFind, "clear_find"),
            (UiCommand::ZoomIn, "zoom_in"),
            (UiCommand::ZoomOut, "zoom_out"),
            (UiCommand::ZoomReset, "zoom_reset"),
            (UiCommand::ToggleDevTools, "toggle_dev_tools"),
            (UiCommand::ToggleBookmarkBar, "toggle_bookmark_bar"),
            (UiCommand::ToggleReaderMode, "toggle_reader_mode"),
            (UiCommand::PrintPage, "print_page"),
            (UiCommand::SavePage, "save_page"),
        ];
        for (command, expected) in cases {
            let value = serde_json::to_value(&command).expect("command serializes");
            assert_eq!(value, json!({ "type": expected }));
        }
    }

    #[test]
    fn new_tab_supports_null_and_string_urls() {
        let with_url =
            parse_command(r#"{"type":"new_tab","url":"https://example.com","incognito":true}"#)
                .expect("new_tab parses");
        assert_eq!(
            with_url,
            UiCommand::NewTab {
                url: Some("https://example.com".to_owned()),
                incognito: true,
            }
        );

        let without_url = parse_command(r#"{"type":"new_tab","url":null,"incognito":false}"#)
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
            (AiAction::Chat, "chat", None, Some("Summarize the article")),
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
            let parsed = parse_command(&serde_json::Value::Object(payload).to_string())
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
            (SidePanel::Passwords, "passwords"),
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
        assert_eq!(
            parse_command(&raw).expect("palette command parses"),
            command
        );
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
        let error =
            parse_command(r#"{"type":"launch_missiles"}"#).expect_err("unknown command must fail");
        assert!(matches!(error, UiError::InvalidIpcJson(_)));
    }

    #[test]
    fn missing_required_fields_are_rejected() {
        let error = parse_command(r#"{"type":"close_tab"}"#).expect_err("missing tab_id must fail");
        assert!(matches!(error, UiError::InvalidIpcJson(_)));

        let error = parse_command(r#"{"type":"navigate"}"#).expect_err("missing input must fail");
        assert!(matches!(error, UiError::InvalidIpcJson(_)));
    }

    #[test]
    fn parse_command_rejects_trailing_data() {
        let error =
            parse_command(r#"{"type":"go_back"} trailing"#).expect_err("trailing data must fail");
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
            "zoom_level",
            "show_bookmarks_bar",
            "reader_mode",
            "find_query",
            "passwords",
        ] {
            assert!(object.contains_key(key), "missing snapshot field: {key}");
        }
        assert_eq!(value["tab_layout"], json!("vertical"));
        assert_eq!(value["theme"], json!("dark"));
        assert_eq!(value["open_panel"], json!("ai"));
        assert_eq!(value["shield"]["total_blocked"], json!(42));
        assert_eq!(value["ram"]["estimated_saved_mb"], json!(320));
        assert_eq!(value["suggestions"][0]["source"], json!("bookmark"));
        assert_eq!(value["show_bookmarks_bar"], json!(true));
        assert_eq!(value["reader_mode"], json!(true));
        assert_eq!(value["find_query"], json!("rust"));
        assert_eq!(value["passwords"][0]["username"], json!("alice"));
        assert_eq!(
            value["tabs"][0]["favicon_url"],
            json!("https://rust-lang.org/favicon.ico")
        );
    }

    #[test]
    fn tab_summary_favicon_url_is_optional_and_defaults_to_none() {
        let snapshot = sample_snapshot();
        let tab = &snapshot.tabs[0];
        let decoded: TabSummary = round_trip(tab);
        assert_eq!(decoded.favicon_url, tab.favicon_url);

        let mut value = serde_json::to_value(tab).expect("tab serializes");
        value
            .as_object_mut()
            .expect("tab is an object")
            .remove("favicon_url");
        let legacy: TabSummary = serde_json::from_value(value).expect("legacy tab parses");
        assert_eq!(legacy.favicon_url, None);
        assert_eq!(legacy.title, "Rust");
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

    #[test]
    fn find_in_page_and_clear_find_parse_exact_payloads() {
        let forward =
            parse_command(r#"{"type":"find_in_page","query":"rustomium","forward":true}"#)
                .expect("find_in_page forward parses");
        assert_eq!(
            forward,
            UiCommand::FindInPage {
                query: "rustomium".to_owned(),
                forward: true,
            }
        );

        let backward =
            parse_command(r#"{"type":"find_in_page","query":"rustomium","forward":false}"#)
                .expect("find_in_page backward parses");
        assert_eq!(
            backward,
            UiCommand::FindInPage {
                query: "rustomium".to_owned(),
                forward: false,
            }
        );

        assert_eq!(
            parse_command(r#"{"type":"clear_find"}"#).expect("clear_find parses"),
            UiCommand::ClearFind
        );
    }

    #[test]
    fn zoom_commands_parse_exact_payloads() {
        assert_eq!(
            parse_command(r#"{"type":"set_zoom","level":1.5}"#).expect("set_zoom parses"),
            UiCommand::SetZoom { level: 1.5 }
        );
        assert_eq!(
            parse_command(r#"{"type":"zoom_in"}"#).expect("zoom_in parses"),
            UiCommand::ZoomIn
        );
        assert_eq!(
            parse_command(r#"{"type":"zoom_out"}"#).expect("zoom_out parses"),
            UiCommand::ZoomOut
        );
        assert_eq!(
            parse_command(r#"{"type":"zoom_reset"}"#).expect("zoom_reset parses"),
            UiCommand::ZoomReset
        );
    }

    #[test]
    fn chrome_toggle_commands_parse_exact_payloads() {
        for (raw, expected) in [
            (r#"{"type":"toggle_dev_tools"}"#, UiCommand::ToggleDevTools),
            (
                r#"{"type":"toggle_bookmark_bar"}"#,
                UiCommand::ToggleBookmarkBar,
            ),
            (
                r#"{"type":"toggle_reader_mode"}"#,
                UiCommand::ToggleReaderMode,
            ),
            (r#"{"type":"print_page"}"#, UiCommand::PrintPage),
            (r#"{"type":"save_page"}"#, UiCommand::SavePage),
        ] {
            assert_eq!(parse_command(raw).expect("toggle command parses"), expected);
        }
    }

    #[test]
    fn password_commands_parse_exact_payloads() {
        let save = parse_command(
            r#"{"type":"save_password","origin":"https://example.com","username":"alice","password":"s3cret"}"#,
        )
        .expect("save_password parses");
        assert_eq!(
            save,
            UiCommand::SavePassword {
                origin: "https://example.com".to_owned(),
                username: "alice".to_owned(),
                password: "s3cret".to_owned(),
            }
        );

        let delete =
            parse_command(r#"{"type":"delete_password","id":7}"#).expect("delete_password parses");
        assert_eq!(delete, UiCommand::DeletePassword { id: 7 });
    }

    #[test]
    fn snapshot_defaults_match_chrome_defaults() {
        let snapshot = UiStateSnapshot::default();
        assert!((snapshot.zoom_level - 1.0).abs() < f64::EPSILON);
        assert!(snapshot.show_bookmarks_bar);
        assert!(!snapshot.reader_mode);
        assert_eq!(snapshot.find_query, None);
        assert_eq!(snapshot.passwords, Vec::<PasswordSummary>::new());
        assert_eq!(snapshot.open_panel, SidePanel::None);
    }

    #[test]
    fn snapshot_deserializes_legacy_payload_without_chrome_fields() {
        let mut value = serde_json::to_value(sample_snapshot()).expect("snapshot serializes");
        let object = value.as_object_mut().expect("snapshot is an object");
        for key in [
            "zoom_level",
            "show_bookmarks_bar",
            "reader_mode",
            "find_query",
            "passwords",
        ] {
            object.remove(key);
        }
        let decoded: UiStateSnapshot =
            serde_json::from_value(value).expect("legacy snapshot parses");
        assert!((decoded.zoom_level - 1.0).abs() < f64::EPSILON);
        assert!(decoded.show_bookmarks_bar);
        assert!(!decoded.reader_mode);
        assert_eq!(decoded.find_query, None);
        assert_eq!(decoded.passwords, Vec::<PasswordSummary>::new());
    }

    #[test]
    fn password_summary_serializes_only_safe_metadata() {
        let summary = PasswordSummary {
            id: 7,
            origin: "https://example.com".to_owned(),
            username: "alice".to_owned(),
            updated_at: 1_700_000_300,
        };
        let value = serde_json::to_value(&summary).expect("password summary serializes");
        assert_eq!(
            value,
            json!({
                "id": 7,
                "origin": "https://example.com",
                "username": "alice",
                "updated_at": 1_700_000_300_i64,
            })
        );
        let object = value.as_object().expect("password summary is an object");
        assert!(!object.contains_key("password"));
        assert!(!object.contains_key("secret"));
        assert_eq!(object.len(), 4);
    }

    #[test]
    fn snapshot_password_entries_never_expose_plaintext() {
        let snapshot = sample_snapshot();
        let raw = serialize_snapshot(&snapshot).expect("snapshot serializes");
        let value: serde_json::Value = serde_json::from_str(&raw).expect("snapshot is valid JSON");
        let entry = &value["passwords"][0];
        assert_eq!(entry["id"], json!(7));
        assert_eq!(entry["origin"], json!("https://example.com"));
        assert_eq!(entry["username"], json!("alice"));
        assert_eq!(entry["updated_at"], json!(1_700_000_300));
        assert!(entry.get("password").is_none());
        assert!(!raw.contains("\"password\""));
        assert!(!raw.contains("correct horse battery staple"));
    }

    #[test]
    fn passwords_side_panel_serializes_with_chrome_name() {
        let command = UiCommand::OpenPanel {
            panel: SidePanel::Passwords,
        };
        let raw = serde_json::to_string(&command).expect("open_panel serializes");
        assert_eq!(raw, r#"{"type":"open_panel","panel":"passwords"}"#);
        assert_eq!(parse_command(&raw).expect("open_panel parses"), command);
    }
}
