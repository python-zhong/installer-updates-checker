//! Acknowledge checked versions by copying `current.db` entries into `local.db`.
//!
//! `refresh` is what turns "the remote is at 2.0" into "the local installation is
//! known to be at 2.0". It is a pure database operation: no source is queried.
//!
//! The classification of *what* a refresh did is separated from *reporting* it,
//! because the two questions are different: the write is unconditional (a
//! version that moved backwards must still correct the baseline), while the
//! message may be "updated", "initialized", or nothing at all. Conflating them
//! is what once made a refresh of ten up-to-date softwares look like ten updates.

use std::collections::HashSet;

use crate::check::CheckFilters;
use crate::common::RuntimeError;
use crate::repo::{Channel, Repository, SourceKind};
use crate::runtime::Runtime;

/// What acknowledging one entry actually did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefreshOutcome {
    /// The baseline moved from one version to another.
    Updated,
    /// No baseline existed; this is the first acknowledgement.
    Initialized,
    /// The stored baseline already equalled the checked version.
    Unchanged,
}

/// Classify an acknowledgement from the previous baseline and the new version.
///
/// Versions are compared as text on purpose: only "is it a different value"
/// matters here, not the version type, so arbitrary `text`-typed sources behave
/// like any other.
pub fn classify_acknowledgement(previous: Option<&str>, current: &str) -> RefreshOutcome {
    match previous {
        Some(p) if p == current => RefreshOutcome::Unchanged,
        Some(_) => RefreshOutcome::Updated,
        None => RefreshOutcome::Initialized,
    }
}

/// One entry considered by a refresh run.
#[derive(Debug, Clone)]
pub struct RefreshEntry {
    pub sw_id: String,
    pub sw_name: String,
    pub channel_name: String,
    pub source_kind: SourceKind,
    /// The version stored in `local.db` before this run, if any.
    pub previous_version: Option<String>,
    /// The version copied from `current.db`.
    pub version: String,
    /// When `current.db` recorded the version.
    pub last_check: Option<String>,
    /// Download URLs copied along with the version.
    pub download_urls: Option<String>,
    pub outcome: RefreshOutcome,
}

/// The result of a refresh run, in `repo.toml` order.
#[derive(Debug, Clone, Default)]
pub struct RefreshSummary {
    pub entries: Vec<RefreshEntry>,
}

impl RefreshSummary {
    /// How many entries ended with the given outcome.
    pub fn count(&self, outcome: RefreshOutcome) -> usize {
        self.entries
            .iter()
            .filter(|entry| entry.outcome == outcome)
            .count()
    }

    /// Entries whose baseline moved to a different version.
    pub fn updated(&self) -> usize {
        self.count(RefreshOutcome::Updated)
    }

    /// Entries acknowledged for the first time.
    pub fn initialized(&self) -> usize {
        self.count(RefreshOutcome::Initialized)
    }

    /// Entries already at the checked version.
    pub fn unchanged(&self) -> usize {
        self.count(RefreshOutcome::Unchanged)
    }
}

/// Copy every checked version from `current.db` into `local.db`.
///
/// Entries are filtered by `filters` (the same `id` / `id:channel` syntax
/// [`crate::check::perform_check`] uses) and walked in `repo.toml` order. Entries
/// that were never checked are skipped: there is no baseline to acknowledge.
///
/// Stale rows for softwares that are no longer configured are dropped from both
/// databases first, so a removed software cannot keep a phantom baseline alive.
///
/// `Ok(())` never reports "nothing to do" as an error; inspect
/// [`RefreshSummary`] for what happened.
pub fn perform_refresh(
    runtime: &Runtime,
    config: &Repository,
    filters: &CheckFilters,
) -> Result<RefreshSummary, RuntimeError> {
    let local_db = runtime.load_database("local.db")?;
    let current_db = runtime.load_database("current.db")?;

    local_db.remove_unused(&config.softwares)?;
    current_db.remove_unused(&config.softwares)?;

    let mut summary = RefreshSummary::default();

    for sw in &config.softwares {
        if crate::check::is_sw_filtered(sw, filters) {
            continue;
        }

        for ch in &sw.channels {
            if crate::check::is_item_filtered(&sw.id, &ch.name, filters) {
                continue;
            }

            let mut seen = HashSet::new();
            for sk in ch.sources.keys().chain(sw.source_configs.keys()) {
                if !seen.insert(sk) {
                    continue;
                }

                let (current_version, last_check, local_version, download_urls, _) =
                    crate::db_query::fetch_source_info(&current_db, &local_db, sw, &ch.name, sk)?;

                // Nothing was ever checked for this entry, so there is no
                // baseline to acknowledge.
                let Some(version) = current_version else {
                    continue;
                };

                // Classify before writing, while the previous baseline is still
                // known.
                let outcome = classify_acknowledgement(local_version.as_deref(), &version);

                let channel = Channel {
                    name: ch.name.clone(),
                    description: None,
                    sources: Default::default(),
                };
                local_db.update_info(
                    sw,
                    &channel,
                    sk,
                    &version,
                    last_check.as_deref().unwrap_or(""),
                    download_urls.as_deref(),
                )?;

                summary.entries.push(RefreshEntry {
                    sw_id: sw.id.clone(),
                    sw_name: sw.name.clone(),
                    channel_name: ch.name.clone(),
                    source_kind: sk.clone(),
                    previous_version: local_version,
                    version,
                    last_check,
                    download_urls,
                    outcome,
                });
            }
        }
    }

    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bug this guards: an entry whose baseline already matched the checked
    /// version was still announced as "Refreshed", so a refresh of ten
    /// up-to-date softwares looked like ten updates.
    #[test]
    fn already_current_is_not_an_update() {
        assert_eq!(
            classify_acknowledgement(Some("2.0.0"), "2.0.0"),
            RefreshOutcome::Unchanged
        );
    }

    #[test]
    fn differing_baseline_is_an_update_including_downgrades() {
        assert_eq!(
            classify_acknowledgement(Some("1.0.0"), "2.0.0"),
            RefreshOutcome::Updated
        );
        // A withdrawn release moves the version backwards; it must still be
        // reported (and written), otherwise `list` shows a phantom update.
        assert_eq!(
            classify_acknowledgement(Some("2.0.0"), "1.0.0"),
            RefreshOutcome::Updated
        );
    }

    #[test]
    fn no_previous_baseline_is_initialized_not_refreshed() {
        assert_eq!(
            classify_acknowledgement(None, "3.0.0"),
            RefreshOutcome::Initialized
        );
    }

    /// `text`-typed sources store arbitrary text (e.g. "local file"); a change
    /// in that text is still a change to the baseline.
    #[test]
    fn arbitrary_text_versions_compare_by_value() {
        assert_eq!(
            classify_acknowledgement(Some("local file"), "local file"),
            RefreshOutcome::Unchanged
        );
        assert_eq!(
            classify_acknowledgement(Some("local file"), "remote file"),
            RefreshOutcome::Updated
        );
    }
}
