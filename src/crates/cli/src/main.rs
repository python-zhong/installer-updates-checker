mod actions;
mod cli;
mod display;

use crate::actions::Action;
use crate::cli::{Cli, Command};
use anstream::eprintln;
use clap::Parser;
use colored::Colorize;
use instckr_core::{Runtime, RuntimeError};
use std::sync::atomic::{AtomicBool, Ordering};

pub static CANCELLED: AtomicBool = AtomicBool::new(false);

#[tokio::main]
async fn main() {
    // Set up Ctrl-C handler for graceful shutdown
    tokio::spawn(async {
        tokio::signal::ctrl_c().await.ok();
        CANCELLED.store(true, Ordering::SeqCst);
    });

    let Cli {
        command,
        color,
        data_dir,
    } = Cli::parse();

    // Apply color preference to both colored (ANSI generation) and
    // anstream/colorchoice (output adaptation for old terminals)
    color.apply();

    let runtime = Runtime::new(data_dir);
    // `init` and `validate` skip repo.toml existence check and lock
    if !matches!(command, Command::Init {} | Command::Validate { .. }) {
        if !runtime.repo_file_path().exists() {
            eprintln!(
                "{}: repo.toml not found in '{}'. Run `instckr init` to create one.",
                "error".red().bold(),
                runtime.data_dir().display()
            );
            std::process::exit(1);
        }
        if let Err(e) = runtime.create_data_dir() {
            eprintln!("{}: {}", "error".red().bold(), e);
            std::process::exit(1);
        }
        if let Err(e) = runtime.lock_repo() {
            eprintln!("{}: {}", "error".red().bold(), e);
            std::process::exit(1);
        }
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
            with_check_time,
        } => Box::new(actions::list::List::new(
            format,
            include_id,
            include_name.map(|s| s.trim().to_string()),
            only_outdated,
            with_check_time,
        )),
        Command::Refresh {
            quiet,
            exclude_ids,
            include_ids,
        } => Box::new(actions::refresh::Refresh::new(
            quiet,
            exclude_ids,
            include_ids,
        )),
        Command::Show { id, format } => Box::new(actions::show::Show::new(id, format)),
        Command::Init {} => Box::new(actions::init::Init::new()),
        Command::Repo { command } => Box::new(actions::repo::Repo::new(command)),
        Command::Validate { format } => Box::new(actions::validate::Validate::new(format)),
    };
    if let Err(e) = action.invoke(&runtime).await {
        runtime.unlock_repo();
        if CANCELLED.load(Ordering::SeqCst) {
            // Don't show error on Ctrl-C
            std::process::exit(130);
        }
        // CheckFailed already printed its own summary
        if !matches!(e, RuntimeError::CheckFailed(_)) {
            eprintln!("{}: {}", "error".red().bold(), e);
        }
        std::process::exit(1);
    }
    runtime.unlock_repo();
}
