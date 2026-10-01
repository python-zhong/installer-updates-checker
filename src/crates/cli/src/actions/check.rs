use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use anstream::{eprintln, println};
use async_trait::async_trait;
use colored::Colorize;
use tokio::sync::mpsc;

use crate::actions::Action;
use crate::actions::filters;
use instckr_core::{
    CheckEvent, CheckFilters, CheckItem, CheckOptions, CheckSummary, Runtime, RuntimeError,
};

/// The "check" subcommand: queries all configured sources and stores results in `current.db`.
///
/// The pipeline itself lives in `instckr_core::perform_check`; this type only
/// turns its option struct into CLI flags and renders the events it emits. The
/// CLI used to carry a second, divergent copy of the pipeline, which is how the
/// version-type gate once went missing from `instckr check`.
pub struct Check {
    quiet: bool,
    exclude_ids: Option<String>,
    include_ids: Option<String>,
    retry: u32,
    /// Set by the Ctrl-C handler; `None` disables cancellation, which is what
    /// unit tests want.
    cancel: Option<Arc<AtomicBool>>,
}

impl Check {
    pub fn new(
        quiet: bool,
        exclude_ids: Option<String>,
        include_ids: Option<String>,
        retry: u32,
        cancel: Option<Arc<AtomicBool>>,
    ) -> Self {
        Self {
            quiet,
            exclude_ids,
            include_ids,
            retry,
            cancel,
        }
    }

    /// Whether the user pressed Ctrl-C.
    fn is_cancelled(&self) -> bool {
        self.cancel
            .as_ref()
            .is_some_and(|cancel| cancel.load(Ordering::Relaxed))
    }
}

/// Render one progress event.
///
/// Failures are always reported: `--quiet` means "no progress", not "no
/// errors".
fn print_event(event: &CheckEvent, quiet: bool) {
    match event {
        CheckEvent::WingetFetching { .. } => {
            if !quiet {
                println!("{} WinGet index ...", "Fetching".green().bold());
            }
        }
        CheckEvent::Begin { .. } | CheckEvent::Started { .. } => {}
        CheckEvent::Succeeded {
            item,
            version,
            warnings,
        } => {
            if quiet {
                return;
            }
            println!(
                "{} {} ... {}",
                "Checked".green().bold(),
                label(item),
                version.magenta(),
            );
            for warning in warnings {
                eprintln!(
                    "{} {}: {}",
                    "warning:".yellow().bold(),
                    label(item),
                    warning
                );
            }
        }
        CheckEvent::VersionRejected { item, error } => {
            eprintln!(
                "{} {} ... {}",
                "Failed".bold().red(),
                label(item),
                error.bright_black(),
            );
        }
        CheckEvent::Failed {
            item,
            error,
            attempt,
            retries_left,
            total_retries,
        } => {
            let label = label(item);
            let error = error.bright_black();
            let suffix = match (*attempt, *retries_left) {
                // First failure of an item that will be retried.
                (0, left) if left > 0 => " (will retry)".to_string(),
                // A retry that failed but has more attempts left.
                (_, left) if left > 0 => format!(" (retry {attempt}/{total_retries})"),
                // Retries exhausted.
                (attempt, _) if attempt > 0 => {
                    format!(" (all {total_retries} retries exhausted)")
                }
                _ => String::new(),
            };
            println!(
                "{} {} ... {}{}",
                "Failed".bold().red(),
                label,
                error,
                suffix.bright_black(),
            );
        }
        CheckEvent::Cancelled => {
            if !quiet {
                println!("{}", "Interrupted — saving partial results...".yellow());
            }
        }
    }
}

/// The one-line description of a checked item.
fn label(item: &CheckItem) -> String {
    format!(
        "{} - {} ({})",
        item.sw_name.bold(),
        item.channel_name.green(),
        item.source_kind
    )
}

#[async_trait]
impl Action for Check {
    async fn invoke(&self, runtime: &Runtime) -> Result<(), RuntimeError> {
        let config = runtime.load_config().await?;

        // Warn if any --include-ids / --exclude-ids don't match any software or channel
        if let Some(ref include) = self.include_ids {
            filters::warn_unmatched(include, "include-id", &config.softwares);
        }
        if let Some(ref exclude) = self.exclude_ids {
            filters::warn_unmatched(exclude, "exclude-id", &config.softwares);
        }

        // Drain progress events on a separate task so they are printed as they
        // arrive: the check run only returns once every source has answered.
        let (events, mut receiver) = mpsc::unbounded_channel();
        let quiet = self.quiet;
        let printer = tokio::spawn(async move {
            while let Some(event) = receiver.recv().await {
                print_event(&event, quiet);
            }
        });

        let options = CheckOptions {
            filters: CheckFilters {
                exclude_ids: self.exclude_ids.clone(),
                include_ids: self.include_ids.clone(),
            },
            retry: self.retry,
            cancel: self.cancel.clone(),
            events: Some(events),
        };
        let result = instckr_core::perform_check(runtime, &config, options).await;

        // The sender is dropped when `perform_check` returns, so this ends.
        let _ = printer.await;
        let summary = result?;

        if !self.quiet {
            print_summary(&summary, self.is_cancelled());
        }

        if summary.failed > 0 {
            Err(RuntimeError::CheckFailed(summary.failed))
        } else {
            Ok(())
        }
    }
}

/// Print the closing summary line.
fn print_summary(summary: &CheckSummary, was_cancelled: bool) {
    let (title, text) = if was_cancelled {
        (
            "Cancelled",
            format!(
                "{} succeeded, {} failed, {} cancelled",
                summary.success, summary.failed, summary.cancelled
            ),
        )
    } else if summary.failed == 0 {
        ("Completed", format!("{} succeeded", summary.success))
    } else {
        (
            "Completed",
            format!("{} succeeded, {} failed", summary.success, summary.failed),
        )
    };

    let line = format!("{title}: {text}");
    let colored = if was_cancelled {
        line.yellow().bold()
    } else if summary.failed == 0 {
        line.green().bold()
    } else {
        line.bold()
    };
    println!("{colored}");
}
