//! Thin entry point for the Rustomium desktop and headless CLI application.

use anyhow::Context;
use clap::Parser;
use rustomium_app::{AppController, Cli};
use rustomium_cdp::CdpDispatcher;
use rustomium_ui::{UiCommand, render_shell_html};
use tracing_subscriber::EnvFilter;

fn main() -> anyhow::Result<()> {
    init_tracing();
    let cli = Cli::parse();
    run(&cli)
}

fn init_tracing() {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("warn"));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .try_init();
}

fn run(cli: &Cli) -> anyhow::Result<()> {
    let mut controller = AppController::open_for_profile(&cli.profile, cli.incognito)?;

    if let Some(url) = cli.url.as_deref() {
        let _ = controller.handle_ui_command(UiCommand::Navigate {
            input: url.to_owned(),
        })?;
    }

    let mut produced_explicit_output = false;

    if let Some(url) = cli.check_shield.as_deref() {
        let decision = controller.shield.evaluate(url, None);
        let output = serde_json::json!({
            "decision": decision,
            "stats": controller.shield.stats(),
        });
        println!("{}", serde_json::to_string_pretty(&output)?);
        produced_explicit_output = true;
    }

    if cli.dump_shell {
        let html = render_shell_html(&controller.snapshot())
            .context("failed to render browser shell HTML")?;
        println!("{html}");
        produced_explicit_output = true;
    }

    if cli.export_bookmarks {
        let json = controller
            .store
            .export_bookmarks_json()
            .context("failed to export bookmarks as JSON")?;
        println!("{json}");
        produced_explicit_output = true;
    }

    if let Some(raw_json) = cli.cdp_eval.as_deref() {
        let mut dispatcher = CdpDispatcher::new(&mut controller);
        let response = dispatcher.handle_json(raw_json);
        println!("{response}");
        produced_explicit_output = true;
    }

    #[cfg(feature = "gui")]
    if !cli.headless && !produced_explicit_output {
        rustomium_app::gui::run(controller)?;
        return Ok(());
    }

    let snapshot = controller.snapshot();
    controller.save_session_if_persistent()?;

    if cli.headless && !produced_explicit_output {
        println!("{}", serde_json::to_string_pretty(&snapshot)?);
    } else if !produced_explicit_output {
        #[cfg(not(feature = "gui"))]
        eprintln!(
            "Rustomium was built without the desktop GUI. Rebuild with `--features gui`, or pass `--headless` for CLI output."
        );
    }

    Ok(())
}
