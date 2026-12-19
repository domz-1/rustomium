//! Native GTK3 Chrome header bar for the Linux desktop shell.
//!
//! When the user browses an external `http://` or `https://` website, the
//! full-window `shell.html` `WebView` is dropped so no extra `WebKitWebProcess`
//! is kept alive for browser chrome. This module replaces that chrome with two
//! compact native GTK rows packed above the content viewport: a tab strip and a
//! toolbar with navigation keys, an Omnibox, and live Shield / RAM Saver
//! counters. State is refreshed from every [`UiStateSnapshot`] the GUI drives.

use std::{cell::RefCell, rc::Rc};

use anyhow::anyhow;
use gtk::prelude::*;
use rustomium_ui::{UiCommand, UiStateSnapshot};

/// Height of the two-row native Chrome header bar.
const CHROME_BAR_HEIGHT: i32 = 78;

/// Dark-mode stylesheet applied once to the default GTK screen.
const CHROME_CSS: &str = r"
.rustomium-native-chrome {
  background-color: #202124;
  border-bottom: 1px solid #3c4043;
}
.rustomium-native-chrome button {
  background-image: none;
  background-color: transparent;
  border: 1px solid transparent;
  box-shadow: none;
  text-shadow: none;
  color: #e8eaed;
  padding: 2px 8px;
  min-height: 24px;
  min-width: 24px;
  border-radius: 6px;
}
.rustomium-native-chrome button:hover {
  background-color: #3c4043;
}
.rustomium-native-chrome button:disabled {
  color: #5f6368;
}
.chrome-tab-strip {
  background-color: #202124;
  padding: 2px 6px;
}
.chrome-toolbar {
  background-color: #292a2d;
  border-top: 1px solid #3c4043;
  padding: 4px 8px;
}
.chrome-workspace {
  color: #9aa0a6;
  font-size: 12px;
  font-weight: bold;
}
.chrome-tab {
  background-color: #202124;
  border: 1px solid transparent;
  border-radius: 8px;
  padding: 0 2px;
}
.chrome-tab-active {
  background-color: #292a2d;
  border-color: #3c4043;
}
.chrome-tab-suspended {
  opacity: 0.55;
}
.chrome-tab-title-button {
  background-color: transparent;
  border: 0;
  padding: 2px 6px;
  min-height: 22px;
}
.chrome-tab-title {
  color: #e8eaed;
  font-size: 13px;
}
.chrome-tab-close {
  color: #9aa0a6;
  font-size: 13px;
  min-width: 18px;
  min-height: 18px;
  padding: 0;
  border-radius: 9px;
}
.chrome-tab-close:hover {
  background-color: #5f6368;
  color: #ffffff;
}
.chrome-new-tab {
  color: #e8eaed;
  font-size: 16px;
}
.chrome-omnibox {
  background-color: #17171a;
  background-image: none;
  color: #e8eaed;
  border: 1px solid #3c4043;
  border-radius: 999px;
  padding: 4px 12px;
  min-height: 26px;
  caret-color: #e8eaed;
}
.chrome-omnibox:focus {
  border-color: #8ab4f8;
}
.chrome-button {
  color: #e8eaed;
  font-weight: bold;
}
.chrome-button-active {
  background-color: #8ab4f8;
  color: #202124;
}
";

/// User action emitted by the native Chrome bar.
pub(crate) enum ChromeAction {
    /// A typed UI command routed through the controller.
    Command(UiCommand),
    /// Hibernate every background tab immediately and reclaim renderer RAM.
    SuspendBackgroundTabs,
}

type ActionHandler = Rc<dyn Fn(ChromeAction)>;

/// Native GTK3 Chrome header bar (tab strip + toolbar) mounted above content.
pub(crate) struct NativeChromeBar {
    root: gtk::Box,
    _provider: gtk::CssProvider,
    workspace_button: gtk::Button,
    tabs_box: gtk::Box,
    omnibox: gtk::Entry,
    last_url: Rc<RefCell<String>>,
    last_title: Rc<RefCell<String>>,
    back_button: gtk::Button,
    forward_button: gtk::Button,
    bookmark_button: gtk::Button,
    shield_button: gtk::Button,
    ram_button: gtk::Button,
    last_tabs_signature: RefCell<String>,
    handler: ActionHandler,
}

impl NativeChromeBar {
    /// Builds the two-row native Chrome bar and packs it at the top of the
    /// window's GTK container, above the later-packed content `gtk::Fixed`.
    ///
    /// # Errors
    ///
    /// Returns an error when the window has no GTK container or the embedded
    /// stylesheet cannot be parsed by GTK.
    #[expect(
        clippy::too_many_lines,
        reason = "constructs both native chrome rows, CSS, and callbacks in one place"
    )]
    pub(crate) fn new(
        window: &tao::window::Window,
        handler: impl Fn(ChromeAction) + 'static,
    ) -> anyhow::Result<Self> {
        use tao::platform::unix::WindowExtUnix;

        let container = window
            .default_vbox()
            .ok_or_else(|| anyhow!("Rustomium window does not expose a GTK container"))?;
        let handler: ActionHandler = Rc::new(handler);
        let last_url = Rc::new(RefCell::new(String::new()));
        let last_title = Rc::new(RefCell::new(String::new()));

        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root.set_hexpand(true);
        root.set_size_request(-1, CHROME_BAR_HEIGHT);
        root.style_context().add_class("rustomium-native-chrome");

        let provider = gtk::CssProvider::new();
        provider
            .load_from_data(CHROME_CSS.as_bytes())
            .map_err(|error| anyhow!("failed to load native chrome CSS: {error}"))?;
        if let Some(screen) = root.screen().or_else(gtk::gdk::Screen::default) {
            gtk::StyleContext::add_provider_for_screen(
                &screen,
                &provider,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        }

        // Row 1: tab strip with workspace, dynamic tabs, and the new-tab button.
        let tab_strip = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        tab_strip.set_size_request(-1, 36);
        tab_strip.style_context().add_class("chrome-tab-strip");

        let workspace_button = gtk::Button::with_label("General");
        workspace_button.set_relief(gtk::ReliefStyle::None);
        workspace_button.set_focus_on_click(false);
        workspace_button.set_tooltip_text(Some("Active workspace"));
        workspace_button
            .style_context()
            .add_class("chrome-workspace");
        tab_strip.pack_start(&workspace_button, false, false, 0);

        let tabs_box = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        tabs_box.set_hexpand(true);
        tabs_box.style_context().add_class("chrome-tabs");
        tab_strip.pack_start(&tabs_box, true, true, 0);

        let new_tab_button = gtk::Button::with_label("+");
        new_tab_button.set_relief(gtk::ReliefStyle::None);
        new_tab_button.set_focus_on_click(false);
        new_tab_button.set_tooltip_text(Some("New tab"));
        new_tab_button.style_context().add_class("chrome-new-tab");
        {
            let handler = Rc::clone(&handler);
            new_tab_button.connect_clicked(move |_| {
                dispatch_command(
                    &handler,
                    UiCommand::NewTab {
                        url: None,
                        incognito: false,
                    },
                );
            });
        }
        tab_strip.pack_end(&new_tab_button, false, false, 0);
        root.pack_start(&tab_strip, false, false, 0);

        // Row 2: toolbar with navigation, Omnibox, status badges, and actions.
        let toolbar = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        toolbar.set_size_request(-1, 42);
        toolbar.style_context().add_class("chrome-toolbar");

        let back_button = chrome_button("←", "Back", &handler, UiCommand::GoBack);
        let forward_button = chrome_button("→", "Forward", &handler, UiCommand::GoForward);
        let reload_button = chrome_button("↻", "Reload", &handler, UiCommand::Reload);
        let home_button = chrome_button(
            "⌂",
            "Home",
            &handler,
            UiCommand::Navigate {
                input: String::from("rustomium://newtab"),
            },
        );
        toolbar.pack_start(&back_button, false, false, 0);
        toolbar.pack_start(&forward_button, false, false, 0);
        toolbar.pack_start(&reload_button, false, false, 0);
        toolbar.pack_start(&home_button, false, false, 0);

        let omnibox = gtk::Entry::new();
        omnibox.set_hexpand(true);
        omnibox.set_placeholder_text(Some("Search or enter address"));
        omnibox.set_width_chars(30);
        omnibox.set_tooltip_text(Some("Search or enter address"));
        omnibox.style_context().add_class("chrome-omnibox");
        {
            let handler = Rc::clone(&handler);
            omnibox.connect_activate(move |entry| {
                let input = entry.text().trim().to_owned();
                if !input.is_empty() {
                    dispatch_command(&handler, UiCommand::Navigate { input });
                }
            });
        }
        {
            let entry = omnibox.clone();
            let last_url = Rc::clone(&last_url);
            omnibox.connect_focus_out_event(move |_, _| {
                let url = last_url.borrow();
                if entry.text().as_str() != url.as_str() {
                    entry.set_text(url.as_str());
                }
                gtk::glib::Propagation::Proceed
            });
        }
        toolbar.pack_start(&omnibox, true, true, 0);

        let bookmark_button = gtk::Button::with_label("☆");
        bookmark_button.set_relief(gtk::ReliefStyle::None);
        bookmark_button.set_focus_on_click(false);
        bookmark_button.set_tooltip_text(Some("Bookmark this page"));
        bookmark_button.style_context().add_class("chrome-button");
        {
            let handler = Rc::clone(&handler);
            let last_url = Rc::clone(&last_url);
            let last_title = Rc::clone(&last_title);
            bookmark_button.connect_clicked(move |_| {
                let url = last_url.borrow().clone();
                if url.is_empty() {
                    return;
                }
                let title = last_title.borrow().clone();
                dispatch_command(&handler, UiCommand::ToggleBookmark { url, title });
            });
        }
        toolbar.pack_start(&bookmark_button, false, false, 0);

        let shield_button = chrome_button(
            "Shield 0",
            "Toggle privacy shield",
            &handler,
            UiCommand::ToggleShield,
        );
        toolbar.pack_start(&shield_button, false, false, 0);

        let ram_button = gtk::Button::with_label("0 suspended · 0 MB");
        ram_button.set_relief(gtk::ReliefStyle::None);
        ram_button.set_focus_on_click(false);
        ram_button.set_tooltip_text(Some("Hibernate background tabs to reclaim RAM"));
        ram_button.style_context().add_class("chrome-button");
        {
            let handler = Rc::clone(&handler);
            ram_button.connect_clicked(move |_| {
                handler(ChromeAction::SuspendBackgroundTabs);
            });
        }
        toolbar.pack_start(&ram_button, false, false, 0);

        let extensions_button = chrome_button(
            "Extensions",
            "Manage extensions",
            &handler,
            UiCommand::Navigate {
                input: String::from("rustomium://extensions"),
            },
        );
        let settings_button = chrome_button(
            "Settings",
            "Open settings",
            &handler,
            UiCommand::Navigate {
                input: String::from("rustomium://settings"),
            },
        );
        let devtools_button = chrome_button(
            "DevTools",
            "Toggle developer tools",
            &handler,
            UiCommand::ToggleDevTools,
        );
        toolbar.pack_start(&extensions_button, false, false, 0);
        toolbar.pack_start(&settings_button, false, false, 0);
        toolbar.pack_start(&devtools_button, false, false, 0);
        root.pack_start(&toolbar, false, false, 0);

        container.pack_start(&root, false, false, 0);
        root.show_all();

        Ok(Self {
            root,
            _provider: provider,
            workspace_button,
            tabs_box,
            omnibox,
            last_url,
            last_title,
            back_button,
            forward_button,
            bookmark_button,
            shield_button,
            ram_button,
            last_tabs_signature: RefCell::new(String::new()),
            handler,
        })
    }

    /// Refreshes the native tab strip, Omnibox, bookmark star, Shield badge,
    /// and RAM Saver badge from the latest UI state snapshot.
    pub(crate) fn sync_snapshot(&self, snapshot: &UiStateSnapshot) {
        let workspace_name = snapshot
            .workspaces
            .iter()
            .find(|workspace| workspace.id == snapshot.active_workspace_id)
            .map_or("General", |workspace| workspace.name.as_str());
        if self.workspace_button.label().as_deref() != Some(workspace_name) {
            self.workspace_button.set_label(workspace_name);
        }

        self.last_url.borrow_mut().clone_from(&snapshot.active_url);
        self.last_title
            .borrow_mut()
            .clone_from(&snapshot.active_title);

        if !self.omnibox.has_focus() && self.omnibox.text().as_str() != snapshot.active_url {
            self.omnibox.set_text(&snapshot.active_url);
        }

        self.back_button.set_sensitive(snapshot.can_go_back);
        self.forward_button.set_sensitive(snapshot.can_go_forward);

        let bookmarked = !snapshot.active_url.is_empty()
            && snapshot
                .bookmarks
                .iter()
                .any(|bookmark| bookmark.url == snapshot.active_url);
        set_label_if_changed(&self.bookmark_button, if bookmarked { "★" } else { "☆" });
        set_button_active(&self.bookmark_button, bookmarked);

        let shield_label = format!("Shield {}", snapshot.shield.total_blocked);
        set_label_if_changed(&self.shield_button, &shield_label);
        set_button_active(&self.shield_button, snapshot.shield.enabled);

        let ram_label = format!(
            "{} suspended · {} MB",
            snapshot.ram.suspended_tabs, snapshot.ram.estimated_saved_mb
        );
        set_label_if_changed(&self.ram_button, &ram_label);

        self.rebuild_tabs(snapshot);
    }

    /// Honest logical height of the native Chrome bar in pixels.
    #[must_use]
    pub(crate) fn height(&self) -> f64 {
        f64::from(self.root.allocated_height()).max(78.0)
    }

    fn rebuild_tabs(&self, snapshot: &UiStateSnapshot) {
        let signature = tabs_signature(snapshot);
        if *self.last_tabs_signature.borrow() == signature {
            return;
        }
        *self.last_tabs_signature.borrow_mut() = signature;

        for child in self.tabs_box.children() {
            self.tabs_box.remove(&child);
        }

        for tab in &snapshot.tabs {
            let tab_box = gtk::Box::new(gtk::Orientation::Horizontal, 2);
            tab_box.set_size_request(172, -1);
            tab_box.style_context().add_class("chrome-tab");
            if tab.active {
                tab_box.style_context().add_class("chrome-tab-active");
            }
            if tab.suspended {
                tab_box.style_context().add_class("chrome-tab-suspended");
            }
            let tooltip = if tab.url.is_empty() {
                tab.title.as_str()
            } else {
                tab.url.as_str()
            };
            tab_box.set_tooltip_text(Some(tooltip));

            let title = gtk::Label::new(Some(&tab.title));
            title.set_ellipsize(gtk::pango::EllipsizeMode::End);
            title.set_width_chars(16);
            title.set_max_width_chars(16);
            title.set_xalign(0.0);
            title.style_context().add_class("chrome-tab-title");

            let title_button = gtk::Button::new();
            title_button.set_hexpand(true);
            title_button.set_relief(gtk::ReliefStyle::None);
            title_button.set_focus_on_click(false);
            title_button
                .style_context()
                .add_class("chrome-tab-title-button");
            title_button.add(&title);
            {
                let handler = Rc::clone(&self.handler);
                let tab_id = tab.id;
                title_button.connect_clicked(move |_| {
                    dispatch_command(&handler, UiCommand::ActivateTab { tab_id });
                });
            }

            let close_button = gtk::Button::with_label("×");
            close_button.set_relief(gtk::ReliefStyle::None);
            close_button.set_focus_on_click(false);
            close_button.set_tooltip_text(Some("Close tab"));
            close_button.style_context().add_class("chrome-tab-close");
            {
                let handler = Rc::clone(&self.handler);
                let tab_id = tab.id;
                close_button.connect_clicked(move |_| {
                    dispatch_command(&handler, UiCommand::CloseTab { tab_id });
                });
            }

            tab_box.pack_start(&title_button, true, true, 0);
            tab_box.pack_start(&close_button, false, false, 0);
            self.tabs_box.pack_start(&tab_box, false, false, 0);
        }
        self.tabs_box.show_all();
    }
}

fn dispatch_command(handler: &ActionHandler, command: UiCommand) {
    handler(ChromeAction::Command(command));
}

fn chrome_button(
    label: &str,
    tooltip: &str,
    handler: &ActionHandler,
    command: UiCommand,
) -> gtk::Button {
    let button = gtk::Button::with_label(label);
    button.set_relief(gtk::ReliefStyle::None);
    button.set_focus_on_click(false);
    button.set_tooltip_text(Some(tooltip));
    button.style_context().add_class("chrome-button");
    let handler = Rc::clone(handler);
    button.connect_clicked(move |_| {
        dispatch_command(&handler, command.clone());
    });
    button
}

fn set_label_if_changed(button: &gtk::Button, label: &str) {
    if button.label().as_deref() != Some(label) {
        button.set_label(label);
    }
}

fn set_button_active(button: &gtk::Button, active: bool) {
    let context = button.style_context();
    if active {
        context.add_class("chrome-button-active");
    } else {
        context.remove_class("chrome-button-active");
    }
}

fn tabs_signature(snapshot: &UiStateSnapshot) -> String {
    let mut signature = String::new();
    for tab in &snapshot.tabs {
        signature.push_str(&tab.id.to_string());
        signature.push(':');
        signature.push_str(&tab.title);
        signature.push('|');
        signature.push(if tab.active { 'a' } else { '-' });
        signature.push(if tab.suspended { 's' } else { '-' });
        signature.push(if tab.muted { 'm' } else { '-' });
        signature.push(';');
    }
    signature
}
