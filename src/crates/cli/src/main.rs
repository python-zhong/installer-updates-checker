mod actions;
mod cli;
mod display;

use crate::actions::Action;
use crate::cli::{Cli, Command};
use anstream::eprintln;
use clap::Parser;
use colored::Colorize;
use instckr_core::{RepoLock, Runtime, RuntimeError};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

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

    let runtime = Runtime::new(data_dir);
    // Held for the whole command; dropping it removes `repo.lock`.
    let mut repo_lock: Option<RepoLock> = None;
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
        match runtime.lock_repo() {
            Ok(lock) => repo_lock = Some(lock),
            Err(e) => {
                eprintln!("{}: {}", "error".red().bold(), e);
                std::process::exit(1);
            }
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
        Command::Init {} => Box::new(actions::init::Init::new()),
        Command::Repo { command } => Box::new(actions::repo::Repo::new(command)),
        Command::Validate { format } => Box::new(actions::validate::Validate::new(format)),
    };
    let result = action.invoke(&runtime).await;
    // `process::exit` does not run destructors, so the lock guard must be
    // dropped explicitly or `repo.lock` would outlive this process.
    drop(repo_lock.take());
    if cancelled.load(Ordering::SeqCst) {
        // Ctrl-C is not a failure: exit like a signal-terminated process and
        // don't print a spurious error. A cancelled check returns `Ok` (the
        // remaining items are "cancelled", not "failed"), so this must be
        // checked before reporting the error of an otherwise failed run.
        std::process::exit(130);
    }
    if let Err(e) = result {
        // CheckFailed already printed its own summary
        if !matches!(e, RuntimeError::CheckFailed(_)) {
            eprintln!("{}: {}", "error".red().bold(), e);
        }
        std::process::exit(1);
    }
}
