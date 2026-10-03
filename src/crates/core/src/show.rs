//! Data collection for the `show` view: every source instance of one software.
//!
//! What lives here are statements about the *configuration*, not about a layout:
//! which entries exist, in what order, and which `description` belongs to each
//! source instance. Grouping entries by channel for display, deciding whether a
//! channel shows an update badge and picking a channel's caption are rendering
//! concerns and stay with the frontend that renders them.

use std::collections::HashSet;

use crate::common::RuntimeError;
use crate::data::{Software, TOMLTable};
use crate::database::SoftwareInfoDB;
use crate::db_query::fetch_source_info;

/// A single source instance in the show output.
#[derive(Debug, Clone)]
pub struct ShowEntry {
    /// The channel this instance is shown under.
    pub channel_name: String,
    /// The configured source kind, or the custom-source name.
    pub source_name: String,
    /// The version the last check found, if any.
    pub version_info: Option<String>,
    /// When that check ran, as a local timestamp.
    pub last_check: Option<String>,
    /// The acknowledged local version, if any.
    pub local_version: Option<String>,
    /// The download URLs stored with the checked version, as JSON.
    pub download_urls: Option<String>,
    /// The version type this instance is compared as.
    pub version_type: String,
    /// The `description` of the source definition this instance comes from.
    pub instance_description: Option<String>,
}

/// The `description` reserved key of one source definition.
///
/// `description` labels the definition it is written on and is therefore *not*
/// inherited across levels, unlike the real configuration parameters: a
/// channel-level source that omits it shows no description even when the
/// software-level source of the same type has one. The GUI renders the same way
/// from its repository payload, and doc/config-file.md documents the field as
/// belonging to each source instance.
fn description_of(params: &TOMLTable) -> Option<String> {
    params
        .get("description")
        .and_then(|value| value.as_str())
        .filter(|description| !description.is_empty())
        .map(str::to_string)
}

/// Collect all source entries for a given software, in `repo.toml` order.
///
/// Channels are walked in their declared order and sources in the order the
/// channel declares them (software-level sources come last, as the config
/// merges them in). Callers must not re-sort this: the declared order is what
/// users see in their configuration file, and it is the order every frontend
/// renders from.
pub fn collect_show_entries(
    current_db: &SoftwareInfoDB,
    local_db: &SoftwareInfoDB,
    sw: &Software,
) -> Result<Vec<ShowEntry>, RuntimeError> {
    let mut entries = Vec::new();
    for ch in &sw.channels {
        let mut seen = HashSet::new();
        for sk in ch.sources.keys().chain(sw.source_configs.keys()) {
            if !seen.insert(sk) {
                continue;
            }
            let (version_info, last_check, local_version, download_urls, version_type) =
                fetch_source_info(current_db, local_db, sw, &ch.name, sk)?;
            // The entry belongs to the definition that provides it: the channel's
            // own definition when there is one, otherwise the software-level one.
            let definition = ch.sources.get(sk).or_else(|| sw.source_configs.get(sk));
            entries.push(ShowEntry {
                channel_name: ch.name.clone(),
                source_name: sk.to_string(),
                version_info,
                last_check,
                local_version,
                download_urls,
                version_type,
                instance_description: definition.and_then(description_of),
            });
        }
    }
    Ok(entries)
}
