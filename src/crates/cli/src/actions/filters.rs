//! Reporting for the `--include-ids` / `--exclude-ids` token lists.
//!
//! `check` and `refresh` accept the same token syntax, so the messages live here
//! instead of in a closure per command, where the two copies could drift apart
//! and report different typos. Which tokens are malformed is decided by
//! `instckr_core::classify_filter_token`; this module only words and colours the
//! result.

use std::sync::Arc;

use anstream::eprintln;
use colored::Colorize;
use instckr_core::{FilterTokenIssue, Software, classify_filter_token};

/// Warn about `--include-ids` / `--exclude-ids` tokens that are malformed or
/// select nothing.  `label` names the flag in the message (`include-id` /
/// `exclude-id`), keeping the wording both commands used before.
pub fn warn_unmatched(list: &str, label: &str, softwares: &[Arc<Software>]) {
    for raw in list.split(',') {
        let token = raw.trim();
        let Some(issue) = classify_filter_token(token, softwares) else {
            continue;
        };
        let warning = "Warning".yellow().bold();
        match issue {
            FilterTokenIssue::NoIdOrChannel => {
                eprintln!("  {warning}: ':' has no id or channel, skipped");
            }
            FilterTokenIssue::NoId => {
                eprintln!("  {warning}: \"{token}\" has no id before ':', skipped");
            }
            FilterTokenIssue::TrailingColon => {
                eprintln!("  {warning}: \"{token}\" has trailing ':', skipped");
            }
            FilterTokenIssue::EmptyChannel => {
                eprintln!("  {warning}: \"{token}\" has an empty channel name, skipped");
            }
            FilterTokenIssue::NotFound => {
                eprintln!("{warning}: {label} \"{}\" not found", token.bold());
            }
        }
    }
}
