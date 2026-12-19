//! Embedded browser chrome shell HTML/CSS/JS assets and safe rendering helpers.

use crate::error::UiError;
use crate::ipc::{UiStateSnapshot, serialize_snapshot};

/// Marker in the shell template replaced with the serialized initial state.
pub const STATE_PLACEHOLDER: &str = "__RUSTOMIUM_INITIAL_STATE_JSON__";

/// Self-contained browser chrome shell with inline CSS and JavaScript.
///
/// The shell makes no external network requests and communicates with Rust
/// through `window.ipc.postMessage` and `window.__rustomiumRender`.
pub const CHROME_SHELL_HTML: &str = include_str!("../assets/shell.html");

/// Escapes serialized `JSON` for safe embedding inside an inline `<script>`.
///
/// Characters that could terminate the script element or break older `JS`
/// parsers are replaced with equivalent `JSON` unicode escapes, so the result
/// remains valid `JSON` while being inert inside `HTML`.
fn escape_json_for_inline_script(json: &str) -> String {
    let mut escaped = String::with_capacity(json.len());
    for character in json.chars() {
        match character {
            '<' => escaped.push_str("\\u003c"),
            '>' => escaped.push_str("\\u003e"),
            '&' => escaped.push_str("\\u0026"),
            '\u{2028}' => escaped.push_str("\\u2028"),
            '\u{2029}' => escaped.push_str("\\u2029"),
            other => escaped.push(other),
        }
    }
    escaped
}

fn inject_state(template: &str, initial_snapshot: &UiStateSnapshot) -> Result<String, UiError> {
    if !template.contains(STATE_PLACEHOLDER) {
        return Err(UiError::MissingPlaceholder(STATE_PLACEHOLDER));
    }
    let json = serialize_snapshot(initial_snapshot)?;
    let safe_json = escape_json_for_inline_script(&json);
    Ok(template.replacen(STATE_PLACEHOLDER, &safe_json, 1))
}

/// Renders the chrome shell `HTML` with the initial snapshot injected as safe `JSON`.
///
/// # Errors
///
/// Returns [`UiError::Serialization`] if the snapshot cannot be serialized or
/// [`UiError::MissingPlaceholder`] if the embedded template is malformed.
pub fn render_shell_html(initial_snapshot: &UiStateSnapshot) -> Result<String, UiError> {
    inject_state(CHROME_SHELL_HTML, initial_snapshot)
}

#[cfg(test)]
mod tests {
    use rustomium_core::{TabId, TabLayout, ThemeMode, WorkspaceId};
    use rustomium_tabs::Workspace;

    use super::{
        CHROME_SHELL_HTML, STATE_PLACEHOLDER, escape_json_for_inline_script, inject_state,
        render_shell_html,
    };
    use crate::error::UiError;
    use crate::ipc::{
        OmniboxSuggestion, PasswordSummary, ShieldSummary, SidePanel, SuggestionSource, TabSummary,
        UiStateSnapshot,
    };

    fn shell_function_slice(name: &str) -> &'static str {
        let marker = format!("  function {name}(");
        let start = CHROME_SHELL_HTML
            .find(&marker)
            .unwrap_or_else(|| panic!("missing shell function: {name}"));
        let rest = &CHROME_SHELL_HTML[start + marker.len()..];
        let end = rest.find("\n  function ").unwrap_or(rest.len());
        &CHROME_SHELL_HTML[start..start + marker.len() + end]
    }

    fn base_snapshot() -> UiStateSnapshot {
        let workspace_id = WorkspaceId::new();
        UiStateSnapshot {
            profile_name: "Work".to_owned(),
            incognito: false,
            tab_layout: TabLayout::Horizontal,
            theme: ThemeMode::Dark,
            workspaces: vec![Workspace {
                id: workspace_id,
                name: "Work".to_owned(),
                icon: "briefcase".to_owned(),
                color: "#7c9cff".to_owned(),
            }],
            active_workspace_id: workspace_id,
            active_url: "https://example.com".to_owned(),
            active_title: "Example".to_owned(),
            shield: ShieldSummary {
                enabled: true,
                total_blocked: 12,
                site_blocked: 2,
                upgraded_https: 1,
                stripped_params: 3,
            },
            suggestions: vec![OmniboxSuggestion {
                title: "Example".to_owned(),
                url: "https://example.com".to_owned(),
                source: SuggestionSource::History,
            }],
            ..UiStateSnapshot::default()
        }
    }

    #[test]
    fn render_shell_html_injects_snapshot_and_removes_placeholder() {
        let snapshot = base_snapshot();
        let html = render_shell_html(&snapshot).expect("shell renders");
        assert!(!html.contains(STATE_PLACEHOLDER));
        assert!(html.contains("window.__RUSTOMIUM_INITIAL_STATE__ = {"));
        assert!(html.contains(r#""profile_name":"Work""#));
        assert!(html.contains(r#""total_blocked":12"#));
        assert!(html.len() > CHROME_SHELL_HTML.len());
    }

    #[test]
    fn injected_state_remains_parseable_json_round_trip() {
        let snapshot = base_snapshot();
        let template =
            format!("<script>window.__RUSTOMIUM_INITIAL_STATE__ = {STATE_PLACEHOLDER};</script>");
        let rendered = inject_state(&template, &snapshot).expect("template renders");
        let prefix = "<script>window.__RUSTOMIUM_INITIAL_STATE__ = ";
        let suffix = ";</script>";
        let start = rendered.find(prefix).expect("prefix present") + prefix.len();
        let end = rendered.rfind(suffix).expect("suffix present");
        let raw_json = &rendered[start..end];
        let decoded: UiStateSnapshot =
            serde_json::from_str(raw_json).expect("injected JSON parses back");
        assert_eq!(decoded, snapshot);
    }

    #[test]
    fn render_shell_html_escapes_script_breaking_payloads() {
        let malicious = "</script><script>alert(1)</script>&\u{2028}\u{2029}<!--";
        let snapshot = UiStateSnapshot {
            active_title: malicious.to_owned(),
            active_url: malicious.to_owned(),
            ..base_snapshot()
        };
        let html = render_shell_html(&snapshot).expect("shell renders");

        assert!(!html.contains("</script><script>alert(1)"));
        assert!(!html.contains('\u{2028}'));
        assert!(!html.contains('\u{2029}'));
        assert!(html.contains(r"\u003c/script\u003e\u003cscript\u003ealert(1)\u003c/script\u003e"));
        assert!(html.contains(r"\u0026"));
        assert!(html.contains(r"\u2028\u2029\u003c!--"));
        assert_eq!(
            html.matches("</script>").count(),
            CHROME_SHELL_HTML.matches("</script>").count()
        );

        let template =
            format!("<script>window.__RUSTOMIUM_INITIAL_STATE__ = {STATE_PLACEHOLDER};</script>");
        let rendered = inject_state(&template, &snapshot).expect("template renders");
        let start = rendered.find("= ").expect("assignment present") + 2;
        let end = rendered.rfind(";</script>").expect("suffix present");
        let decoded: UiStateSnapshot =
            serde_json::from_str(&rendered[start..end]).expect("escaped JSON parses back");
        assert_eq!(decoded.active_title, malicious);
    }

    #[test]
    fn escape_json_for_inline_script_handles_every_sensitive_character() {
        assert_eq!(
            escape_json_for_inline_script(r#"{"a":"<b>&</b>"}"#),
            r#"{"a":"\u003cb\u003e\u0026\u003c/b\u003e"}"#
        );
        let line_sep = format!("a{}", '\u{2028}');
        let paragraph_sep = format!("b{}", '\u{2029}');
        assert_eq!(escape_json_for_inline_script(&line_sep), r"a\u2028");
        assert_eq!(escape_json_for_inline_script(&paragraph_sep), r"b\u2029");
        assert_eq!(escape_json_for_inline_script("plain"), "plain");
    }

    #[test]
    fn missing_placeholder_returns_error() {
        let error = inject_state("<html></html>", &base_snapshot())
            .expect_err("missing placeholder must fail");
        assert!(matches!(error, UiError::MissingPlaceholder(_)));
        assert_eq!(
            error.to_string(),
            format!("shell template is missing placeholder: {STATE_PLACEHOLDER}")
        );
    }

    #[test]
    fn shell_has_zero_external_network_references() {
        for forbidden in [
            "http://",
            "https://",
            "//cdn",
            "cdn.",
            "<link",
            "fetch(",
            "XMLHttpRequest",
            "WebSocket",
            "import(",
            "@import",
            "src=\"",
            "src='",
        ] {
            assert!(
                !CHROME_SHELL_HTML.contains(forbidden),
                "shell must not contain external reference: {forbidden}"
            );
        }
        assert!(CHROME_SHELL_HTML.contains("window.ipc.postMessage(JSON.stringify(command))"));
        assert!(CHROME_SHELL_HTML.contains("window.__rustomiumRender"));
    }

    #[test]
    fn shell_contains_theme_and_layout_variables() {
        assert!(CHROME_SHELL_HTML.contains(":root[data-theme=\"light\"]"));
        assert!(CHROME_SHELL_HTML.contains("prefers-color-scheme: light"));
        assert!(CHROME_SHELL_HTML.contains("--bg:"));
        assert!(CHROME_SHELL_HTML.contains("--text:"));
        assert!(CHROME_SHELL_HTML.contains("--accent:"));
        assert!(CHROME_SHELL_HTML.contains("data-layout=\"horizontal\""));
        assert!(CHROME_SHELL_HTML.contains("tab_layout === 'vertical'"));
        assert!(CHROME_SHELL_HTML.contains("shell.dataset.layout"));
    }

    #[test]
    fn shell_contains_command_palette_and_ctrl_k_shortcut() {
        assert!(CHROME_SHELL_HTML.contains("id=\"palette\""));
        assert!(CHROME_SHELL_HTML.contains("Command palette"));
        assert!(CHROME_SHELL_HTML.contains("key === 'k'"));
        assert!(CHROME_SHELL_HTML.contains("togglePalette"));
        assert!(CHROME_SHELL_HTML.contains("run_command_palette"));
        assert!(CHROME_SHELL_HTML.contains("Open AI sidebar"));
        assert!(CHROME_SHELL_HTML.contains("Toggle Rustomium Shield"));
        assert!(CHROME_SHELL_HTML.contains("Switch to vertical tabs"));
        assert!(CHROME_SHELL_HTML.contains("Switch to horizontal tabs"));
    }

    #[test]
    fn shell_contains_ai_sidebar_actions() {
        assert!(CHROME_SHELL_HTML.contains("id=\"panel-body\""));
        assert!(CHROME_SHELL_HTML.contains("data-panel=\"ai\""));
        assert!(CHROME_SHELL_HTML.contains("Summarize"));
        assert!(CHROME_SHELL_HTML.contains("Key points"));
        assert!(CHROME_SHELL_HTML.contains("Translate"));
        assert!(CHROME_SHELL_HTML.contains("Chat with page"));
        assert!(CHROME_SHELL_HTML.contains("kind: 'summarize'"));
        assert!(CHROME_SHELL_HTML.contains("kind: 'key_points'"));
        assert!(CHROME_SHELL_HTML.contains("kind: 'translate'"));
        assert!(CHROME_SHELL_HTML.contains("kind: 'chat'"));
        assert!(CHROME_SHELL_HTML.contains("ai_prompt"));
    }

    #[test]
    fn shell_contains_shield_and_ram_badges() {
        assert!(CHROME_SHELL_HTML.contains("id=\"shield-badge\""));
        assert!(CHROME_SHELL_HTML.contains("id=\"shield-count\""));
        assert!(CHROME_SHELL_HTML.contains("Rustomium Shield"));
        assert!(CHROME_SHELL_HTML.contains("toggle_shield"));
        assert!(CHROME_SHELL_HTML.contains("id=\"ram-badge\""));
        assert!(CHROME_SHELL_HTML.contains("estimated_saved_mb"));
        assert!(CHROME_SHELL_HTML.contains("suspended"));
        assert!(CHROME_SHELL_HTML.contains("MB"));
    }

    #[test]
    fn shell_contains_navigation_omnibox_and_suggestions() {
        assert!(CHROME_SHELL_HTML.contains("id=\"btn-back\""));
        assert!(CHROME_SHELL_HTML.contains("id=\"btn-forward\""));
        assert!(CHROME_SHELL_HTML.contains("id=\"btn-reload\""));
        assert!(CHROME_SHELL_HTML.contains("go_back"));
        assert!(CHROME_SHELL_HTML.contains("go_forward"));
        assert!(CHROME_SHELL_HTML.contains("id=\"omnibox-form\""));
        assert!(CHROME_SHELL_HTML.contains("id=\"omnibox-suggestions\""));
        assert!(CHROME_SHELL_HTML.contains("search_omnibox"));
        assert!(CHROME_SHELL_HTML.contains("suggestion-source"));
    }

    #[test]
    fn shell_contains_workspace_switcher_and_all_panels() {
        assert!(CHROME_SHELL_HTML.contains("id=\"workspaces-horizontal\""));
        assert!(CHROME_SHELL_HTML.contains("id=\"workspaces-vertical\""));
        assert!(CHROME_SHELL_HTML.contains("switch_workspace"));
        assert!(CHROME_SHELL_HTML.contains("create_workspace"));
        for panel in [
            "bookmarks",
            "history",
            "downloads",
            "extensions",
            "settings",
            "ai",
        ] {
            assert!(
                CHROME_SHELL_HTML.contains(&format!("data-panel=\"{panel}\"")),
                "missing panel toggle for {panel}"
            );
        }
        for command in [
            "new_tab",
            "close_tab",
            "activate_tab",
            "toggle_pin",
            "toggle_mute",
            "suspend_tab",
            "toggle_bookmark",
            "toggle_tab_layout",
            "reopen_closed_tab",
            "open_panel",
        ] {
            assert!(
                CHROME_SHELL_HTML.contains(command),
                "missing IPC command in shell: {command}"
            );
        }
    }

    #[test]
    fn shell_panel_state_and_accessibility_attributes_are_present() {
        assert!(CHROME_SHELL_HTML.contains("role=\"tablist\""));
        assert!(CHROME_SHELL_HTML.contains("role: 'tab'"));
        assert!(CHROME_SHELL_HTML.contains("aria-selected"));
        assert!(CHROME_SHELL_HTML.contains("aria-hidden"));
        assert!(CHROME_SHELL_HTML.contains("aria-pressed"));
        assert!(CHROME_SHELL_HTML.contains("aria-label"));
        assert!(CHROME_SHELL_HTML.contains("focus-visible"));
        assert!(CHROME_SHELL_HTML.contains("prefers-reduced-motion"));
        assert!(CHROME_SHELL_HTML.contains("side-panel"));
        assert!(CHROME_SHELL_HTML.contains("panel-backdrop"));
        assert!(CHROME_SHELL_HTML.contains("open_panel"));
    }

    #[test]
    fn rendered_shell_exposes_render_hook_and_initial_state() {
        let html = render_shell_html(&base_snapshot()).expect("shell renders");
        assert!(html.starts_with("<!doctype html>"));
        assert!(html.contains("<meta charset=\"utf-8\">"));
        assert!(html.contains("window.__rustomiumRender = function (snapshot)"));
        assert!(html.contains("window.__RUSTOMIUM_INITIAL_STATE__ = "));
        assert!(html.contains("hydrateIcons(document)"));
        assert!(html.contains("bindEvents()"));
        assert!(html.trim_end().ends_with("</html>"));
    }

    #[test]
    fn snapshot_fields_reach_the_rendered_shell() {
        let snapshot = UiStateSnapshot {
            tab_layout: TabLayout::Vertical,
            theme: ThemeMode::Light,
            open_panel: SidePanel::Downloads,
            suggestions: vec![OmniboxSuggestion {
                title: "Rust docs".to_owned(),
                url: "https://doc.rust-lang.org".to_owned(),
                source: SuggestionSource::OpenTab,
            }],
            ..base_snapshot()
        };
        let html = render_shell_html(&snapshot).expect("shell renders");
        assert!(html.contains(r#""tab_layout":"vertical""#));
        assert!(html.contains(r#""theme":"light""#));
        assert!(html.contains(r#""open_panel":"downloads""#));
        assert!(html.contains(r#""source":"open_tab""#));
        assert!(html.contains(r#""id":"#));
    }

    #[test]
    fn shell_has_chrome_refresh_material_you_styles() {
        assert!(CHROME_SHELL_HTML.contains("border-radius: 10px 10px 0 0"));
        assert!(CHROME_SHELL_HTML.contains("border-radius: 9999px"));
        assert!(CHROME_SHELL_HTML.contains("--chrome-frame"));
        assert!(CHROME_SHELL_HTML.contains("--chrome-toolbar"));
        assert!(CHROME_SHELL_HTML.contains("--content-bg"));
        assert!(CHROME_SHELL_HTML.contains("--top-chrome-h"));
        assert!(CHROME_SHELL_HTML.contains("tab-close"));
        assert!(CHROME_SHELL_HTML.contains("box-shadow: none"));
        assert!(CHROME_SHELL_HTML.contains("--sidebar-w"));
    }

    #[test]
    fn shell_has_chrome_toolbar_navigation_and_omnibox_tools() {
        for snippet in [
            "id=\"btn-home\"",
            "id=\"omnibox-security\"",
            "data-icon=\"lock\"",
            "id=\"zoom-badge\"",
            "id=\"btn-reader\"",
            "data-icon=\"reader\"",
            "id=\"btn-bookmark\"",
            "data-icon=\"star\"",
            "id=\"profile-pill\"",
            "id=\"profile-avatar\"",
            "title=\"Home (&#8962;)\"",
            "title=\"Go back (&#8592;)\"",
            "title=\"Go forward (&#8594;)\"",
            "title=\"Reload (&#8635;)\"",
        ] {
            assert!(
                CHROME_SHELL_HTML.contains(snippet),
                "missing Chrome toolbar element: {snippet}"
            );
        }
    }

    #[test]
    fn shell_has_three_dot_chrome_menu_with_all_actions() {
        for snippet in [
            "id=\"btn-menu\"",
            "id=\"chrome-menu\"",
            "&#8942;",
            "data-action=\"new_tab\"",
            "data-action=\"new_incognito\"",
            "data-action=\"zoom_in\"",
            "data-action=\"zoom_out\"",
            "data-action=\"zoom_reset\"",
            "data-action=\"open_find\"",
            "data-action=\"print_page\"",
            "data-action=\"save_page\"",
            "data-action=\"toggle_dev_tools\"",
            "data-action=\"toggle_bookmarks_bar\"",
            "data-action=\"toggle_tab_layout\"",
            "data-panel=\"passwords\"",
            "New Tab",
            "New Incognito window",
            "History",
            "Bookmarks",
            "Downloads",
            "Passwords",
            "Reset zoom",
            "Find in Page",
            "Save Page",
            "Developer Tools",
            "Vertical Tabs",
            "Settings",
        ] {
            assert!(
                CHROME_SHELL_HTML.contains(snippet),
                "missing Chrome menu element: {snippet}"
            );
        }
        assert!(CHROME_SHELL_HTML.contains("setChromeMenu"));
        assert!(CHROME_SHELL_HTML.contains("handleMenuAction"));
        assert!(CHROME_SHELL_HTML.contains("toggleChromeMenu"));
    }

    #[test]
    fn shell_has_bookmarks_bar_rendered_as_pills() {
        for snippet in [
            "id=\"bookmarks-bar\"",
            "aria-label=\"Bookmarks bar\"",
            "show_bookmarks_bar",
            "bookmark-pill",
            "bookmark-favicon",
            "renderBookmarksBar",
            "bookmarks-empty",
        ] {
            assert!(
                CHROME_SHELL_HTML.contains(snippet),
                "missing bookmarks bar piece: {snippet}"
            );
        }
    }

    #[test]
    fn shell_has_find_in_page_bar_and_ctrl_f() {
        for snippet in [
            "id=\"find-bar\"",
            "id=\"find-input\"",
            "id=\"find-prev\"",
            "id=\"find-next\"",
            "id=\"find-close\"",
            "aria-label=\"Find in page\"",
            "find_in_page",
            "clear_find",
            "openFindBar",
            "closeFindBar",
            "postFind",
            "key === 'f'",
        ] {
            assert!(
                CHROME_SHELL_HTML.contains(snippet),
                "missing find-in-page piece: {snippet}"
            );
        }
    }

    #[test]
    fn shell_has_chrome_new_tab_page_with_wordmark_search_and_tiles() {
        for snippet in [
            "id: 'new-tab-page'",
            "ntp-wordmark",
            "ntp-logo-text",
            "text: 'Rustomium'",
            "id: 'ntp-search'",
            "id: 'ntp-search-input'",
            "id: 'ntp-shortcuts'",
            "ntp-shortcut",
            "ntp-tile-icon",
            "rustomium://newtab",
            "renderNewTabPage",
            "buildNtpTiles",
            "Quick access shortcuts",
            "isNewTabUrl",
        ] {
            assert!(
                CHROME_SHELL_HTML.contains(snippet),
                "missing new tab page piece: {snippet}"
            );
        }
    }

    #[test]
    fn shell_exposes_layout_metrics_hook_and_css_variables() {
        for snippet in [
            "window.__rustomiumLayoutMetrics",
            "syncLayoutMetrics",
            "topChromeHeight",
            "sidebarWidth",
            "leftSidebarWidth",
            "toolbarHeight",
            "bookmarksBarHeight",
            "horizontalTabsHeight",
            "viewportLeft",
            "viewportTop",
            "viewportWidth",
            "viewportHeight",
            "--top-chrome-h",
            "--sidebar-active-w",
            "--toolbar-h",
            "--bookmarks-h",
            "getBoundingClientRect",
        ] {
            assert!(
                CHROME_SHELL_HTML.contains(snippet),
                "missing layout metrics piece: {snippet}"
            );
        }
    }

    #[test]
    fn shell_has_compact_horizontal_chrome_without_titlebar() {
        for snippet in [
            "--tabstrip-h: 40px",
            "--toolbar-h: 46px",
            "--bookmarks-h: 32px",
            "--top-chrome-h: 86px",
            "class=\"tabbar-row\"",
            "id=\"tabbar-row\"",
            "id=\"workspaces-horizontal\"",
            "id=\"tabs-horizontal\"",
            "id=\"incognito-pill\"",
            ".shell[data-layout=\"vertical\"] .tabbar-row { display: none; }",
        ] {
            assert!(
                CHROME_SHELL_HTML.contains(snippet),
                "missing compact horizontal chrome piece: {snippet}"
            );
        }
        assert!(!CHROME_SHELL_HTML.contains("class=\"titlebar\""));
        assert!(!CHROME_SHELL_HTML.contains("id=\"titlebar\""));
        let tabbar = CHROME_SHELL_HTML
            .find("class=\"tabbar-row\"")
            .expect("tabbar row exists");
        let workspaces = CHROME_SHELL_HTML
            .find("id=\"workspaces-horizontal\"")
            .expect("horizontal workspace row exists");
        let tabs = CHROME_SHELL_HTML
            .find("id=\"tabs-horizontal\"")
            .expect("horizontal tab strip exists");
        assert!(
            tabbar < workspaces && workspaces < tabs,
            "workspace switcher must sit inline to the left of the horizontal tab strip"
        );
    }

    #[test]
    fn shell_has_full_width_dark_theme_background() {
        assert!(CHROME_SHELL_HTML.contains(
            "html, body { width: 100%; height: 100%; margin: 0; overflow: hidden; background: var(--bg-app); }"
        ));
        assert!(CHROME_SHELL_HTML.contains("--bg-app: #202124;"));
        assert!(CHROME_SHELL_HTML.contains("height: 100%;\n    width: 100%;"));
    }

    #[test]
    fn shell_exposes_open_classes_for_all_overlays_and_dropdowns() {
        for snippet in [
            "id=\"palette\"",
            ".palette.open",
            "id=\"workspace-modal\"",
            ".workspace-modal.open",
            "id=\"chrome-menu\"",
            ".chrome-menu.open",
            "id=\"omnibox-suggestions\"",
            ".suggestions.open",
            "id=\"find-bar\"",
            ".find-bar.open",
        ] {
            assert!(
                CHROME_SHELL_HTML.contains(snippet),
                "missing overlay/dropdown hook: {snippet}"
            );
        }
        for snippet in [
            "ui.palette.classList.add('open')",
            "ui.workspaceModal.classList.add('open')",
            "ui.chromeMenu.classList.toggle('open', chromeMenuOpen)",
            "ui.suggestions.classList.toggle('open', show)",
            "ui.findBar.classList.add('open')",
            "!ui.chromeMenu.contains(event.target)",
            "!ui.omniboxForm.contains(event.target)",
        ] {
            assert!(
                CHROME_SHELL_HTML.contains(snippet),
                "missing overlay/dropdown runtime wiring: {snippet}"
            );
        }
    }

    #[test]
    fn shell_layout_metrics_hook_returns_dynamic_bounding_rect_fields() {
        for snippet in [
            "window.__rustomiumLayoutMetrics = function ()",
            "top: metrics.top",
            "left: metrics.left",
            "right: metrics.right",
            "overlayOpen: metrics.overlayOpen",
            "viewportRect.top - shellRect.top",
            "viewportRect.left - shellRect.left",
            "ui.sidePanel.getBoundingClientRect().width",
        ] {
            assert!(
                CHROME_SHELL_HTML.contains(snippet),
                "missing dynamic layout metrics piece: {snippet}"
            );
        }
    }

    #[test]
    fn shell_has_passwords_panel_with_safe_snapshot_fields() {
        for snippet in [
            "data-panel=\"passwords\"",
            "passwords: { title: 'Passwords'",
            "buildPasswordsPanel",
            "type: 'password'",
            "save_password",
            "delete_password",
            "id: 'passwords-list'",
            "entry.origin",
            "entry.username",
            "entry.updated_at",
        ] {
            assert!(
                CHROME_SHELL_HTML.contains(snippet),
                "missing passwords panel piece: {snippet}"
            );
        }
        assert!(!CHROME_SHELL_HTML.contains("entry.password"));
        assert!(!CHROME_SHELL_HTML.contains("passwords[0].password"));
        assert!(
            CHROME_SHELL_HTML.contains("Only origin, username, and update time are shown here.")
        );
    }

    #[test]
    fn shell_supports_zoom_reader_devtools_print_and_save_commands() {
        for snippet in [
            "set_zoom",
            "zoom_in",
            "zoom_out",
            "zoom_reset",
            "toggle_reader_mode",
            "toggle_dev_tools",
            "print_page",
            "save_page",
            "zoom_level",
            "reader_mode",
            "id: 'zoom-range'",
            "zoom-badge",
            "btn-reader",
        ] {
            assert!(
                CHROME_SHELL_HTML.contains(snippet),
                "missing Chrome command wiring: {snippet}"
            );
        }
    }

    #[test]
    fn shell_wires_chrome_keyboard_shortcuts() {
        for snippet in [
            "key === 'f'",
            "key === 'p'",
            "key === 's'",
            "key === 'b'",
            "key === 'f12'",
            "key === '=' || key === '+'",
            "key === '-'",
            "key === '0'",
            "toggle_bookmark_bar",
            "toggle_dev_tools",
        ] {
            assert!(
                CHROME_SHELL_HTML.contains(snippet),
                "missing keyboard shortcut wiring: {snippet}"
            );
        }
    }

    #[test]
    fn rendered_shell_contains_new_snapshot_state() {
        let snapshot = UiStateSnapshot {
            zoom_level: 1.5,
            show_bookmarks_bar: false,
            reader_mode: true,
            find_query: Some("needle".to_owned()),
            passwords: vec![PasswordSummary {
                id: 9,
                origin: "https://example.com".to_owned(),
                username: "alice".to_owned(),
                updated_at: 1_700_000_400,
            }],
            open_panel: SidePanel::Passwords,
            ..base_snapshot()
        };
        let html = render_shell_html(&snapshot).expect("shell renders");
        assert!(html.contains(r#""zoom_level":1.5"#));
        assert!(html.contains(r#""show_bookmarks_bar":false"#));
        assert!(html.contains(r#""reader_mode":true"#));
        assert!(html.contains(r#""find_query":"needle""#));
        assert!(html.contains(r#""open_panel":"passwords""#));
        assert!(html.contains(r#""passwords":[{"id":9,"origin":"#));
        assert!(html.contains(r#""username":"alice""#));
        assert!(!html.contains(r#""password""#));
    }

    #[test]
    fn render_shell_html_escapes_script_breakout_in_new_fields() {
        let malicious = "</script><script>alert(1)</script>";
        let snapshot = UiStateSnapshot {
            find_query: Some(malicious.to_owned()),
            passwords: vec![PasswordSummary {
                id: 1,
                origin: malicious.to_owned(),
                username: malicious.to_owned(),
                updated_at: 1,
            }],
            ..base_snapshot()
        };
        let html = render_shell_html(&snapshot).expect("shell renders");
        assert!(!html.contains("</script><script>alert(1)"));
        assert!(html.contains(r"\u003c/script\u003e"));
        assert_eq!(
            html.matches("</script>").count(),
            CHROME_SHELL_HTML.matches("</script>").count()
        );
        let template =
            format!("<script>window.__RUSTOMIUM_INITIAL_STATE__ = {STATE_PLACEHOLDER};</script>");
        let rendered = inject_state(&template, &snapshot).expect("template renders");
        let start = rendered.find("= ").expect("assignment present") + 2;
        let end = rendered.rfind(";</script>").expect("suffix present");
        let decoded: UiStateSnapshot =
            serde_json::from_str(&rendered[start..end]).expect("escaped JSON parses back");
        assert_eq!(decoded, snapshot);
    }

    #[test]
    fn shell_only_renders_mute_button_for_audible_or_muted_tabs() {
        assert!(CHROME_SHELL_HTML.contains("if (tab.audible || tab.muted) {"));
        assert!(
            CHROME_SHELL_HTML.contains("actions.append(tabAction(tab.muted ? 'mute' : 'volume'")
        );
        assert!(
            !CHROME_SHELL_HTML
                .contains("actions.append(tabAction('mute', tab.muted ? 'Unmute tab' : 'Mute tab'")
        );
        assert!(!CHROME_SHELL_HTML.contains("if (tab.muted) indicators.append(icon('mute', 12))"));
        assert!(
            !CHROME_SHELL_HTML
                .contains("else if (tab.audible) indicators.append(icon('volume', 12))")
        );
        assert!(CHROME_SHELL_HTML.contains("tab-action-hover"));
        assert!(CHROME_SHELL_HTML.contains(".tab:hover .tab-action-hover"));
        assert!(CHROME_SHELL_HTML.contains("tab-action-close"));
    }

    #[test]
    fn shell_guards_suggestions_open_on_active_focus_and_dismisses_overlays() {
        assert!(
            CHROME_SHELL_HTML
                .contains("var inputFocused = document.activeElement === ui.omniboxInput;")
        );
        assert!(CHROME_SHELL_HTML.contains("if (!inputFocused || suggestions.length === 0) {"));
        assert!(CHROME_SHELL_HTML.contains(
            "var show = suggestionsVisible && omniFocused && inputFocused && suggestions.length > 0;"
        ));
        assert!(CHROME_SHELL_HTML.contains("ui.suggestions.classList.remove('open')"));
        assert!(CHROME_SHELL_HTML.contains("function dismissOmniboxOverlays()"));
        assert!(CHROME_SHELL_HTML.contains("ui.omniboxInput.blur()"));
        assert!(CHROME_SHELL_HTML.contains("if (chromeMenuOpen) setChromeMenu(false)"));
        assert!(CHROME_SHELL_HTML.contains("if (paletteOpen) closePalette()"));
        assert!(CHROME_SHELL_HTML.contains("if (workspaceModalOpen) closeWorkspaceModal()"));
        assert!(
            CHROME_SHELL_HTML
                .contains("function chooseSuggestion(suggestion) {\n    dismissOmniboxOverlays();")
        );
        assert!(CHROME_SHELL_HTML.contains("dismissOmniboxOverlays();\n      if (!value) return;"));
    }

    #[test]
    fn shell_renders_tab_favicon_images_with_letter_fallback() {
        for snippet in [
            "function tabFavicon(tab, title)",
            "typeof tab.favicon_url === 'string'",
            "class: 'tab-favicon-img'",
            "alt: ''",
            "onerror: function ()",
            "img.setAttribute('src', faviconUrl)",
            "badge.textContent = glyph",
            "tabFavicon(tab, title)",
            ".tab-favicon-img",
            "width: 16px; height: 16px; border-radius: 3px; object-fit: contain",
        ] {
            assert!(
                CHROME_SHELL_HTML.contains(snippet),
                "missing favicon rendering piece: {snippet}"
            );
        }
        let strip = shell_function_slice("renderTabstrip");
        assert!(strip.contains("tabFavicon(tab, title)"));
    }

    #[test]
    fn shell_syncs_overlay_state_for_modal_guarantee_bar() {
        for snippet in [
            "function syncOverlayState()",
            "document.querySelector('#palette.open')",
            "document.querySelector('#workspace-modal.open')",
            "document.querySelector('#chrome-menu.open')",
            "document.querySelector('#omnibox-suggestions.open')",
            "type: 'run_command_palette'",
            "notify('modal', modalOpen, '__rustomium_modal_open', '__rustomium_modal_close')",
            "notify('menu', menuOpen, '__rustomium_menu_open', '__rustomium_menu_close')",
            "'__rustomium_suggestions_open'",
            "'__rustomium_suggestions_close'",
        ] {
            assert!(
                CHROME_SHELL_HTML.contains(snippet),
                "missing overlay sync piece: {snippet}"
            );
        }
        assert!(
            shell_function_slice("syncOverlayState")
                .contains("window.ipc.postMessage(JSON.stringify(command))")
        );
        for function in [
            "renderSuggestions",
            "dismissOmniboxOverlays",
            "openPalette",
            "closePalette",
            "setChromeMenu",
            "openWorkspaceModal",
            "closeWorkspaceModal",
        ] {
            assert!(
                shell_function_slice(function).contains("syncOverlayState();"),
                "{function} must call syncOverlayState()"
            );
        }
    }

    #[test]
    fn shell_never_draws_placeholder_card_over_external_pages() {
        assert!(!CHROME_SHELL_HTML.contains("page-card"));
        assert!(CHROME_SHELL_HTML.contains("function isExternalUrl(url)"));
        assert!(CHROME_SHELL_HTML.contains("return value === 'rustomium://newtab';"));
        assert!(CHROME_SHELL_HTML.contains(".viewport.is-external { background: transparent; }"));
        let viewport = shell_function_slice("renderViewport");
        assert!(viewport.contains("if (isNewTabUrl(url)) {"));
        assert!(viewport.contains("renderNewTabPage();"));
        assert!(viewport.contains("ui.viewport.replaceChildren();"));
        assert!(
            viewport.contains("ui.viewport.classList.toggle('is-external', isExternalUrl(url));")
        );
    }

    #[test]
    fn shell_chrome_menu_docks_as_right_drawer() {
        for snippet in [
            "position: fixed; right: 0; top: var(--top-chrome-h); width: 280px; bottom: 0;",
            ".chrome-menu.open { display: block; }",
        ] {
            assert!(
                CHROME_SHELL_HTML.contains(snippet),
                "missing docked chrome menu style: {snippet}"
            );
        }
    }

    #[test]
    fn shell_zoom_controls_reset_from_omnibox_pill_and_keyboard() {
        for snippet in [
            "key === '=' || key === '+'",
            "key === '-'",
            "key === '0'",
            "post({ type: 'zoom_reset' })",
            "post({ type: 'zoom_in' })",
            "post({ type: 'zoom_out' })",
            "type: 'set_zoom'",
        ] {
            assert!(
                CHROME_SHELL_HTML.contains(snippet),
                "missing zoom control wiring: {snippet}"
            );
        }
        let badge_start = CHROME_SHELL_HTML
            .find("ui.zoomBadge.addEventListener('click'")
            .expect("zoom badge click handler exists");
        let badge_rest = &CHROME_SHELL_HTML[badge_start..];
        let badge_end = badge_rest
            .find("ui.btnReader")
            .expect("reader button follows zoom badge handler");
        let badge_handler = &badge_rest[..badge_end];
        assert!(badge_handler.contains("post({ type: 'zoom_reset' })"));
        assert!(!badge_handler.contains("toggleChromeMenu"));
        let settings = shell_function_slice("buildSettingsPanel");
        assert!(settings.contains("id: 'zoom-range'"));
        assert!(settings.contains("post({ type: 'set_zoom', level: level })"));
        let menu = shell_function_slice("handleMenuAction");
        assert!(menu.contains("action === 'zoom_in'"));
        assert!(menu.contains("action === 'zoom_out'"));
        assert!(menu.contains("action === 'zoom_reset'"));
    }

    #[test]
    fn rendered_shell_injects_tab_favicon_url() {
        let snapshot = UiStateSnapshot {
            tabs: vec![TabSummary {
                id: TabId::new(),
                workspace_id: WorkspaceId::new(),
                title: "Example".to_owned(),
                url: "https://example.com".to_owned(),
                favicon_url: Some("https://example.com/favicon.ico".to_owned()),
                pinned: false,
                muted: false,
                audible: false,
                incognito: false,
                suspended: false,
                active: true,
            }],
            ..base_snapshot()
        };
        let html = render_shell_html(&snapshot).expect("shell renders");
        assert!(html.contains(r#""favicon_url":"https://example.com/favicon.ico""#));
    }
}
