use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use rustomium_app::AppController;
use rustomium_cdp::CdpDispatcher;
use rustomium_core::{ProfileConfig, TabLayout};
use rustomium_storage::BrowserStore;
use rustomium_tabs::now_unix_timestamp;
use rustomium_ui::{SidePanel, SuggestionSource, UiCommand, UiStateSnapshot, render_shell_html};
use serde_json::Value;

fn fresh_controller() -> AppController {
    let mut profile = ProfileConfig::default_profile();
    "Test".clone_into(&mut profile.name);
    AppController::new(
        profile,
        BrowserStore::open_in_memory().expect("in-memory store opens"),
    )
}

fn fresh_controller_with_home() -> AppController {
    let mut controller = fresh_controller();
    let _ = apply(
        &mut controller,
        UiCommand::NewTab {
            url: None,
            incognito: false,
        },
    );
    controller
}

fn apply(controller: &mut AppController, command: UiCommand) -> UiStateSnapshot {
    controller
        .handle_ui_command(command)
        .expect("UI command succeeds")
}

fn navigate(controller: &mut AppController, input: &str) -> UiStateSnapshot {
    apply(
        controller,
        UiCommand::Navigate {
            input: input.to_owned(),
        },
    )
}

fn unique_label(label: &str) -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let counter = COUNTER.fetch_add(1, Ordering::Relaxed);
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock is after Unix epoch")
        .as_millis();
    format!(
        "rustomium-app-test-{label}-{}-{millis}-{counter}",
        std::process::id()
    )
}

fn temp_db_path(label: &str) -> PathBuf {
    std::env::temp_dir().join(format!("{}.sqlite3", unique_label(label)))
}

fn remove_db_files(path: &Path) {
    let _ = std::fs::remove_file(path);
    let _ = std::fs::remove_file(format!("{}-wal", path.display()));
    let _ = std::fs::remove_file(format!("{}-shm", path.display()));
}

#[test]
fn lifecycle_new_close_and_reopen_tabs() {
    let mut controller = fresh_controller();
    let snap = apply(
        &mut controller,
        UiCommand::NewTab {
            url: None,
            incognito: false,
        },
    );
    assert_eq!(snap.tabs.len(), 1);
    assert_eq!(snap.active_url, "rustomium://newtab");
    assert_eq!(snap.active_title, "New Tab");

    let snap = apply(
        &mut controller,
        UiCommand::NewTab {
            url: Some("example.com".to_owned()),
            incognito: false,
        },
    );
    assert_eq!(snap.tabs.len(), 2);
    assert_eq!(snap.active_url, "https://example.com/");
    let active_id = snap
        .tabs
        .iter()
        .find(|tab| tab.active)
        .expect("one active tab")
        .id;

    let snap = apply(&mut controller, UiCommand::CloseTab { tab_id: active_id });
    assert_eq!(snap.tabs.len(), 1);
    assert_eq!(snap.active_url, "rustomium://newtab");

    let snap = apply(&mut controller, UiCommand::ReopenClosedTab);
    assert_eq!(snap.tabs.len(), 2);
    assert_eq!(snap.active_url, "https://example.com/");
}

#[test]
fn navigate_domain_and_search_inputs() {
    let mut controller = fresh_controller_with_home();

    let snap = navigate(&mut controller, "example.com/docs?q=1");
    assert_eq!(snap.active_url, "https://example.com/docs?q=1");
    assert_eq!(snap.active_title, "example.com");
    assert!(!snap.can_go_forward);

    let snap = navigate(&mut controller, "rust language");
    assert!(
        snap.active_url
            .starts_with("https://www.google.com/search?q=rust%20language"),
        "unexpected search URL: {}",
        snap.active_url
    );
    assert_eq!(snap.active_title, "rust language");
    assert!(snap.can_go_back);
}

#[test]
fn back_forward_and_reload_update_history_navigation() {
    let mut controller = fresh_controller_with_home();
    let _ = navigate(&mut controller, "https://one.example/");
    let snap = navigate(&mut controller, "https://two.example/");
    assert!(snap.can_go_back);

    let snap = apply(&mut controller, UiCommand::GoBack);
    assert_eq!(snap.active_url, "https://one.example/");
    assert!(snap.can_go_back);
    assert!(snap.can_go_forward);

    let snap = apply(&mut controller, UiCommand::GoForward);
    assert_eq!(snap.active_url, "https://two.example/");
    assert!(snap.can_go_back);
    assert!(!snap.can_go_forward);

    let before = controller
        .store
        .recent_history(10)
        .expect("history loads")
        .into_iter()
        .find(|entry| entry.url == "https://two.example/")
        .expect("history entry exists")
        .visit_count;
    let snap = apply(&mut controller, UiCommand::Reload);
    assert_eq!(snap.active_url, "https://two.example/");
    let after = controller
        .store
        .recent_history(10)
        .expect("history loads")
        .into_iter()
        .find(|entry| entry.url == "https://two.example/")
        .expect("history entry exists")
        .visit_count;
    assert_eq!(after, before + 1);
}

#[test]
fn shield_blocks_trackers_and_toggle_disables_it() {
    let mut controller = fresh_controller_with_home();
    let snap = navigate(&mut controller, "https://doubleclick.net/ad.js");
    assert_eq!(snap.active_url, "rustomium://newtab");
    assert_eq!(snap.shield.total_blocked, 1);
    assert_eq!(snap.shield.site_blocked, 1);
    assert!(snap.shield.enabled);

    let snap = apply(&mut controller, UiCommand::ToggleShield);
    assert!(!snap.shield.enabled);
    let snap = navigate(&mut controller, "https://doubleclick.net/ad.js");
    assert_eq!(snap.active_url, "https://doubleclick.net/ad.js");
    assert!(!snap.shield.enabled);
    assert_eq!(snap.shield.total_blocked, 1);
}

#[test]
fn shield_upgrades_https_and_strips_tracking_params() {
    let mut controller = fresh_controller_with_home();
    let snap = navigate(
        &mut controller,
        "http://example.com/article?utm_source=newsletter&keep=1&fbclid=abc",
    );
    assert_eq!(snap.active_url, "https://example.com/article?keep=1");
    assert_eq!(snap.shield.upgraded_https, 1);
    assert_eq!(snap.shield.stripped_params, 2);
    assert_eq!(snap.shield.total_blocked, 0);
}

#[test]
fn history_persists_in_standard_profile_but_not_incognito() {
    let mut standard = fresh_controller_with_home();
    let snap = navigate(&mut standard, "https://history.example/page");
    assert_eq!(snap.history.len(), 1);
    assert_eq!(snap.history[0].url, "https://history.example/page");
    assert_eq!(snap.history[0].title, "history.example");

    let mut incognito = AppController::new(
        ProfileConfig::incognito(),
        BrowserStore::open_in_memory().expect("in-memory store opens"),
    );
    let snap = apply(
        &mut incognito,
        UiCommand::NewTab {
            url: None,
            incognito: false,
        },
    );
    assert!(snap.incognito);
    assert!(snap.tabs[0].incognito);
    let snap = navigate(&mut incognito, "https://secret.example/");
    assert_eq!(snap.active_url, "https://secret.example/");
    assert_eq!(snap.history, Vec::new());
    assert_eq!(
        incognito.store.recent_history(10).expect("history loads"),
        Vec::new()
    );
    incognito
        .save_session_if_persistent()
        .expect("incognito save is a no-op");
    assert_eq!(
        incognito.store.load_session().expect("session loads"),
        Vec::new()
    );
}

#[test]
fn bookmarks_toggle_and_export_json() {
    let mut controller = fresh_controller_with_home();
    let snap = apply(
        &mut controller,
        UiCommand::ToggleBookmark {
            url: "https://rust-lang.org/".to_owned(),
            title: "Rust".to_owned(),
        },
    );
    assert_eq!(snap.bookmarks.len(), 1);
    assert_eq!(snap.bookmarks[0].title, "Rust");
    assert_eq!(snap.bookmarks[0].url, "https://rust-lang.org/");

    let exported = controller
        .store
        .export_bookmarks_json()
        .expect("bookmarks export");
    let parsed: Value = serde_json::from_str(&exported).expect("export is JSON");
    assert_eq!(parsed.as_array().expect("array").len(), 1);
    assert_eq!(parsed[0]["url"], "https://rust-lang.org/");

    let snap = apply(
        &mut controller,
        UiCommand::ToggleBookmark {
            url: "https://rust-lang.org/".to_owned(),
            title: "Rust".to_owned(),
        },
    );
    assert_eq!(snap.bookmarks, Vec::new());
}

#[test]
fn omnibox_suggestions_merge_all_sources() {
    let mut controller = fresh_controller_with_home();
    let _ = navigate(&mut controller, "https://rust-lang.org/");
    let _ = apply(
        &mut controller,
        UiCommand::ToggleBookmark {
            url: "https://rust-lang.org/".to_owned(),
            title: "Rust Language".to_owned(),
        },
    );
    let _ = apply(
        &mut controller,
        UiCommand::NewTab {
            url: Some("https://rust-lang.org/learn".to_owned()),
            incognito: false,
        },
    );
    let snap = apply(
        &mut controller,
        UiCommand::SearchOmnibox {
            query: "rust".to_owned(),
        },
    );

    let has_source = |source: SuggestionSource| {
        snap.suggestions
            .iter()
            .any(|suggestion| suggestion.source == source)
    };
    assert!(has_source(SuggestionSource::OpenTab));
    assert!(has_source(SuggestionSource::Bookmark));
    assert!(has_source(SuggestionSource::History));
    assert!(has_source(SuggestionSource::Search));
    assert!(
        snap.suggestions
            .iter()
            .any(|suggestion| suggestion.url.contains("google.com/search?q=rust"))
    );
}

#[test]
fn workspaces_create_switch_and_keep_tabs_isolated() {
    let mut controller = fresh_controller_with_home();
    let initial_workspace = controller.snapshot().active_workspace_id;

    let snap = apply(
        &mut controller,
        UiCommand::CreateWorkspace {
            name: "Research".to_owned(),
            icon: "flask".to_owned(),
            color: "#22c55e".to_owned(),
        },
    );
    assert_eq!(snap.workspaces.len(), 2);
    assert_eq!(snap.active_workspace_id, initial_workspace);
    let research_id = snap
        .workspaces
        .iter()
        .find(|workspace| workspace.name == "Research")
        .expect("research workspace exists")
        .id;

    let snap = apply(
        &mut controller,
        UiCommand::SwitchWorkspace {
            workspace_id: research_id,
        },
    );
    assert_eq!(snap.active_workspace_id, research_id);
    assert_eq!(snap.tabs, Vec::new());

    let snap = apply(
        &mut controller,
        UiCommand::NewTab {
            url: Some("https://research.example/".to_owned()),
            incognito: false,
        },
    );
    assert_eq!(snap.tabs.len(), 1);
    assert_eq!(snap.tabs[0].workspace_id, research_id);

    let snap = apply(
        &mut controller,
        UiCommand::SwitchWorkspace {
            workspace_id: initial_workspace,
        },
    );
    assert_eq!(snap.active_workspace_id, initial_workspace);
    assert_eq!(snap.tabs.len(), 1);
    assert_eq!(snap.tabs[0].url, "rustomium://newtab");
}

#[test]
fn layout_shield_and_panel_commands_toggle_state() {
    let mut controller = fresh_controller_with_home();
    let snap = apply(&mut controller, UiCommand::ToggleTabLayout);
    assert_eq!(snap.tab_layout, TabLayout::Vertical);
    let snap = apply(&mut controller, UiCommand::ToggleTabLayout);
    assert_eq!(snap.tab_layout, TabLayout::Horizontal);

    let snap = apply(
        &mut controller,
        UiCommand::OpenPanel {
            panel: SidePanel::History,
        },
    );
    assert_eq!(snap.open_panel, SidePanel::History);
    let snap = apply(
        &mut controller,
        UiCommand::AiPrompt {
            action: rustomium_ui::AiAction::Summarize,
            prompt: None,
        },
    );
    assert_eq!(snap.open_panel, SidePanel::Ai);
    let snap = apply(
        &mut controller,
        UiCommand::OpenPanel {
            panel: SidePanel::None,
        },
    );
    assert_eq!(snap.open_panel, SidePanel::None);
}

#[test]
fn command_palette_executes_builtin_actions() {
    let mut controller = fresh_controller_with_home();
    let snap = apply(
        &mut controller,
        UiCommand::RunCommandPalette {
            command_id: "open_bookmarks".to_owned(),
        },
    );
    assert_eq!(snap.open_panel, SidePanel::Bookmarks);

    let snap = apply(
        &mut controller,
        UiCommand::RunCommandPalette {
            command_id: "toggle_shield".to_owned(),
        },
    );
    assert!(!snap.shield.enabled);

    let snap = apply(
        &mut controller,
        UiCommand::RunCommandPalette {
            command_id: "new_tab".to_owned(),
        },
    );
    assert_eq!(snap.tabs.len(), 2);
}

#[test]
fn ram_suspension_auto_suspends_and_activation_resumes() {
    let mut controller = fresh_controller_with_home();
    let _ = apply(
        &mut controller,
        UiCommand::NewTab {
            url: Some("https://second.example/".to_owned()),
            incognito: false,
        },
    );
    let snap = apply(
        &mut controller,
        UiCommand::NewTab {
            url: Some("https://third.example/".to_owned()),
            incognito: false,
        },
    );
    let first_id = snap.tabs[0].id;
    let active_id = snap
        .tabs
        .iter()
        .find(|tab| tab.active)
        .expect("active tab")
        .id;

    let future = now_unix_timestamp() + 16 * 60;
    let suspended = controller.run_idle_suspension(future);
    assert_eq!(suspended.len(), 2);
    assert!(!suspended.contains(&active_id));
    let snap = controller.snapshot();
    assert_eq!(snap.ram.suspended_tabs, 2);
    assert_eq!(snap.ram.estimated_saved_mb, 160);

    let snap = apply(&mut controller, UiCommand::ActivateTab { tab_id: first_id });
    assert_eq!(snap.ram.suspended_tabs, 1);
    assert!(!snap.tabs[0].suspended);

    let snap = apply(&mut controller, UiCommand::SuspendTab { tab_id: first_id });
    assert!(snap.tabs[0].suspended);
    assert_eq!(snap.ram.suspended_tabs, 2);

    let snap = apply(&mut controller, UiCommand::ActivateTab { tab_id: first_id });
    assert!(!snap.tabs[0].suspended);

    let mut profile = ProfileConfig::default_profile();
    profile.settings.auto_suspend_minutes = 0;
    let mut disabled = AppController::new(
        profile,
        BrowserStore::open_in_memory().expect("in-memory store opens"),
    );
    let _ = apply(
        &mut disabled,
        UiCommand::NewTab {
            url: None,
            incognito: false,
        },
    );
    let _ = apply(
        &mut disabled,
        UiCommand::NewTab {
            url: Some("https://background.example/".to_owned()),
            incognito: false,
        },
    );
    assert_eq!(disabled.run_idle_suspension(future), Vec::new());
}

#[test]
fn ipc_json_round_trip_and_shell_rendering() {
    let mut controller = fresh_controller_with_home();
    let raw = controller
        .handle_ipc_json(r#"{"type":"new_tab","url":"https://example.com","incognito":false}"#)
        .expect("IPC command succeeds");
    let snapshot: UiStateSnapshot = serde_json::from_str(&raw).expect("snapshot JSON parses");
    assert_eq!(snapshot.tabs.len(), 2);
    assert_eq!(snapshot.active_url, "https://example.com/");

    let html = render_shell_html(&snapshot).expect("shell renders");
    assert!(html.contains(r#""active_url":"https://example.com/""#));
    assert!(!html.contains(rustomium_ui::STATE_PLACEHOLDER));
    assert!(html.contains("window.__rustomiumRender"));

    let error = controller.handle_ipc_json("{not json");
    assert!(error.is_err());
}

#[test]
fn cdp_dispatcher_drives_live_controller() {
    let mut controller = fresh_controller_with_home();
    let snapshot_before = controller.snapshot();
    let target_id = snapshot_before.tabs[0].id.to_string();

    let mut dispatcher = CdpDispatcher::new(&mut controller);
    let version: Value =
        serde_json::from_str(&dispatcher.handle_json(r#"{"id":1,"method":"Browser.getVersion"}"#))
            .expect("version response JSON");
    assert_eq!(version["id"], 1);
    assert!(version["result"]["protocolVersion"].is_string());

    let targets: Value =
        serde_json::from_str(&dispatcher.handle_json(r#"{"id":2,"method":"Target.getTargets"}"#))
            .expect("targets response JSON");
    assert_eq!(targets["result"]["targetInfos"][0]["targetId"], target_id);

    let nav: Value = serde_json::from_str(&dispatcher.handle_json(
        r#"{"id":3,"method":"Page.navigate","params":{"url":"https://example.com/"}}"#,
    ))
    .expect("navigate response JSON");
    assert!(nav["result"]["frameId"].is_string());

    let document: Value =
        serde_json::from_str(&dispatcher.handle_json(r#"{"id":4,"method":"DOM.getDocument"}"#))
            .expect("document response JSON");
    assert_eq!(document["result"]["root"]["nodeType"], 9);

    let evaluated: Value = serde_json::from_str(
        &dispatcher
            .handle_json(r#"{"id":5,"method":"Runtime.evaluate","params":{"expression":"1 + 1"}}"#),
    )
    .expect("evaluate response JSON");
    assert_eq!(evaluated["result"]["result"]["value"], "1 + 1");

    drop(dispatcher);
    assert_eq!(controller.snapshot().active_url, "https://example.com/");
}

#[test]
fn userscripts_and_css_inject_for_active_tab() {
    let mut controller = fresh_controller_with_home();
    controller
        .extensions
        .install_userscript(
            "// ==UserScript==\n// @name Injection Test\n// @match https://example.com/*\n// @run-at document-start\n// ==/UserScript==\nwindow.__rustomiumInjected = 42;\n",
        )
        .expect("userscript installs");
    controller
        .extensions
        .install_custom_css(
            "Injection Style",
            "https://example.com/*",
            "body { color: rgb(1, 2, 3); }",
        )
        .expect("custom CSS installs");

    let _ = navigate(&mut controller, "https://example.com/page");
    let bundle = controller.injections_for_active_tab();
    assert!(bundle.contains("document.createElement('style')"));
    assert!(bundle.contains("body { color: rgb(1, 2, 3); }"));
    assert!(bundle.contains("window.__rustomiumInjected = 42;"));
    assert_eq!(bundle.matches("createElement('style')").count(), 1);
    assert_eq!(
        bundle.matches("window.__rustomiumInjected = 42;").count(),
        1
    );

    let _ = navigate(&mut controller, "https://other.example/");
    assert_eq!(controller.injections_for_active_tab(), "");
}

#[test]
fn standard_session_save_excludes_incognito_tabs() {
    let path = temp_db_path("session");
    let mut profile = ProfileConfig::default_profile();
    "Persistent".clone_into(&mut profile.name);
    let store = BrowserStore::open(&path).expect("file store opens");
    let mut controller = AppController::new(profile, store);

    let _ = apply(
        &mut controller,
        UiCommand::NewTab {
            url: None,
            incognito: false,
        },
    );
    let snap = apply(
        &mut controller,
        UiCommand::NewTab {
            url: Some("https://persist.example/".to_owned()),
            incognito: false,
        },
    );
    let active_id = snap
        .tabs
        .iter()
        .find(|tab| tab.active)
        .expect("active tab")
        .id;
    let _ = apply(&mut controller, UiCommand::TogglePin { tab_id: active_id });

    controller
        .save_session_if_persistent()
        .expect("session saves");
    let saved = controller.store.load_session().expect("session loads");
    assert_eq!(saved.len(), 2);
    assert_eq!(saved[1].url, "https://persist.example/");
    assert!(saved[1].pinned);
    assert!(saved[1].active);
    assert_eq!(saved[1].workspace, "General");

    let _ = apply(
        &mut controller,
        UiCommand::NewTab {
            url: Some("https://secret.example/".to_owned()),
            incognito: true,
        },
    );
    controller
        .save_session_if_persistent()
        .expect("session saves again");
    let saved = controller.store.load_session().expect("session loads");
    assert_eq!(saved.len(), 2);
    assert!(saved.iter().all(|tab| !tab.url.contains("secret.example")));

    drop(controller);
    remove_db_files(&path);
}

#[test]
fn open_for_profile_restores_standard_session_and_isolates_incognito() {
    let name = unique_label("profile");
    let profile_dir = dirs::data_local_dir()
        .expect("local data directory exists")
        .join("rustomium")
        .join("profiles")
        .join(&name);

    {
        let mut controller =
            AppController::open_for_profile(&name, false).expect("standard profile opens");
        assert_eq!(controller.snapshot().profile_name, name);
        assert_eq!(controller.snapshot().tabs.len(), 1);
        let _ = navigate(&mut controller, "https://restored.example/");
        let _ = apply(
            &mut controller,
            UiCommand::NewTab {
                url: Some("https://second-restored.example/".to_owned()),
                incognito: false,
            },
        );
        controller
            .save_session_if_persistent()
            .expect("session saves");
    }

    {
        let controller =
            AppController::open_for_profile(&name, false).expect("standard profile reopens");
        let snapshot = controller.snapshot();
        assert_eq!(snapshot.tabs.len(), 2);
        assert_eq!(snapshot.active_url, "https://second-restored.example/");
        assert!(
            snapshot
                .tabs
                .iter()
                .any(|tab| tab.url == "https://restored.example/")
        );
    }

    let mut incognito =
        AppController::open_for_profile(&name, true).expect("incognito profile opens");
    let snapshot = incognito.snapshot();
    assert!(snapshot.incognito);
    assert_eq!(snapshot.tabs.len(), 1);
    assert_eq!(snapshot.active_url, "rustomium://newtab");
    let _ = navigate(&mut incognito, "https://incognito-only.example/");
    incognito
        .save_session_if_persistent()
        .expect("incognito save is a no-op");
    assert_eq!(
        incognito.store.load_session().expect("session loads"),
        Vec::new()
    );

    assert!(profile_dir.exists());
    let _ = std::fs::remove_dir_all(&profile_dir);
}

#[test]
fn chrome_parity_commands_update_snapshot_and_content_helpers() {
    let mut controller = fresh_controller_with_home();
    assert_eq!(controller.active_content_url(), None);
    assert_eq!(
        controller.active_tab_id(),
        Some(controller.snapshot().tabs[0].id)
    );

    let snap = navigate(&mut controller, "https://example.com/page");
    assert_eq!(
        controller.active_content_url().as_deref(),
        Some("https://example.com/page")
    );
    assert_eq!(
        controller.active_tab_id(),
        snap.tabs.iter().find(|tab| tab.active).map(|tab| tab.id)
    );

    let snap = apply(
        &mut controller,
        UiCommand::FindInPage {
            query: "rustomium".to_owned(),
            forward: true,
        },
    );
    assert_eq!(snap.find_query.as_deref(), Some("rustomium"));
    let snap = apply(
        &mut controller,
        UiCommand::FindInPage {
            query: "   ".to_owned(),
            forward: false,
        },
    );
    assert_eq!(snap.find_query, None);
    let snap = apply(
        &mut controller,
        UiCommand::FindInPage {
            query: "quarter".to_owned(),
            forward: true,
        },
    );
    assert_eq!(snap.find_query.as_deref(), Some("quarter"));
    let snap = apply(&mut controller, UiCommand::ClearFind);
    assert_eq!(snap.find_query, None);

    assert!((snap.zoom_level - 1.0).abs() < 1e-9);
    let snap = apply(&mut controller, UiCommand::ZoomIn);
    assert!((snap.zoom_level - 1.1).abs() < 1e-9);
    let snap = apply(&mut controller, UiCommand::ZoomOut);
    assert!((snap.zoom_level - 1.0).abs() < 1e-9);
    let snap = apply(&mut controller, UiCommand::ZoomOut);
    assert!((snap.zoom_level - 0.9).abs() < 1e-9);
    let snap = apply(&mut controller, UiCommand::SetZoom { level: 99.0 });
    assert!((snap.zoom_level - 5.0).abs() < 1e-9);
    let snap = apply(&mut controller, UiCommand::ZoomIn);
    assert!((snap.zoom_level - 5.0).abs() < 1e-9);
    let snap = apply(&mut controller, UiCommand::SetZoom { level: 0.01 });
    assert!((snap.zoom_level - 0.25).abs() < 1e-9);
    let snap = apply(&mut controller, UiCommand::ZoomOut);
    assert!((snap.zoom_level - 0.25).abs() < 1e-9);
    let snap = apply(&mut controller, UiCommand::SetZoom { level: f64::NAN });
    assert!((snap.zoom_level - 1.0).abs() < 1e-9);
    let snap = apply(&mut controller, UiCommand::SetZoom { level: 1.5 });
    assert!((snap.zoom_level - 1.5).abs() < 1e-9);
    let snap = apply(&mut controller, UiCommand::ZoomReset);
    assert!((snap.zoom_level - 1.0).abs() < 1e-9);

    assert!(snap.show_bookmarks_bar);
    let snap = apply(&mut controller, UiCommand::ToggleBookmarkBar);
    assert!(!snap.show_bookmarks_bar);
    let snap = apply(&mut controller, UiCommand::ToggleBookmarkBar);
    assert!(snap.show_bookmarks_bar);

    assert!(!snap.reader_mode);
    let snap = apply(&mut controller, UiCommand::ToggleReaderMode);
    assert!(snap.reader_mode);
    let snap = apply(&mut controller, UiCommand::ToggleReaderMode);
    assert!(!snap.reader_mode);

    assert!(!controller.dev_tools_open);
    let snap = apply(&mut controller, UiCommand::ToggleDevTools);
    assert!(controller.dev_tools_open);
    assert_eq!(snap.active_url, "https://example.com/page");
    let _ = apply(&mut controller, UiCommand::ToggleDevTools);
    assert!(!controller.dev_tools_open);

    let snap = apply(&mut controller, UiCommand::PrintPage);
    assert_eq!(snap.active_url, "https://example.com/page");
    let snap = apply(&mut controller, UiCommand::SavePage);
    assert_eq!(snap.active_url, "https://example.com/page");

    let snap = apply(
        &mut controller,
        UiCommand::OpenPanel {
            panel: SidePanel::Passwords,
        },
    );
    assert_eq!(snap.open_panel, SidePanel::Passwords);
}

#[test]
fn password_commands_persist_metadata_without_exposing_plaintext() {
    let mut controller = fresh_controller_with_home();
    let secret = "correct horse battery staple";
    let snap = apply(
        &mut controller,
        UiCommand::SavePassword {
            origin: "https://example.com".to_owned(),
            username: "alice".to_owned(),
            password: secret.to_owned(),
        },
    );
    assert_eq!(snap.passwords.len(), 1);
    let saved = &snap.passwords[0];
    assert_eq!(saved.origin, "https://example.com");
    assert_eq!(saved.username, "alice");
    assert!(saved.id > 0);
    assert!(saved.updated_at > 0);

    let raw = serde_json::to_string(&snap).expect("snapshot serializes");
    assert!(!raw.contains(secret));
    assert!(!raw.contains("password_obfuscated"));
    assert!(!raw.contains("\"password\""));

    let stored = controller
        .store
        .list_passwords(None)
        .expect("passwords load");
    assert_eq!(stored.len(), 1);
    assert_eq!(
        controller
            .store
            .reveal_password(&stored[0])
            .expect("password reveals"),
        secret
    );

    let snap = apply(
        &mut controller,
        UiCommand::SavePassword {
            origin: "https://example.com".to_owned(),
            username: "alice".to_owned(),
            password: "updated-secret".to_owned(),
        },
    );
    assert_eq!(snap.passwords.len(), 1);
    assert!(
        !serde_json::to_string(&snap)
            .expect("snapshot serializes")
            .contains("updated-secret")
    );

    let id = snap.passwords[0].id;
    let snap = apply(&mut controller, UiCommand::DeletePassword { id });
    assert_eq!(snap.passwords, Vec::new());
    let snap = apply(&mut controller, UiCommand::DeletePassword { id });
    assert_eq!(snap.passwords, Vec::new());

    let mut incognito = AppController::new(
        ProfileConfig::incognito(),
        BrowserStore::open_in_memory().expect("in-memory store opens"),
    );
    let _ = apply(
        &mut incognito,
        UiCommand::NewTab {
            url: None,
            incognito: false,
        },
    );
    let snap = apply(
        &mut incognito,
        UiCommand::SavePassword {
            origin: "https://example.com".to_owned(),
            username: "incognito-user".to_owned(),
            password: "never-persist".to_owned(),
        },
    );
    assert_eq!(snap.passwords, Vec::new());
    assert_eq!(
        incognito
            .store
            .list_passwords(None)
            .expect("in-memory passwords load"),
        Vec::new()
    );
}

#[test]
fn navigate_clears_stale_omnibox_suggestions() {
    let mut controller = fresh_controller_with_home();
    let snap = apply(
        &mut controller,
        UiCommand::SearchOmnibox {
            query: "example".to_owned(),
        },
    );
    assert_ne!(snap.suggestions, Vec::new());
    assert_ne!(controller.last_suggestions, Vec::new());

    let snap = navigate(&mut controller, "https://example.com/");
    assert_eq!(snap.suggestions, Vec::new());
    assert_eq!(controller.last_suggestions, Vec::new());
}

#[test]
fn sync_tab_title_updates_snapshot_without_duplicating_history() {
    let mut controller = fresh_controller_with_home();
    let snap = navigate(&mut controller, "https://example.com/page");
    let tab_id = snap
        .tabs
        .iter()
        .find(|tab| tab.active)
        .expect("active tab")
        .id;

    controller.sync_tab_title(tab_id, "Example Page".to_owned());
    let snap = controller.snapshot();
    assert_eq!(snap.active_title, "Example Page");
    assert_eq!(
        snap.tabs
            .iter()
            .find(|tab| tab.id == tab_id)
            .expect("tab exists")
            .title,
        "Example Page"
    );
    assert!(snap.can_go_back);

    let snap = apply(&mut controller, UiCommand::GoBack);
    assert_eq!(snap.active_url, "rustomium://newtab");
}

#[test]
fn sync_tab_url_updates_omnibox_and_records_link_history() {
    let mut controller = fresh_controller_with_home();
    let snap = navigate(&mut controller, "https://one.example/");
    let tab_id = snap
        .tabs
        .iter()
        .find(|tab| tab.active)
        .expect("active tab")
        .id;

    controller.sync_tab_url(tab_id, "https://two.example/link".to_owned());
    let snap = controller.snapshot();
    assert_eq!(snap.active_url, "https://two.example/link");
    assert_eq!(snap.active_title, "two.example");
    assert!(snap.can_go_back);
    assert!(
        controller
            .store
            .recent_history(10)
            .expect("history loads")
            .iter()
            .any(|entry| entry.url == "https://two.example/link")
    );

    let snap = apply(&mut controller, UiCommand::GoBack);
    assert_eq!(snap.active_url, "https://one.example/");
}

#[test]
fn set_tab_audible_reflects_in_snapshot() {
    let mut controller = fresh_controller_with_home();
    let snap = navigate(&mut controller, "https://media.example/");
    let tab_id = snap
        .tabs
        .iter()
        .find(|tab| tab.active)
        .expect("active tab")
        .id;

    controller.set_tab_audible(tab_id, true);
    let snap = controller.snapshot();
    assert!(
        snap.tabs
            .iter()
            .find(|tab| tab.id == tab_id)
            .expect("tab exists")
            .audible
    );

    controller.set_tab_audible(tab_id, false);
    let snap = controller.snapshot();
    assert!(
        !snap
            .tabs
            .iter()
            .find(|tab| tab.id == tab_id)
            .expect("tab exists")
            .audible
    );
}

#[test]
fn favicon_defaults_to_site_icon_and_sync_tab_favicon_updates_snapshot() {
    let mut controller = fresh_controller_with_home();
    let initial = controller.snapshot();
    assert_eq!(initial.tabs[0].favicon_url, None);

    let snap = navigate(&mut controller, "https://example.com/page");
    let tab_id = snap
        .tabs
        .iter()
        .find(|tab| tab.active)
        .expect("active tab")
        .id;
    assert_eq!(
        snap.tabs
            .iter()
            .find(|tab| tab.id == tab_id)
            .expect("tab exists")
            .favicon_url
            .as_deref(),
        Some("https://example.com/favicon.ico")
    );

    controller.sync_tab_favicon(tab_id, "https://example.com/static/icon.png".to_owned());
    let snap = controller.snapshot();
    assert_eq!(
        snap.tabs
            .iter()
            .find(|tab| tab.id == tab_id)
            .expect("tab exists")
            .favicon_url
            .as_deref(),
        Some("https://example.com/static/icon.png")
    );

    controller.sync_tab_favicon(tab_id, "   ".to_owned());
    let snap = controller.snapshot();
    assert_eq!(
        snap.tabs
            .iter()
            .find(|tab| tab.id == tab_id)
            .expect("tab exists")
            .favicon_url
            .as_deref(),
        Some("https://example.com/static/icon.png")
    );

    let snap = navigate(&mut controller, "https://other.example/");
    assert_eq!(
        snap.tabs
            .iter()
            .find(|tab| tab.active)
            .expect("active tab")
            .favicon_url
            .as_deref(),
        Some("https://other.example/favicon.ico")
    );
}

#[test]
fn open_url_in_new_tab_activates_and_records_history() {
    let mut controller = fresh_controller_with_home();
    let tab_id = controller
        .open_url_in_new_tab("https://newtab.example/article".to_owned())
        .expect("new tab opens");

    let snap = controller.snapshot();
    assert_eq!(snap.tabs.len(), 2);
    assert_eq!(snap.active_url, "https://newtab.example/article");
    assert_eq!(snap.active_title, "newtab.example");
    let active = snap.tabs.iter().find(|tab| tab.active).expect("active tab");
    assert_eq!(active.id, tab_id);
    assert!(
        controller
            .store
            .recent_history(10)
            .expect("history loads")
            .iter()
            .any(|entry| entry.url == "https://newtab.example/article")
    );
}
