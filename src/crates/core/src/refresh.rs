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

use std::sync::Arc;

use crate::common::RuntimeError;
use crate::data::{Channel, Software, SourceKind};
use crate::database::SoftwareInfoDB;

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
    /// The software id this acknowledgement belongs to.
    pub sw_id: String,
    /// The software's display name.
    pub sw_name: String,
    /// The channel the instance was acknowledged under.
    pub channel_name: String,
    /// The configured source kind (the custom-source name, when applicable).
    pub source_kind: SourceKind,
    /// The version stored in `local.db` before this run, if any.
    pub previous_version: Option<String>,
    /// The version copied from `current.db`.
    pub version: String,
    /// When `current.db` recorded the version.
    pub last_check: Option<String>,
    /// Download URLs copied along with the version.
    pub download_urls: Option<String>,
    /// What this acknowledgement did to the baseline.
    pub outcome: RefreshOutcome,
}

/// The result of a refresh run, in `repo.toml` order.
#[derive(Debug, Clone, Default)]
pub struct RefreshSummary {
    /// One entry per acknowledged instance, in `repo.toml` order.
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

/// Drop rows for software/channel/source combinations that no longer exist.
///
/// Both databases are pruned together, so a removed software cannot keep a
/// phantom baseline alive in either of them.
pub fn prune_stale_rows(
    current_db: &SoftwareInfoDB,
    local_db: &SoftwareInfoDB,
    softwares: &[Arc<Software>],
) -> Result<(), RuntimeError> {
    local_db.remove_unused(softwares)?;
    current_db.remove_unused(softwares)?;
    Ok(())
}

/// Acknowledge one source instance: copy its checked version into `local.db`.
///
/// Returns `Ok(None)` when `current.db` has never stored a version for this
/// instance — there is no baseline to acknowledge, and writing one would invent
/// a local installation that was never checked.
///
/// The classification of *what* happened is separated from the write, because
/// the two questions are different: the write is unconditional (a version that
/// moved backwards must still correct the baseline), while the message may be
/// "updated", "initialized", or nothing at all.
pub fn refresh_entry(
    current_db: &SoftwareInfoDB,
    local_db: &SoftwareInfoDB,
    software: &Software,
    channel_name: &str,
    kind: &SourceKind,
) -> Result<Option<RefreshEntry>, RuntimeError> {
    let (current_version, last_check, local_version, download_urls, _) =
        crate::db_query::fetch_source_info(current_db, local_db, software, channel_name, kind)?;

    let Some(version) = current_version else {
        return Ok(None);
    };

    // Classify before writing, while the previous baseline is still known.
    let outcome = classify_acknowledgement(local_version.as_deref(), &version);

    // `update_info` keys on (software, channel, source); the channel content is
    // irrelevant to the write, which is why a name-only channel is enough.
    let channel = Channel {
        name: channel_name.to_string(),
        description: None,
        sources: Default::default(),
    };
    local_db.update_info(
        software,
        &channel,
        kind,
        &version,
        last_check.as_deref().unwrap_or(""),
        download_urls.as_deref(),
    )?;

    Ok(Some(RefreshEntry {
        sw_id: software.id.clone(),
        sw_name: software.name.clone(),
        channel_name: channel_name.to_string(),
        source_kind: kind.clone(),
        previous_version: local_version,
        version,
        last_check,
        download_urls,
        outcome,
    }))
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
