mod actions;
mod cli;
mod display;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use anstream::eprintln;
use clap::Parser;
use colored::Colorize;
use instckr_core::RuntimeError;
use instckr_core::instance::Instance;

use crate::actions::Action;
use crate::cli::{Cli, Command};

#[tokio::main]
async fn main() {
    // Shared with the Ctrl-C handler and long-running actions, which stop as soon
    // as it is set (the same handle the core `perform_check` API expects).
    let cancelled = Arc::new(AtomicBool::new(false));

    // Set up Ctrl-C handler for graceful shutdown
    let handler_flag = cancelled.clone();
    tokio::spawn(async move {
        tokio::signal::ctrl_c().await.ok();
        handler_flag.store(true, Ordering::SeqCst);
    });

    let Cli {
        command,
        color,
        data_dir,
    } = Cli::parse();

    // Apply color preference to both colored (ANSI generation) and
    // anstream/colorchoice (output adaptation for old terminals)
    color.apply();

    let data_dir = data_dir.unwrap_or_else(|| PathBuf::from("."));

    // `init` is the one command that runs before a repository exists.
    if matches!(command, Command::Init {}) {
        if let Err(error) = actions::init::create(data_dir) {
            report(&error);
            std::process::exit(1);
        }
        return;
    }

    // `validate` only reads `repo.toml`, so it neither locks the repository nor
    // needs its databases. Every other command opens an instance, which holds
    // `repo.lock` until it is dropped.
    let opened = if matches!(command, Command::Validate { .. }) {
        Instance::open_read_only(data_dir)
    } else {
        if !data_dir.join("repo.toml").exists() {
            eprintln!(
                "{}: repo.toml not found in '{}'. Run `instckr init` to create one.",
                "error".red().bold(),
                data_dir.display()
            );
            std::process::exit(1);
        }
        Instance::open(data_dir)
    };
    let instance = match opened {
        Ok(instance) => instance,
        Err(error) => {
            report(&error);
            std::process::exit(1);
        }
    };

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
            Some(cancelled.clone()),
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
        Command::Repo { command } => Box::new(actions::repo::Repo::new(command)),
        Command::Validate { format } => Box::new(actions::validate::Validate::new(format)),
        // Handled above, before an instance could be opened.
        Command::Init {} => unreachable!("init returns before the instance is opened"),
    };
    let result = action.invoke(&instance).await;
    // `process::exit` does not run destructors, so the instance (and with it
    // `repo.lock`) must be dropped explicitly or the lock would outlive this
    // process.
    drop(instance);

    if cancelled.load(Ordering::SeqCst) {
        // Ctrl-C is not a failure: exit like a signal-terminated process and
        // don't print a spurious error. A cancelled check returns `Ok` (the
        // remaining items are "cancelled", not "failed"), so this must be
        // checked before reporting the error of an otherwise failed run.
        std::process::exit(130);
    }
    if let Err(error) = result {
        // CheckFailed already printed its own summary
        if !matches!(error, RuntimeError::CheckFailed(_)) {
            report(&error);
        }
        std::process::exit(1);
    }
}

/// Print a failure the way every command does.
fn report(error: &RuntimeError) {
    eprintln!("{}: {}", "error".red().bold(), error);
}
