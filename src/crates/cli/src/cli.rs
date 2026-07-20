use std::path::PathBuf;

use clap::{Parser, Subcommand, ValueEnum};

/// Pre-built clap styling using clap_cargo theme.
pub const CLAP_STYLING: clap::builder::styling::Styles = clap::builder::styling::Styles::styled()
    .header(clap_cargo::style::HEADER)
    .usage(clap_cargo::style::USAGE)
    .literal(clap_cargo::style::LITERAL)
    .placeholder(clap_cargo::style::PLACEHOLDER)
    .error(clap_cargo::style::ERROR)
    .valid(clap_cargo::style::VALID)
    .invalid(clap_cargo::style::INVALID);

/// Top-level command-line interface.
#[derive(Debug, Parser)]
#[command(name = "Installer Updates Checker")]
#[command(version = env!("INSTCKR_VERSION"))]
#[command(about = "Installer Updates Checker")]
#[command(styles = CLAP_STYLING)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
    /// control color settings
    #[arg(long, value_enum, default_value_t = ColorMode::Auto)]
    pub color: ColorMode,
    /// override the path of data dir
    #[arg(long)]
    pub data_dir: Option<PathBuf>,
}

/// Available subcommands.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// list configured softwares
    List {
        /// show information with a different format
        #[arg(long, value_enum, default_value_t = ListFormat::Table)]
        format: ListFormat,

        /// filter softwares using ids
        #[arg(long, group = "include")]
        include_id: Option<String>,

        /// filter softwares using names
        #[arg(long, group = "include")]
        include_name: Option<String>,

        /// only show outdated softwares
        #[arg(short = 'o', long)]
        only_outdated: bool,

        /// include last check time in the output
        #[arg(long)]
        with_check_time: bool,
    },

    /// show a specified software info located by id
    Show {
        /// the id of the software
        id: String,

        /// show information with a different format
        #[arg(long, value_enum, default_value_t = ShowFormat::Text)]
        format: ShowFormat,
    },

    /// perform a check with given options
    Check {
        /// keep quiet except for errors and warnings
        #[arg(short, long, default_value_t = false)]
        quiet: bool,

        /// excluded items (comma-separated). Use `id:channel` to exclude a specific channel.
        /// Channel can list multiple values separated by `:` (e.g. `vim.vim:stable:beta`).
        /// Plain ids match all channels of that software. Takes priority over --include-ids.
        #[arg(long)]
        exclude_ids: Option<String>,

        /// only check these items (comma-separated). Use `id:channel` to select a specific channel.
        /// Channel can list multiple values separated by `:` (e.g. `vim.vim:stable:beta`).
        /// Plain ids select all channels of that software.
        #[arg(long)]
        include_ids: Option<String>,

        /// retry if any item failed
        #[arg(long, default_value_t = 3)]
        retry: u32,
    },

    /// refresh `local.db` from `current.db`
    Refresh {
        /// keep quiet except for errors and warnings
        #[arg(short, long, default_value_t = false)]
        quiet: bool,

        /// excluded items (comma-separated). Use `id:channel` to exclude a specific channel.
        /// Channel can list multiple values separated by `:` (e.g. `vim.vim:stable:beta`).
        /// Plain ids match all channels of that software. Takes priority over --include-ids.
        #[arg(long)]
        exclude_ids: Option<String>,

        /// only refresh these items (comma-separated). Use `id:channel` to select a specific channel.
        /// Channel can list multiple values separated by `:` (e.g. `vim.vim:stable:beta`).
        /// Plain ids select all channels of that software.
        #[arg(long)]
        include_ids: Option<String>,
    },

    /// initialize a repo.toml at the instance directory
    Init {},

    /// manage the repo.toml configuration file
    Repo {
        #[command(subcommand)]
        command: crate::actions::repo::RepoCommand,
    },

    /// validate the repo.toml configuration file
    Validate {
        /// show information with a different format
        #[arg(long, value_enum, default_value_t = ValidateFormat::Text)]
        format: ValidateFormat,
    },
}

/// Controls color output in the terminal.
#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, ValueEnum)]
pub enum ColorMode {
    Auto,
    Always,
    Never,
}

/// Output format for the `list` subcommand.
#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, ValueEnum)]
#[allow(clippy::upper_case_acronyms)]
pub enum ListFormat {
    Table,
    JSON,
}

/// Output format for the `show` subcommand.
#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, ValueEnum)]
#[allow(clippy::upper_case_acronyms)]
pub enum ShowFormat {
    Text,
    JSON,
}

/// Output format for the `validate` subcommand.
#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, ValueEnum)]
#[allow(clippy::upper_case_acronyms)]
pub enum ValidateFormat {
    Text,
    JSON,
}

impl ColorMode {
    /// Apply this color mode to all terminal color systems.
    ///
    /// Configures both `colored` (string-level ANSI generation) and
    /// `colorchoice` (anstream's output-level AutoStream detection).
    pub fn apply(&self) {
        match self {
            Self::Always => {
                colored::control::set_override(true);
                anstream::ColorChoice::Always.write_global();
            }
            Self::Never => {
                colored::control::set_override(false);
                anstream::ColorChoice::Never.write_global();
            }
            Self::Auto => {
                // colored always generates ANSI — anstream handles the output adaptation.
                // When anstream sees Always (terminal supports color), it automatically
                // tries ENABLE_VIRTUAL_TERMINAL_PROCESSING on Windows; if that fails, it
                // falls back to WinCon API or strips codes entirely.
                colored::control::set_override(true);
                anstream::ColorChoice::Auto.write_global();
            }
        }
    }
}
