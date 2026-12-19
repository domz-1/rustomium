//! Command-line interface definition for the Rustomium application.

use clap::Parser;

/// Rustomium desktop browser GUI and headless CLI.
#[derive(Debug, Clone, PartialEq, Eq, Parser)]
#[command(
    name = "rustomium",
    version,
    about = "Rustomium desktop browser and headless CLI"
)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent CLI mode flags map one-to-one to clap long options"
)]
pub struct Cli {
    /// Initial URL or search query.
    pub url: Option<String>,

    /// Run without opening a GUI window and print a JSON state/navigation summary.
    #[arg(long)]
    pub headless: bool,

    /// Use an ephemeral in-memory incognito profile with no disk persistence.
    #[arg(long)]
    pub incognito: bool,

    /// Name of the persistent browser profile to open.
    #[arg(long, default_value = "default")]
    pub profile: String,

    /// Evaluate a URL against the Rustomium Shield and print JSON decision + stats.
    #[arg(long, value_name = "URL")]
    pub check_shield: Option<String>,

    /// Run a single CDP JSON-RPC request against the live `AppController`.
    #[arg(long, value_name = "JSON")]
    pub cdp_eval: Option<String>,

    /// Print the rendered HTML chrome shell to stdout.
    #[arg(long)]
    pub dump_shell: bool,

    /// Export the active profile's bookmarks as JSON.
    #[arg(long)]
    pub export_bookmarks: bool,
}

#[cfg(test)]
mod tests {
    use clap::Parser;

    use super::Cli;

    #[test]
    fn defaults_parse_without_arguments() {
        let cli = Cli::try_parse_from(["rustomium"]).expect("cli parses");
        assert_eq!(cli.url, None);
        assert!(!cli.headless);
        assert!(!cli.incognito);
        assert_eq!(cli.profile, "default");
        assert_eq!(cli.check_shield, None);
        assert_eq!(cli.cdp_eval, None);
        assert!(!cli.dump_shell);
        assert!(!cli.export_bookmarks);
    }

    #[test]
    fn parses_positional_url_and_all_flags() {
        let cli = Cli::try_parse_from([
            "rustomium",
            "rust-lang.org",
            "--headless",
            "--incognito",
            "--profile",
            "work",
            "--check-shield",
            "https://doubleclick.net/ad.js",
            "--cdp-eval",
            r#"{"id":1,"method":"Browser.getVersion"}"#,
            "--dump-shell",
            "--export-bookmarks",
        ])
        .expect("cli parses");

        assert_eq!(cli.url.as_deref(), Some("rust-lang.org"));
        assert!(cli.headless);
        assert!(cli.incognito);
        assert_eq!(cli.profile, "work");
        assert_eq!(
            cli.check_shield.as_deref(),
            Some("https://doubleclick.net/ad.js")
        );
        assert_eq!(
            cli.cdp_eval.as_deref(),
            Some(r#"{"id":1,"method":"Browser.getVersion"}"#)
        );
        assert!(cli.dump_shell);
        assert!(cli.export_bookmarks);
    }
}
