pub mod actions;
pub mod cli;
pub mod common;
pub mod config;
pub mod database;
pub mod display;
pub mod repo;
pub mod runtime;
pub mod sources;
pub mod version;
use crate::actions::Action;
use crate::cli::{Cli, Command};
use crate::runtime::Runtime;
use clap::Parser;
use colored::Colorize;

#[tokio::main]
async fn main() {
    let Cli {
        command,
        color,
        data_dir,
    } = Cli::parse();
    color.apply();
    let runtime = Runtime::new(data_dir);
    if let Err(e) = runtime.create_data_dir() {
        eprintln!("{}: {}", "error".red().bold(), e);
        std::process::exit(1);
    }
    // All commands except `init` require an existing repo.toml
    if !matches!(command, Command::Init {}) && !runtime.repo_file_path().exists() {
        eprintln!(
            "{}: repo.toml not found in '{}'. Run `instckr init` to create one.",
            "error".red().bold(),
            runtime.data_dir().display()
        );
        std::process::exit(1);
    }
    let action: Box<dyn Action> = match command {
        Command::Check {
            quiet,
            exclude_ids,
            include_ids,
            retry,
        } => Box::new(actions::check::Check::new(
            quiet,
            exclude_ids,
            include_ids,
            retry,
        )),
        Command::List {
            format,
            include_id,
            include_name,
            only_outdated,
        } => Box::new(actions::list::List::new(
            format,
            include_id,
            include_name,
            only_outdated,
        )),
        Command::Refresh {} => Box::new(actions::refresh::Refresh::new()),
        Command::Show { id, format } => Box::new(actions::show::Show::new(id, format)),
        Command::Init {} => Box::new(actions::init::Init::new()),
        Command::Repo { command } => Box::new(actions::repo::Repo::new(command)),
    };
    if let Err(e) = action.invoke(&runtime).await {
        eprintln!("{}: {}", "error".red().bold(), e);
        std::process::exit(1);
    }
}
