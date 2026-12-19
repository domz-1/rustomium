//! Unified application controller tying together every Rustomium subsystem.

use std::collections::{HashMap, HashSet};

use anyhow::{Context, anyhow};
use rustomium_ai::AiClient;
use rustomium_cdp::{
    BrowserVersion, CdpBackend, DomNodeSummary, EvaluateResult, NavigateResult, TargetInfo,
};
use rustomium_core::{OmniboxResolver, ProfileConfig, TabId, TabLayout, WorkspaceId};
use rustomium_extensions::{
    ExtensionRegistry, RunAt, chrome_web_store_crx_url, extract_crx_to_dir,
    parse_chrome_web_store_id,
};
use rustomium_net::{NetClient, ShieldDecision};
use rustomium_shield::ShieldEngine;
use rustomium_storage::{BrowserStore, SavedTab};
use rustomium_tabs::{TabManager, now_unix_timestamp};
use rustomium_ui::{
    ExtensionSummary, OmniboxSuggestion, PasswordSummary, RamSummary, ShieldSummary, SidePanel,
    SuggestionSource, TabSummary, UiCommand, UiStateSnapshot, parse_command, serialize_snapshot,
};

/// Maximum number of bookmarks, history entries, and downloads included in a UI snapshot.
const SNAPSHOT_LIST_LIMIT: usize = 100;

/// Maximum number of bookmarks and history entries returned as Omnibox suggestions.
const OMNIBOX_SOURCE_LIMIT: usize = 5;

/// Minimum page zoom multiplier (25%).
const MIN_ZOOM_LEVEL: f64 = 0.25;

/// Maximum page zoom multiplier (500%).
const MAX_ZOOM_LEVEL: f64 = 5.0;

/// Zoom step applied by `ZoomIn` and `ZoomOut`.
const ZOOM_STEP: f64 = 0.1;

/// Unified live state for a single Rustomium browser profile.
#[derive(Debug)]
pub struct AppController {
    /// Active browser profile and its settings.
    pub profile: ProfileConfig,
    /// Omnibox input resolver configured for the profile's search engine.
    pub omnibox: OmniboxResolver,
    /// Persistence layer for history, bookmarks, downloads, and sessions.
    pub store: BrowserStore,
    /// Ad, tracker, and HTTPS-upgrade engine.
    pub shield: ShieldEngine,
    /// Tabs, workspaces, split view, and RAM suspension state.
    pub tabs: TabManager,
    /// Installed userscripts and custom CSS styles.
    pub extensions: ExtensionRegistry,
    /// Async AI provider client for the sidebar.
    pub ai: AiClient,
    /// Currently open slide-over side panel.
    pub open_panel: SidePanel,
    /// Most recent Omnibox autocomplete suggestions.
    pub last_suggestions: Vec<OmniboxSuggestion>,
    /// Active page zoom multiplier, clamped to `[0.25, 5.0]`.
    pub zoom_level: f64,
    /// Favicon URLs discovered from live page documents, keyed by tab.
    favicon_overrides: HashMap<TabId, String>,
    /// Whether the bookmarks bar is visible below the toolbar.
    pub show_bookmarks_bar: bool,
    /// Whether reader mode is active for the current page.
    pub reader_mode: bool,
    /// Active find-in-page query, if a search is open.
    pub find_query: Option<String>,
    /// Whether `DevTools` is open on the active content page.
    pub dev_tools_open: bool,
}

impl AppController {
    /// Builds a controller around an existing profile and storage handle.
    ///
    /// This constructor does not open an initial tab; use
    /// [`Self::open_for_profile`] to restore a session or open `home_url`.
    #[must_use]
    pub fn new(profile: ProfileConfig, store: BrowserStore) -> Self {
        let settings = profile.settings.clone();
        let omnibox = OmniboxResolver::new(settings.search_engine.clone());
        let mut shield = ShieldEngine::with_defaults();
        shield.set_enabled(settings.shield_enabled);
        shield.set_https_upgrade(settings.https_only);
        let ai = AiClient::new(settings.ai);

        Self {
            profile,
            omnibox,
            store,
            shield,
            tabs: TabManager::new(),
            extensions: ExtensionRegistry::new(),
            ai,
            open_panel: SidePanel::None,
            last_suggestions: Vec::new(),
            zoom_level: 1.0,
            favicon_overrides: HashMap::new(),
            show_bookmarks_bar: true,
            reader_mode: false,
            find_query: None,
            dev_tools_open: false,
        }
    }

    /// Opens a named profile using persistent storage or an ephemeral incognito database.
    ///
    /// Standard profiles store their database under the platform local data
    /// directory and restore their previously saved session tabs. Incognito
    /// profiles use an in-memory database and always start at `home_url`.
    ///
    /// # Errors
    ///
    /// Returns an error when the data directory cannot be resolved or created,
    /// the database cannot be opened, or the saved session cannot be restored.
    pub fn open_for_profile(name: &str, incognito: bool) -> anyhow::Result<Self> {
        let mut profile = if incognito {
            ProfileConfig::incognito()
        } else {
            ProfileConfig::default_profile()
        };
        name.clone_into(&mut profile.name);

        let store = if incognito {
            BrowserStore::open_in_memory().context("failed to open in-memory browser store")?
        } else {
            let base = dirs::data_local_dir()
                .ok_or_else(|| anyhow!("could not determine the platform local data directory"))?;
            let profile_dir = base
                .join("rustomium")
                .join("profiles")
                .join(profile_directory_component(name));
            std::fs::create_dir_all(&profile_dir).with_context(|| {
                format!(
                    "failed to create profile directory {}",
                    profile_dir.display()
                )
            })?;
            profile.data_dir = Some(profile_dir.clone());
            BrowserStore::open(profile_dir.join("profile.sqlite3"))
                .with_context(|| format!("failed to open browser store for profile {name}"))?
        };

        let mut controller = Self::new(profile, store);
        controller.restore_or_open_home()?;
        Ok(controller)
    }

    /// Executes one typed UI command and returns the resulting UI snapshot.
    ///
    /// # Errors
    ///
    /// Returns an error when the command references a missing tab or workspace,
    /// or when a storage operation fails.
    #[expect(
        clippy::too_many_lines,
        reason = "central exhaustive dispatcher for all typed browser UI commands"
    )]
    pub fn handle_ui_command(&mut self, command: UiCommand) -> anyhow::Result<UiStateSnapshot> {
        if self.handle_chrome_command(&command)? {
            return Ok(self.snapshot());
        }
        if clears_omnibox_suggestions(&command) {
            self.last_suggestions.clear();
        }
        match command {
            UiCommand::NewTab { url, incognito } => {
                self.open_new_tab(url.as_deref(), incognito)?;
            }
            UiCommand::CloseTab { tab_id } => {
                self.tabs.close_tab(tab_id)?;
                self.favicon_overrides.remove(&tab_id);
            }
            UiCommand::ReopenClosedTab => {
                let _ = self.tabs.reopen_last_closed_tab();
            }
            UiCommand::ActivateTab { tab_id } => {
                self.tabs.activate_tab(tab_id, now_unix_timestamp())?;
            }
            UiCommand::Navigate { input } => {
                let _ = self.navigate_input(&input)?;
            }
            UiCommand::GoBack => {
                if let Some(tab_id) = self.tabs.active_tab_id()
                    && self.tabs.go_back(tab_id)?
                {
                    self.favicon_overrides.remove(&tab_id);
                }
            }
            UiCommand::GoForward => {
                if let Some(tab_id) = self.tabs.active_tab_id()
                    && self.tabs.go_forward(tab_id)?
                {
                    self.favicon_overrides.remove(&tab_id);
                }
            }
            UiCommand::Reload => {
                self.reload_active_tab()?;
            }
            UiCommand::TogglePin { tab_id } => {
                self.tabs.toggle_pin(tab_id)?;
            }
            UiCommand::ToggleMute { tab_id } => {
                self.tabs.toggle_mute(tab_id)?;
            }
            UiCommand::SuspendTab { tab_id } => {
                self.tabs.suspend_tab(tab_id, now_unix_timestamp())?;
            }
            UiCommand::SwitchWorkspace { workspace_id } => {
                self.tabs.switch_workspace(workspace_id)?;
            }
            UiCommand::CreateWorkspace { name, icon, color } => {
                let _ = self.tabs.create_workspace(name, icon, color);
            }
            UiCommand::ToggleTabLayout => {
                self.profile.settings.tab_layout = match self.profile.settings.tab_layout {
                    TabLayout::Horizontal => TabLayout::Vertical,
                    TabLayout::Vertical => TabLayout::Horizontal,
                };
            }
            UiCommand::ToggleShield => {
                self.toggle_shield();
            }
            UiCommand::ToggleBookmark { url, title } => {
                self.toggle_bookmark(&url, &title)?;
            }
            UiCommand::SearchOmnibox { query } => {
                self.last_suggestions = self.omnibox_suggestions(&query);
            }
            UiCommand::AiPrompt { action, prompt } => {
                self.open_panel = SidePanel::Ai;
                tracing::info!(
                    ?action,
                    prompt = prompt.as_deref().unwrap_or_default(),
                    "AI prompt requested"
                );
            }
            UiCommand::OpenPanel { panel } => {
                self.open_panel = panel;
            }
            UiCommand::RunCommandPalette { command_id } => {
                self.run_palette_command(&command_id)?;
            }
            UiCommand::FindInPage { .. }
            | UiCommand::ClearFind
            | UiCommand::SetZoom { .. }
            | UiCommand::ZoomIn
            | UiCommand::ZoomOut
            | UiCommand::ZoomReset
            | UiCommand::ToggleDevTools
            | UiCommand::ToggleBookmarkBar
            | UiCommand::ToggleReaderMode
            | UiCommand::SavePassword { .. }
            | UiCommand::DeletePassword { .. }
            | UiCommand::PrintPage
            | UiCommand::SavePage
            | UiCommand::InstallChromeExtension { .. }
            | UiCommand::InstallChromeWebStore { .. }
            | UiCommand::InstallUserscript { .. }
            | UiCommand::ToggleExtension { .. }
            | UiCommand::RemoveExtension { .. } => {}
        }

        Ok(self.snapshot())
    }

    fn handle_chrome_command(&mut self, command: &UiCommand) -> anyhow::Result<bool> {
        match command {
            UiCommand::FindInPage { query, .. } => {
                self.find_query = if query.trim().is_empty() {
                    None
                } else {
                    Some(query.clone())
                };
            }
            UiCommand::ClearFind => {
                self.find_query = None;
            }
            UiCommand::SetZoom { level } => {
                self.zoom_level = clamp_zoom(*level);
            }
            UiCommand::ZoomIn => {
                self.zoom_level = clamp_zoom(self.zoom_level + ZOOM_STEP);
            }
            UiCommand::ZoomOut => {
                self.zoom_level = clamp_zoom(self.zoom_level - ZOOM_STEP);
            }
            UiCommand::ZoomReset => {
                self.zoom_level = 1.0;
            }
            UiCommand::ToggleDevTools => {
                self.dev_tools_open = !self.dev_tools_open;
            }
            UiCommand::ToggleBookmarkBar => {
                self.show_bookmarks_bar = !self.show_bookmarks_bar;
            }
            UiCommand::ToggleReaderMode => {
                self.reader_mode = !self.reader_mode;
            }
            UiCommand::SavePassword {
                origin,
                username,
                password,
            } => {
                self.save_password(origin, username, password)?;
            }
            UiCommand::DeletePassword { id } => {
                let _ = self
                    .store
                    .delete_password(*id)
                    .context("failed to delete saved password")?;
            }
            UiCommand::PrintPage => {
                tracing::info!("print requested for active page");
            }
            UiCommand::SavePage => {
                tracing::info!("save page requested for active page");
            }
            UiCommand::InstallChromeExtension { dir_path } => {
                let path = std::path::Path::new(dir_path.trim());
                let ids = self
                    .extensions
                    .load_chrome_extension_dir(path)
                    .with_context(|| {
                        format!("failed to load Chrome extension from `{dir_path}`")
                    })?;
                tracing::info!(count = ids.len(), dir = %dir_path, "loaded unpacked Chrome extension");
            }
            UiCommand::InstallChromeWebStore { url_or_id } => {
                self.install_chrome_web_store(url_or_id)?;
            }
            UiCommand::InstallUserscript { source } => {
                let id = self
                    .extensions
                    .install_userscript(source)
                    .context("failed to install userscript")?;
                tracing::info!(%id, "installed userscript");
            }
            UiCommand::ToggleExtension { id, enabled } => {
                let _ = self.extensions.set_enabled(id, *enabled);
            }
            UiCommand::RemoveExtension { id } => {
                let _ = self.extensions.remove(id);
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// Returns the active tab's URL when it is an external `http` or `https` page.
    #[must_use]
    pub fn active_content_url(&self) -> Option<String> {
        let tab = self.tabs.active_tab()?;
        let url = tab.url.trim();
        if url.is_empty() || is_internal_url(url) {
            return None;
        }
        let lower = url.to_ascii_lowercase();
        (lower.starts_with("http://") || lower.starts_with("https://")).then(|| tab.url.clone())
    }

    /// Returns the identifier of the active tab, if any.
    #[must_use]
    pub fn active_tab_id(&self) -> Option<TabId> {
        self.tabs.active_tab_id()
    }

    /// Updates the title of a tab from the live document title.
    ///
    /// Title changes reuse [`TabManager::navigate_tab`] with the tab's current
    /// URL; the duplicate-navigation guard keeps the URL out of back history.
    /// Empty titles are ignored so a transient document state cannot erase a
    /// meaningful title.
    pub fn sync_tab_title(&mut self, tab_id: TabId, title: String) {
        if title.trim().is_empty() {
            return;
        }
        let Some(tab) = self.tabs.tab(tab_id) else {
            return;
        };
        if tab.title == title {
            return;
        }
        let url = tab.url.clone();
        if let Err(error) = self
            .tabs
            .navigate_tab(tab_id, url, title, now_unix_timestamp())
        {
            tracing::warn!(%error, "failed to sync tab title");
        }
    }

    /// Updates a tab's URL after a link navigation inside the content view.
    ///
    /// The previous URL is pushed onto the tab's back history and the visit is
    /// recorded for non-incognito tabs, mirroring Omnibox navigation.
    pub fn sync_tab_url(&mut self, tab_id: TabId, url: String) {
        let Some(tab) = self.tabs.tab(tab_id) else {
            return;
        };
        if tab.url == url {
            return;
        }
        let incognito = tab.incognito;
        let title = page_title(&url, None);
        let history_url = url.clone();
        if let Err(error) = self
            .tabs
            .navigate_tab(tab_id, url, title.clone(), now_unix_timestamp())
        {
            tracing::warn!(%error, "failed to sync tab URL");
            return;
        }
        self.favicon_overrides.remove(&tab_id);
        if !self.profile.is_incognito()
            && !incognito
            && !is_internal_url(&history_url)
            && let Err(error) = self.store.record_visit(&history_url, &title)
        {
            tracing::warn!(%error, "failed to record link navigation history");
        }
    }

    /// Updates a tab's favicon URL reported by its live page document.
    ///
    /// Empty URLs and unknown tab identifiers are ignored. The override is
    /// cleared whenever the tab navigates to a new document.
    #[expect(
        clippy::needless_pass_by_value,
        reason = "favicon URLs arrive owned from webview IPC messages"
    )]
    pub fn sync_tab_favicon(&mut self, tab_id: TabId, favicon_url: String) {
        let Some(tab) = self.tabs.tab(tab_id) else {
            return;
        };
        let trimmed = favicon_url.trim();
        if trimmed.is_empty() {
            return;
        }
        if tab.favicon_url.as_deref() == Some(trimmed) {
            self.favicon_overrides.remove(&tab_id);
        } else {
            self.favicon_overrides.insert(tab_id, trimmed.to_owned());
        }
    }

    /// Records whether a tab is currently producing audio.
    pub fn set_tab_audible(&mut self, tab_id: TabId, audible: bool) {
        if let Err(error) = self.tabs.set_audible(tab_id, audible) {
            tracing::warn!(%error, "failed to update tab audible state");
        }
    }

    /// Opens `url` in a new tab in the active workspace.
    ///
    /// Used for `target="_blank"` links so a page cannot spawn a native
    /// secondary window. The URL is passed through the Shield first.
    ///
    /// # Errors
    ///
    /// Returns an error when the Shield blocks the request or the new tab
    /// cannot be created or navigated.
    #[expect(
        clippy::needless_pass_by_value,
        reason = "target URLs arrive owned from the webview new-window callback"
    )]
    pub fn open_url_in_new_tab(&mut self, url: String) -> anyhow::Result<TabId> {
        let resolved = self.omnibox.resolve(&url);
        let resolved_url = resolved.url().to_string();
        let page_host = self
            .tabs
            .active_tab()
            .and_then(|tab| host_from_url(&tab.url));
        let ShieldDecision::Allow { cleaned_url, .. } =
            self.shield.evaluate(&resolved_url, page_host.as_deref())
        else {
            anyhow::bail!("Rustomium Shield blocked new tab navigation to {resolved_url}");
        };

        let title = page_title(&cleaned_url, resolved.search_query());
        let tab_id = self
            .tabs
            .open_tab(cleaned_url.clone(), None, self.profile.is_incognito())?;
        self.tabs.navigate_tab(
            tab_id,
            cleaned_url.clone(),
            title.clone(),
            now_unix_timestamp(),
        )?;

        let tab_is_incognito = self.tabs.tab(tab_id).is_some_and(|tab| tab.incognito);
        if !self.profile.is_incognito() && !tab_is_incognito && !is_internal_url(&cleaned_url) {
            self.store
                .record_visit(&cleaned_url, &title)
                .context("failed to record new tab browsing history")?;
        }
        Ok(tab_id)
    }

    fn save_password(
        &mut self,
        origin: &str,
        username: &str,
        password: &str,
    ) -> anyhow::Result<()> {
        let incognito_tab = self.tabs.active_tab().is_some_and(|tab| tab.incognito);
        if self.profile.is_incognito() || incognito_tab || origin.trim().is_empty() {
            return Ok(());
        }
        let _ = self
            .store
            .save_password(origin, username, password)
            .context("failed to save password")?;
        Ok(())
    }

    /// Parses a raw IPC command JSON string, executes it, and returns the snapshot JSON.
    ///
    /// # Errors
    ///
    /// Returns an error when the IPC JSON is malformed or the command fails to execute.
    pub fn handle_ipc_json(&mut self, raw_json: &str) -> anyhow::Result<String> {
        let command = parse_command(raw_json).context("failed to parse UI IPC command")?;
        let snapshot = self.handle_ui_command(command)?;
        serialize_snapshot(&snapshot).context("failed to serialize UI state snapshot")
    }

    /// Builds a UI state snapshot from the current live controller state.
    #[must_use]
    pub fn snapshot(&self) -> UiStateSnapshot {
        let active_tab = self.tabs.active_tab();
        let active_tab_id = self.tabs.active_tab_id();
        let active_url = active_tab.map_or_else(String::new, |tab| tab.url.clone());
        let active_title = active_tab.map_or_else(String::new, |tab| tab.title.clone());
        let active_host = host_from_url(&active_url);

        let shield_stats = self.shield.stats();
        let site_blocked = active_host
            .as_deref()
            .map_or(0, |host| self.shield.site_stats(host));
        let shield =
            ShieldSummary::from_stats(self.shield.is_enabled(), site_blocked, shield_stats);

        let (active_tabs, suspended_tabs, estimated_saved_mb) = self.tabs.ram_savings_summary();
        let ram = RamSummary::from_counts(active_tabs, suspended_tabs, estimated_saved_mb);

        let tabs = self
            .tabs
            .tabs_in_workspace(self.tabs.active_workspace_id())
            .into_iter()
            .map(|tab| TabSummary {
                id: tab.id,
                workspace_id: tab.workspace_id,
                title: tab.title.clone(),
                url: tab.url.clone(),
                favicon_url: self
                    .favicon_overrides
                    .get(&tab.id)
                    .or(tab.favicon_url.as_ref())
                    .cloned()
                    .or_else(|| default_favicon_url(&tab.url)),
                pinned: tab.pinned,
                muted: tab.muted,
                audible: tab.audible,
                incognito: tab.incognito,
                suspended: tab.lifecycle.is_suspended(),
                active: active_tab_id == Some(tab.id),
            })
            .collect();

        UiStateSnapshot {
            profile_name: self.profile.name.clone(),
            incognito: self.profile.is_incognito(),
            tab_layout: self.profile.settings.tab_layout,
            theme: self.profile.settings.theme,
            workspaces: self.tabs.workspaces().to_vec(),
            active_workspace_id: self.tabs.active_workspace_id(),
            tabs,
            active_url,
            active_title,
            can_go_back: active_tab.is_some_and(|tab| tab.history.can_go_back()),
            can_go_forward: active_tab.is_some_and(|tab| tab.history.can_go_forward()),
            shield,
            ram,
            open_panel: self.open_panel,
            suggestions: self.last_suggestions.clone(),
            bookmarks: self.store.list_bookmarks(None).unwrap_or_else(|error| {
                tracing::warn!(%error, "failed to load bookmarks for snapshot");
                Vec::new()
            }),
            history: self
                .store
                .recent_history(SNAPSHOT_LIST_LIMIT)
                .unwrap_or_else(|error| {
                    tracing::warn!(%error, "failed to load history for snapshot");
                    Vec::new()
                }),
            downloads: self
                .store
                .list_downloads(SNAPSHOT_LIST_LIMIT)
                .unwrap_or_else(|error| {
                    tracing::warn!(%error, "failed to load downloads for snapshot");
                    Vec::new()
                }),
            zoom_level: self.zoom_level,
            show_bookmarks_bar: self.show_bookmarks_bar,
            reader_mode: self.reader_mode,
            find_query: self.find_query.clone(),
            passwords: self
                .store
                .list_passwords(None)
                .unwrap_or_else(|error| {
                    tracing::warn!(%error, "failed to load passwords for snapshot");
                    Vec::new()
                })
                .into_iter()
                .map(|entry| PasswordSummary {
                    id: entry.id,
                    origin: entry.origin,
                    username: entry.username,
                    updated_at: entry.updated_at,
                })
                .collect(),
            extensions: self.extension_summaries(),
        }
    }

    fn extension_summaries(&self) -> Vec<ExtensionSummary> {
        self.extensions
            .list()
            .into_iter()
            .map(|ext| ExtensionSummary {
                id: ext.id.clone(),
                name: ext.name.clone(),
                version: ext.version.clone(),
                description: ext.description.clone(),
                enabled: ext.enabled,
                matches_count: ext.matches.len(),
            })
            .collect()
    }

    fn install_chrome_web_store(&mut self, url_or_id: &str) -> anyhow::Result<()> {
        let ext_id = parse_chrome_web_store_id(url_or_id)
            .context("invalid Chrome Web Store URL or extension ID")?;
        let crx_url = chrome_web_store_crx_url(&ext_id);

        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .context("failed to initialize tokio runtime for CRX download")?;
        let client = NetClient::new(ShieldEngine::empty())
            .context("failed to initialize network client for CRX download")?;
        let response = rt
            .block_on(client.fetch(&crx_url, None))
            .with_context(|| format!("failed to download CRX3 for extension `{ext_id}`"))?;
        if response.status >= 400 {
            anyhow::bail!(
                "Chrome Web Store returned HTTP {} for extension `{ext_id}`",
                response.status
            );
        }

        let base_dir = self
            .profile
            .data_dir
            .clone()
            .unwrap_or_else(|| std::env::temp_dir().join("rustomium-incognito"));
        let dest_dir = base_dir.join("extensions").join(&ext_id);
        extract_crx_to_dir(&response.body, &dest_dir)
            .with_context(|| format!("failed to extract CRX3 for `{ext_id}`"))?;
        let ids = self
            .extensions
            .load_chrome_extension_dir(&dest_dir)
            .with_context(|| format!("failed to load extracted extension `{ext_id}`"))?;
        tracing::info!(%ext_id, count = ids.len(), "installed Chrome Web Store extension");
        Ok(())
    }

    /// Saves non-incognito open tabs as the profile session when persistence is enabled.
    ///
    /// Incognito profiles never write a session to disk.
    ///
    /// # Errors
    ///
    /// Returns an error when the session cannot be written to the database.
    pub fn save_session_if_persistent(&self) -> anyhow::Result<()> {
        if self.profile.is_incognito() {
            return Ok(());
        }

        let active_tab_id = self.tabs.active_tab_id();
        let mut saved = Vec::new();
        for tab in self.tabs.tabs() {
            if tab.incognito {
                continue;
            }
            let workspace = self
                .tabs
                .workspace(tab.workspace_id)
                .map_or_else(String::new, |workspace| workspace.name.clone());
            saved.push(SavedTab {
                url: tab.url.clone(),
                title: tab.title.clone(),
                workspace,
                pinned: tab.pinned,
                active: active_tab_id == Some(tab.id),
            });
        }
        self.store
            .save_session(&saved)
            .context("failed to save browser session")?;
        Ok(())
    }

    /// Suspends idle background tabs according to `settings.auto_suspend_minutes`.
    ///
    /// Returns the identifiers of tabs suspended by this call. A configured
    /// timeout of zero disables automatic suspension.
    #[must_use]
    pub fn run_idle_suspension(&mut self, now_ts: i64) -> Vec<TabId> {
        let minutes = self.profile.settings.auto_suspend_minutes;
        if minutes == 0 {
            return Vec::new();
        }
        let threshold_secs = i64::try_from(minutes.saturating_mul(60)).unwrap_or(i64::MAX);
        self.tabs.suspend_idle_tabs(now_ts, threshold_secs)
    }

    /// Builds the userscript and custom CSS injection bundle for the active tab.
    ///
    /// Matching styles are emitted once, and matching scripts are included for
    /// every document lifecycle phase in which they are scheduled to run.
    #[must_use]
    pub fn injections_for_active_tab(&self) -> String {
        let Some(url) = self.tabs.active_tab().map(|tab| tab.url.as_str()) else {
            return String::new();
        };
        self.injections_for_url(url)
    }

    pub(crate) fn injections_for_url(&self, url: &str) -> String {
        let mut seen_styles = HashSet::new();
        let mut blocks = Vec::new();
        for run_at in [
            RunAt::DocumentStart,
            RunAt::DocumentEnd,
            RunAt::DocumentIdle,
        ] {
            let injection = self.extensions.injections_for_url(url, run_at);
            for style in injection.styles {
                if !seen_styles.insert(style.id.clone()) {
                    continue;
                }
                if let Some(css) = style.css_source.as_deref() {
                    let css_literal =
                        serde_json::to_string(css).unwrap_or_else(|_| String::from("\"\""));
                    blocks.push(format!(
                        "(function() {{\n  var style = document.createElement('style');\n  style.textContent = {css_literal};\n  (document.head || document.documentElement).appendChild(style);\n}})();"
                    ));
                }
            }
        }

        let mut seen_scripts = HashSet::new();
        for run_at in [
            RunAt::DocumentStart,
            RunAt::DocumentEnd,
            RunAt::DocumentIdle,
        ] {
            let injection = self.extensions.injections_for_url(url, run_at);
            for script in injection.scripts {
                if !seen_scripts.insert(script.id.clone()) {
                    continue;
                }
                blocks.push(format!(
                    "(function() {{\n{}\n}})();",
                    script.js_source.trim()
                ));
            }
        }

        blocks.join("\n")
    }

    fn restore_or_open_home(&mut self) -> anyhow::Result<()> {
        let saved = if self.profile.is_incognito() {
            Vec::new()
        } else {
            self.store
                .load_session()
                .context("failed to load saved browser session")?
        };

        if saved.is_empty() {
            let _ = self.open_home_tab()?;
            return Ok(());
        }

        let now = now_unix_timestamp();
        let mut marked_active = None;
        let mut last_opened = None;
        for saved_tab in saved {
            let workspace_name = if saved_tab.workspace.trim().is_empty() {
                "General"
            } else {
                saved_tab.workspace.as_str()
            };
            let workspace_id = self.workspace_id_by_name_or_create(workspace_name);
            let tab_id = self
                .tabs
                .open_tab(saved_tab.url.clone(), Some(workspace_id), false)?;
            self.tabs
                .navigate_tab(tab_id, saved_tab.url, saved_tab.title, now)?;
            if saved_tab.pinned {
                self.tabs.toggle_pin(tab_id)?;
            }
            if saved_tab.active {
                marked_active = Some(tab_id);
            }
            last_opened = Some(tab_id);
        }

        if let Some(tab_id) = marked_active.or(last_opened) {
            self.tabs.activate_tab(tab_id, now)?;
        }
        Ok(())
    }

    fn workspace_id_by_name_or_create(&mut self, name: &str) -> WorkspaceId {
        if let Some(workspace) = self
            .tabs
            .workspaces()
            .iter()
            .find(|workspace| workspace.name == name)
        {
            return workspace.id;
        }
        self.tabs.create_workspace(name, "globe", "#4F46E5")
    }

    fn open_home_tab(&mut self) -> anyhow::Result<TabId> {
        let home = self.profile.settings.home_url.clone();
        let title = page_title(&home, None);
        let tab_id = self
            .tabs
            .open_tab(home.clone(), None, self.profile.is_incognito())?;
        self.tabs
            .navigate_tab(tab_id, home, title, now_unix_timestamp())?;
        Ok(tab_id)
    }

    fn open_new_tab(&mut self, raw_url: Option<&str>, incognito: bool) -> anyhow::Result<()> {
        let requested = raw_url.map(str::trim).filter(|value| !value.is_empty());
        let (target_url, title) = if let Some(input) = requested {
            let resolved = self.omnibox.resolve(input);
            let resolved_url = resolved.url().to_string();
            let page_host = self
                .tabs
                .active_tab()
                .and_then(|tab| host_from_url(&tab.url));
            match self.shield.evaluate(&resolved_url, page_host.as_deref()) {
                ShieldDecision::Allow { cleaned_url, .. } => {
                    let title = page_title(&cleaned_url, resolved.search_query());
                    (cleaned_url, title)
                }
                ShieldDecision::Block { .. } => {
                    let home = self.profile.settings.home_url.clone();
                    let title = page_title(&home, None);
                    (home, title)
                }
            }
        } else {
            let home = self.profile.settings.home_url.clone();
            let title = page_title(&home, None);
            (home, title)
        };

        let effective_incognito = incognito || self.profile.is_incognito();
        let tab_id = self
            .tabs
            .open_tab(target_url.clone(), None, effective_incognito)?;
        self.tabs
            .navigate_tab(tab_id, target_url, title, now_unix_timestamp())?;
        Ok(())
    }

    fn navigate_input(&mut self, input: &str) -> anyhow::Result<bool> {
        let resolved = self.omnibox.resolve(input);
        let resolved_url = resolved.url().to_string();
        let page_host = self
            .tabs
            .active_tab()
            .and_then(|tab| host_from_url(&tab.url));
        let ShieldDecision::Allow { cleaned_url, .. } =
            self.shield.evaluate(&resolved_url, page_host.as_deref())
        else {
            return Ok(false);
        };

        let title = page_title(&cleaned_url, resolved.search_query());
        let now = now_unix_timestamp();
        let tab_id = if let Some(tab_id) = self.tabs.active_tab_id() {
            tab_id
        } else {
            self.tabs
                .open_tab(cleaned_url.clone(), None, self.profile.is_incognito())?
        };
        self.tabs
            .navigate_tab(tab_id, cleaned_url.clone(), title.clone(), now)?;
        self.favicon_overrides.remove(&tab_id);

        let tab_is_incognito = self.tabs.tab(tab_id).is_some_and(|tab| tab.incognito);
        if !self.profile.is_incognito() && !tab_is_incognito && !is_internal_url(&cleaned_url) {
            self.store
                .record_visit(&cleaned_url, &title)
                .context("failed to record browsing history")?;
        }
        Ok(true)
    }

    fn reload_active_tab(&mut self) -> anyhow::Result<()> {
        let Some(tab_id) = self.tabs.active_tab_id() else {
            return Ok(());
        };
        let Some(tab) = self.tabs.tab(tab_id) else {
            return Ok(());
        };
        let url = tab.url.clone();
        let title = tab.title.clone();
        let tab_is_incognito = tab.incognito;

        let page_host = host_from_url(&url);
        let ShieldDecision::Allow { cleaned_url, .. } =
            self.shield.evaluate(&url, page_host.as_deref())
        else {
            return Ok(());
        };
        self.tabs.navigate_tab(
            tab_id,
            cleaned_url.clone(),
            title.clone(),
            now_unix_timestamp(),
        )?;
        self.favicon_overrides.remove(&tab_id);
        if !self.profile.is_incognito() && !tab_is_incognito && !is_internal_url(&cleaned_url) {
            self.store
                .record_visit(&cleaned_url, &title)
                .context("failed to record reload in browsing history")?;
        }
        Ok(())
    }

    fn toggle_shield(&mut self) {
        let enabled = !self.shield.is_enabled();
        self.shield.set_enabled(enabled);
        self.profile.settings.shield_enabled = enabled;
    }

    fn toggle_bookmark(&mut self, url: &str, title: &str) -> anyhow::Result<()> {
        let existing = self
            .store
            .list_bookmarks(None)
            .context("failed to list bookmarks")?
            .into_iter()
            .find(|bookmark| bookmark.url == url);
        if let Some(bookmark) = existing {
            let _ = self
                .store
                .remove_bookmark(bookmark.id)
                .context("failed to remove bookmark")?;
        } else {
            let title = if title.trim().is_empty() { url } else { title };
            let _ = self
                .store
                .add_bookmark(title, url, "")
                .context("failed to add bookmark")?;
        }
        Ok(())
    }

    fn omnibox_suggestions(&self, query: &str) -> Vec<OmniboxSuggestion> {
        let trimmed = query.trim();
        let needle = trimmed.to_lowercase();
        let mut suggestions = Vec::new();

        for tab in self.tabs.tabs() {
            if needle.is_empty()
                || tab.url.to_lowercase().contains(&needle)
                || tab.title.to_lowercase().contains(&needle)
            {
                let title = if tab.title.is_empty() {
                    page_title(&tab.url, None)
                } else {
                    tab.title.clone()
                };
                suggestions.push(OmniboxSuggestion {
                    title,
                    url: tab.url.clone(),
                    source: SuggestionSource::OpenTab,
                });
            }
        }

        if let Ok(bookmarks) = self.store.search_bookmarks(trimmed, OMNIBOX_SOURCE_LIMIT) {
            suggestions.extend(bookmarks.into_iter().map(|bookmark| OmniboxSuggestion {
                title: bookmark.title,
                url: bookmark.url,
                source: SuggestionSource::Bookmark,
            }));
        }

        if let Ok(history) = self.store.search_history(trimmed, OMNIBOX_SOURCE_LIMIT) {
            suggestions.extend(history.into_iter().map(|entry| OmniboxSuggestion {
                title: entry.title,
                url: entry.url,
                source: SuggestionSource::History,
            }));
        }

        if !trimmed.is_empty() {
            let engine = self.omnibox.search_engine();
            let search_url = engine.search_url(trimmed).to_string();
            suggestions.push(OmniboxSuggestion {
                title: format!("Search {} for \"{trimmed}\"", engine.name()),
                url: search_url,
                source: SuggestionSource::Search,
            });
        }

        suggestions
    }

    fn run_palette_command(&mut self, command_id: &str) -> anyhow::Result<()> {
        let incognito = self.profile.is_incognito();
        let command = match command_id {
            "toggle_shield" => UiCommand::ToggleShield,
            "toggle_tab_layout" => UiCommand::ToggleTabLayout,
            "open_ai" => UiCommand::OpenPanel {
                panel: SidePanel::Ai,
            },
            "open_bookmarks" => UiCommand::OpenPanel {
                panel: SidePanel::Bookmarks,
            },
            "open_history" => UiCommand::OpenPanel {
                panel: SidePanel::History,
            },
            "open_downloads" => UiCommand::OpenPanel {
                panel: SidePanel::Downloads,
            },
            "open_extensions" => UiCommand::OpenPanel {
                panel: SidePanel::Extensions,
            },
            "open_settings" => UiCommand::OpenPanel {
                panel: SidePanel::Settings,
            },
            "new_tab" => UiCommand::NewTab {
                url: None,
                incognito,
            },
            "reopen_closed_tab" => UiCommand::ReopenClosedTab,
            other => {
                tracing::warn!(
                    command_id = other,
                    "ignoring unknown command palette identifier"
                );
                return Ok(());
            }
        };
        let _ = self.handle_ui_command(command)?;
        Ok(())
    }
}

impl CdpBackend for AppController {
    fn browser_version(&self) -> BrowserVersion {
        BrowserVersion::default()
    }

    fn list_targets(&self) -> Vec<TargetInfo> {
        let active_tab_id = self.tabs.active_tab_id();
        self.tabs
            .tabs()
            .iter()
            .map(|tab| {
                let title = if tab.title.is_empty() {
                    page_title(&tab.url, None)
                } else {
                    tab.title.clone()
                };
                TargetInfo {
                    target_id: tab.id.to_string(),
                    target_type: "page".to_owned(),
                    title,
                    url: tab.url.clone(),
                    attached: active_tab_id == Some(tab.id),
                }
            })
            .collect()
    }

    fn navigate(&mut self, url: &str) -> Result<NavigateResult, String> {
        match self.navigate_input(url) {
            Ok(true) => Ok(NavigateResult::default()),
            Ok(false) => Ok(NavigateResult {
                error_text: Some("Blocked by Rustomium Shield".to_owned()),
                ..NavigateResult::default()
            }),
            Err(error) => Err(error.to_string()),
        }
    }

    fn evaluate_js(&mut self, expression: &str) -> Result<EvaluateResult, String> {
        Ok(EvaluateResult::string(expression))
    }

    fn get_document(&self) -> Result<DomNodeSummary, String> {
        let _ = self
            .tabs
            .active_tab()
            .ok_or_else(|| "no active tab document".to_owned())?;
        Ok(DomNodeSummary {
            node_id: 1,
            node_type: 9,
            node_name: "#document".to_owned(),
            local_name: String::new(),
            node_value: String::new(),
            child_node_count: 1,
        })
    }
}

impl CdpBackend for &mut AppController {
    fn browser_version(&self) -> BrowserVersion {
        (**self).browser_version()
    }

    fn list_targets(&self) -> Vec<TargetInfo> {
        (**self).list_targets()
    }

    fn navigate(&mut self, url: &str) -> Result<NavigateResult, String> {
        (**self).navigate(url)
    }

    fn evaluate_js(&mut self, expression: &str) -> Result<EvaluateResult, String> {
        (**self).evaluate_js(expression)
    }

    fn get_document(&self) -> Result<DomNodeSummary, String> {
        (**self).get_document()
    }
}

fn clears_omnibox_suggestions(command: &UiCommand) -> bool {
    matches!(
        command,
        UiCommand::Navigate { .. }
            | UiCommand::ActivateTab { .. }
            | UiCommand::NewTab { .. }
            | UiCommand::CloseTab { .. }
            | UiCommand::GoBack
            | UiCommand::GoForward
            | UiCommand::Reload
            | UiCommand::SwitchWorkspace { .. }
    )
}

fn profile_directory_component(name: &str) -> String {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return "default".to_owned();
    }
    trimmed
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || matches!(character, '-' | '_') {
                character
            } else {
                '_'
            }
        })
        .collect()
}

fn default_favicon_url(raw_url: &str) -> Option<String> {
    let lower = raw_url.trim().to_ascii_lowercase();
    let scheme = if lower.starts_with("https://") {
        "https"
    } else if lower.starts_with("http://") {
        "http"
    } else {
        return None;
    };
    let host = host_from_url(raw_url)?;
    Some(format!("{scheme}://{host}/favicon.ico"))
}

pub(crate) fn host_from_url(raw: &str) -> Option<String> {
    let (_, rest) = raw.split_once("://")?;
    let authority = rest.split(['/', '?', '#']).next()?;
    let authority = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);
    if authority.is_empty() {
        return None;
    }
    if let Some(rest) = authority.strip_prefix('[') {
        return rest
            .split_once(']')
            .map(|(host, _)| host.to_ascii_lowercase());
    }
    let host = authority
        .split_once(':')
        .map_or(authority, |(host, _)| host);
    (!host.is_empty()).then(|| host.to_ascii_lowercase())
}

fn is_internal_url(raw: &str) -> bool {
    let lower = raw.to_ascii_lowercase();
    lower.starts_with("rustomium://") || lower.starts_with("about:")
}

fn clamp_zoom(level: f64) -> f64 {
    if level.is_finite() {
        level.clamp(MIN_ZOOM_LEVEL, MAX_ZOOM_LEVEL)
    } else {
        1.0
    }
}

fn page_title(url: &str, search_query: Option<&str>) -> String {
    if let Some(query) = search_query {
        return query.to_owned();
    }
    if is_internal_url(url) {
        return "New Tab".to_owned();
    }
    host_from_url(url).unwrap_or_else(|| url.to_owned())
}
