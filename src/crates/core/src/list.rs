//! Building the rows `list` prints: one per (channel, version type), merged from
//! every source in that channel.
//!
//! Collection, merging, `--only-outdated` filtering and ordering live here so the
//! CLI, the GUI and any future frontend cannot drift apart;
//! [`Instance::list`](crate::instance::Instance::list) is the usual entry point.

use std::collections::HashSet;
use std::sync::Arc;

use crate::common::RuntimeError;
use crate::data::Software;
use crate::database::SoftwareInfoDB;
use crate::db_query::{self, fetch_source_info};
use crate::version;

/// Filter criteria for a list operation.
#[derive(Debug, Default, Clone)]
pub struct ListFilters {
    /// Comma-separated tokens; only softwares whose id matches are listed. The
    /// token syntax is the same as the check filters (`id`, `id:channel`).
    pub include_id: Option<String>,
    /// Comma-separated substring patterns matched against the software name,
    /// case-insensitively.
    pub include_name: Option<String>,
    /// Keep only rows whose stored version differs from the acknowledged local
    /// version.
    pub only_outdated: bool,
}

/// A merged entry — one row per (channel, version_type).
#[derive(Debug, Clone)]
pub struct ListEntry {
    /// The software's display name.
    pub sw_name: String,
    /// The software id, which is what `show` and the editing commands take.
    pub sw_id: String,
    /// The channel this row belongs to.
    pub channel_name: String,
    /// The source the row's version came from. Several sources of one version
    /// type merge into a single row, and this names whichever provided the
    /// version the row kept (the greatest one, by
    /// [`is_greater`](crate::version::is_greater)).
    pub source_label: String,
    /// The version type the merged row is compared as.
    pub version_type: String,
    /// The version the last check found, if the source has been checked.
    pub version_info: Option<String>,
    /// When that check ran, as a local timestamp.
    pub last_check: Option<String>,
    /// The version the user has acknowledged as installed.
    pub local_version: Option<String>,
    /// The download URLs stored with the checked version, as JSON.
    pub download_urls: Option<String>,
    /// The row's index in `repo.toml` order, so a frontend can restore the order
    /// after filtering or merging.
    pub position: usize,
}

/// A single row of source info before merging.
struct SourceEntry {
    sw_name: String,
    sw_id: String,
    channel_name: String,
    source_name: String,
    version_info: Option<String>,
    last_check: Option<String>,
    local_version: Option<String>,
    download_urls: Option<String>,
    version_type: String,
    position: usize,
}

/// Check whether a software should be included based on id/name filters.
fn should_include(sw: &Software, filters: &ListFilters) -> bool {
    if let Some(ref id_filter) = filters.include_id {
        sw.id.to_lowercase().contains(&id_filter.to_lowercase())
    } else if let Some(ref name_filter) = filters.include_name {
        sw.name.to_lowercase().contains(&name_filter.to_lowercase())
    } else {
        true
    }
}

/// Collect all source entries from the config, filtered by include rules.
fn collect_entries(
    current_db: &SoftwareInfoDB,
    local_db: &SoftwareInfoDB,
    softwares: &[Arc<Software>],
    filters: &ListFilters,
) -> Result<Vec<SourceEntry>, RuntimeError> {
    let mut entries = Vec::new();
    let mut position = 0usize;
    for sw in softwares {
        if !should_include(sw, filters) {
            continue;
        }
        // Skip software with no channels at all
        if sw.channels.is_empty() {
            continue;
        }
        // Skip software where every channel has no sources configured
        let has_any_source = sw
            .channels
            .iter()
            .any(|ch| !ch.sources.is_empty() || !sw.source_configs.is_empty());
        if !has_any_source {
            continue;
        }
        for ch in &sw.channels {
            // Skip channels that have no sources (neither own nor software-level)
            if ch.sources.is_empty() && sw.source_configs.is_empty() {
                continue;
            }
            let mut seen = HashSet::new();
            for sk in ch.sources.keys().chain(sw.source_configs.keys()) {
                if !seen.insert(sk) {
                    continue;
                }
                let (version_info, last_check, local_version, download_urls, version_type) =
                    fetch_source_info(current_db, local_db, sw, &ch.name, sk)?;
                entries.push(SourceEntry {
                    sw_name: sw.name.clone(),
                    sw_id: sw.id.clone(),
                    channel_name: ch.name.clone(),
                    source_name: sk.to_string(),
                    version_info,
                    last_check,
                    local_version,
                    download_urls,
                    version_type,
                    position,
                });
                position += 1;
            }
        }
    }
    Ok(entries)
}

/// Merge source entries by (channel, version_type).
///
/// - `"text"` type entries are kept as-is (one row per source).
/// - `"dotted"` and `"date"` type entries are merged per type group
///   by picking the latest version.
fn merge_entries(entries: Vec<SourceEntry>) -> Vec<ListEntry> {
    let mut merged: Vec<ListEntry> = Vec::new();

    for entry in entries {
        if entry.version_type == version::TYPE_TEXT {
            merged.push(ListEntry {
                sw_name: entry.sw_name,
                sw_id: entry.sw_id,
                channel_name: entry.channel_name,
                source_label: entry.source_name,
                version_type: entry.version_type,
                version_info: entry.version_info,
                last_check: entry.last_check,
                local_version: entry.local_version,
                download_urls: entry.download_urls,
                position: entry.position,
            });
            continue;
        }

        let pos = merged.iter().position(|m| {
            m.sw_name == entry.sw_name
                && m.sw_id == entry.sw_id
                && m.channel_name == entry.channel_name
                && m.version_type == entry.version_type
        });

        if let Some(pos) = pos {
            // Pick the latest remote version.
            {
                let existing_v = merged[pos].version_info.as_deref();
                let new_v = entry.version_info.as_deref().filter(|s| !s.is_empty());
                if let Some(new_val) = new_v {
                    let update = match existing_v {
                        None => true,
                        Some(ex_val) => {
                            new_val != ex_val
                                && version::is_greater(new_val, ex_val, &entry.version_type)
                        }
                    };
                    if update {
                        merged[pos].version_info = entry.version_info;
                        merged[pos].last_check = entry.last_check;
                        merged[pos].source_label = entry.source_name;
                        merged[pos].download_urls = entry.download_urls;
                    }
                }
            }

            // Pick the latest local version.
            {
                let existing_l = merged[pos].local_version.as_deref();
                let new_l = entry.local_version.as_deref().filter(|s| !s.is_empty());
                if let Some(new_val) = new_l {
                    let update = match existing_l {
                        None => true,
                        Some(ex_val) => {
                            new_val != ex_val
                                && version::is_greater(new_val, ex_val, &entry.version_type)
                        }
                    };
                    if update {
                        merged[pos].local_version = entry.local_version;
                    }
                }
            }
        } else {
            merged.push(ListEntry {
                sw_name: entry.sw_name,
                sw_id: entry.sw_id,
                channel_name: entry.channel_name,
                source_label: entry.source_name,
                version_type: entry.version_type,
                version_info: entry.version_info,
                last_check: entry.last_check,
                local_version: entry.local_version,
                download_urls: entry.download_urls,
                position: entry.position,
            });
        }
    }

    merged
}

/// Collect and merge all list entries from the database and config.
pub fn collect_list_entries(
    current_db: &SoftwareInfoDB,
    local_db: &SoftwareInfoDB,
    softwares: &[Arc<Software>],
    filters: &ListFilters,
) -> Result<Vec<ListEntry>, RuntimeError> {
    let entries = collect_entries(current_db, local_db, softwares, filters)?;
    let mut merged = merge_entries(entries);
    // Restore config order
    merged.sort_by_key(|e| e.position);

    // Apply --only-outdated filter
    if filters.only_outdated {
        Ok(merged
            .into_iter()
            .filter(|e| {
                db_query::is_update_available(
                    e.version_info.as_deref(),
                    e.local_version.as_deref(),
                    &e.version_type,
                )
            })
            .collect())
    } else {
        Ok(merged)
    }
}

/// Collect raw (un-merged) list entries — one row per source.
pub fn collect_list_entries_raw(
    current_db: &SoftwareInfoDB,
    local_db: &SoftwareInfoDB,
    softwares: &[Arc<Software>],
    filters: &ListFilters,
) -> Result<Vec<ListEntry>, RuntimeError> {
    let entries = collect_entries(current_db, local_db, softwares, filters)?;
    let raw: Vec<ListEntry> = entries
        .into_iter()
        .map(|e| ListEntry {
            sw_name: e.sw_name,
            sw_id: e.sw_id,
            channel_name: e.channel_name,
            source_label: e.source_name,
            version_type: e.version_type,
            version_info: e.version_info,
            last_check: e.last_check,
            local_version: e.local_version,
            download_urls: e.download_urls,
            position: e.position,
        })
        .collect();
    Ok(raw)
}

/// Re-export is_update_available for convenience.
pub use db_query::is_update_available;
