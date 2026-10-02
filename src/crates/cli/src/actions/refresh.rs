use anstream::println;
use async_trait::async_trait;
use colored::Colorize;
use std::sync::Arc;

use crate::actions::Action;
use crate::actions::filters;
use instckr_core::instance::Instance;
use instckr_core::{CheckFilters, RefreshOutcome, RuntimeError};

/// The "refresh" subcommand: acknowledges checked versions into `local.db`.
///
/// Which entries exist, what counts as an update, and the write itself all live
/// in `Instance::refresh`; this type only renders the result.
pub struct Refresh {
    quiet: bool,
    exclude_ids: Option<String>,
    include_ids: Option<String>,
}

impl Default for Refresh {
    fn default() -> Self {
        Self::new(false, None, None)
    }
}

impl Refresh {
    pub fn new(quiet: bool, exclude_ids: Option<String>, include_ids: Option<String>) -> Self {
        Self {
            quiet,
            exclude_ids,
            include_ids,
        }
    }
}

#[async_trait]
impl Action for Refresh {
    async fn invoke(&self, instance: &Arc<Instance>) -> Result<(), RuntimeError> {
        let config = instance.config();

        // Warn if any --include-ids / --exclude-ids don't match
        if let Some(ref include) = self.include_ids {
            filters::warn_unmatched(include, "include-id", &config.softwares);
        }
        if let Some(ref exclude) = self.exclude_ids {
            filters::warn_unmatched(exclude, "exclude-id", &config.softwares);
        }

        let filters = CheckFilters {
            exclude_ids: self.exclude_ids.clone(),
            include_ids: self.include_ids.clone(),
        };
        let summary = instance.refresh(&filters)?;

        for entry in &summary.entries {
            // An already-current entry has nothing to acknowledge, so it is not
            // reported; `--quiet` suppresses the rest as well.
            let label = match entry.outcome {
                RefreshOutcome::Unchanged => continue,
                RefreshOutcome::Updated => "Refreshed".green().bold(),
                RefreshOutcome::Initialized => "Initialized".green().bold(),
            };
            if self.quiet {
                continue;
            }
            println!(
                "{} {} {} - {} {} {}",
                label,
                entry.sw_name.bold(),
                format!("({})", entry.channel_name).dimmed(),
                entry
                    .previous_version
                    .as_deref()
                    .unwrap_or("-")
                    .bright_black(),
                "->".bright_black(),
                entry.version.magenta(),
            );
        }

        if !self.quiet {
            let mut parts = vec![format!("{} updated", summary.updated())];
            if summary.initialized() > 0 {
                parts.push(format!("{} initialized", summary.initialized()));
            }
            if summary.unchanged() > 0 {
                parts.push(format!("{} already current", summary.unchanged()));
            }
            println!("{} {}", "Done".green().bold(), parts.join(", "));
        }

        Ok(())
    }
}
