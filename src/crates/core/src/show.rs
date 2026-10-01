//! Data collection for the `show` view: every source instance of one software.
//!
//! Rendering (terminal text, JSON) belongs to the frontend. What lives here is
//! the part that must not drift between frontends: which entries exist, in what
//! order, and where the human-readable description of a source instance comes
//! from.

use std::collections::HashSet;

use crate::common::RuntimeError;
use crate::database::SoftwareInfoDB;
use crate::db_query::fetch_source_info;
use crate::repo::{Channel, Software, SourceKind};

/// A single source instance in the show output.
#[derive(Debug, Clone)]
pub struct ShowEntry {
    pub channel_name: String,
    pub source_name: String,
    pub version_info: Option<String>,
    pub last_check: Option<String>,
    pub local_version: Option<String>,
    pub download_urls: Option<String>,
    pub version_type: String,
    /// The `description` parameter of this source instance, if configured.
    /// Channel-level configuration takes priority over software-level.
    pub instance_description: Option<String>,
}

/// The configured `description` of one source instance.
///
/// Channel-level params shadow software-level ones, matching how every other
/// source parameter is resolved.
pub fn resolve_instance_description(
    channel_sources: &crate::repo::SourceConfig,
    software_sources: &crate::repo::SourceConfig,
    sk: &SourceKind,
) -> Option<String> {
    let lookup = |sources: &crate::repo::SourceConfig| {
        sources
            .get(sk)
            .and_then(|params| params.get("description"))
            .and_then(|value| value.as_str())
            .filter(|description| !description.is_empty())
            .map(str::to_string)
    };
    lookup(channel_sources).or_else(|| lookup(software_sources))
}

/// Collect all source entries for a given software, in `repo.toml` order.
///
/// Channels are walked in their declared order and sources in the order the
/// channel declares them (software-level sources come last, as the config
/// merges them in). Callers must not re-sort this: [`group_by_channel`] relies
/// on that order to keep the display stable.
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
            entries.push(ShowEntry {
                channel_name: ch.name.clone(),
                source_name: sk.to_string(),
                version_info,
                last_check,
                local_version,
                download_urls,
                version_type,
                instance_description: resolve_instance_description(
                    &ch.sources,
                    &sw.source_configs,
                    sk,
                ),
            });
        }
    }
    Ok(entries)
}

/// Group entries by channel, in the order the channels are declared in
/// `repo.toml`.
///
/// Driving the grouping from the configuration rather than from the order of
/// `entries` is what keeps this order correct: a caller that sorted entries by
/// `last_check` first used to reorder the channels by whenever they happened to
/// have been checked.
///
/// Every configured channel is returned, including ones with no sources and no
/// entries, so an empty channel renders in its declared position rather than
/// being appended at the end. Entries whose channel is not configured are
/// dropped.
pub fn group_by_channel<'a>(
    sw: &'a Software,
    entries: &'a [ShowEntry],
) -> Vec<(&'a str, Vec<&'a ShowEntry>)> {
    sw.channels
        .iter()
        .map(|ch| {
            let for_channel: Vec<&ShowEntry> = entries
                .iter()
                .filter(|entry| entry.channel_name == ch.name)
                .collect();
            (ch.name.as_str(), for_channel)
        })
        .collect()
}

/// Whether any entry of a channel reports an available update.
pub fn channel_has_update(entries: &[&ShowEntry]) -> bool {
    entries.iter().any(|entry| {
        crate::db_query::is_update_available(
            entry.version_info.as_deref(),
            entry.local_version.as_deref(),
            &entry.version_type,
        )
    })
}

/// The configured description of a channel, if it has a non-empty one.
pub fn channel_description(channel: &Channel) -> Option<&str> {
    channel
        .description
        .as_deref()
        .filter(|description| !description.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn software(channels: &[&str]) -> Software {
        Software {
            id: "s".into(),
            name: "S".into(),
            description: None,
            channels: channels
                .iter()
                .map(|name| Channel {
                    name: (*name).into(),
                    description: None,
                    sources: Default::default(),
                })
                .collect(),
            source_configs: Default::default(),
        }
    }

    fn entry(channel: &str, source: &str) -> ShowEntry {
        ShowEntry {
            channel_name: channel.into(),
            source_name: source.into(),
            version_info: None,
            last_check: None,
            local_version: None,
            download_urls: None,
            version_type: "dotted".into(),
            instance_description: None,
        }
    }

    /// The bug: `show` sorted entries by `last_check` before rendering, and both
    /// renderers group consecutive entries by channel — so channels appeared in
    /// the order they happened to be checked rather than the order they are
    /// declared in `repo.toml`.
    #[test]
    fn channels_follow_repo_toml_order_not_entry_order() {
        let sw = software(&["stable", "beta", "nightly"]);
        // Deliberately reverse of the declared order, as the old sort produced.
        let entries = vec![
            entry("nightly", "github-release"),
            entry("beta", "github-release"),
            entry("stable", "github-release"),
        ];

        let grouped = group_by_channel(&sw, &entries);
        let names: Vec<&str> = grouped.iter().map(|(name, _)| *name).collect();
        assert_eq!(names, vec!["stable", "beta", "nightly"]);
    }

    #[test]
    fn sources_keep_their_within_channel_order() {
        let sw = software(&["stable"]);
        let entries = vec![entry("stable", "github-release"), entry("stable", "winget")];

        let grouped = group_by_channel(&sw, &entries);
        let sources: Vec<&str> = grouped[0]
            .1
            .iter()
            .map(|entry| entry.source_name.as_str())
            .collect();
        assert_eq!(sources, vec!["github-release", "winget"]);
    }

    /// A configured channel with no sources must stay in position rather than
    /// being appended after the populated ones.
    #[test]
    fn empty_channels_keep_their_declared_position() {
        let sw = software(&["first", "middle-empty", "last"]);
        let entries = vec![entry("last", "github-release"), entry("first", "winget")];

        let grouped = group_by_channel(&sw, &entries);
        let shape: Vec<(&str, usize)> = grouped.iter().map(|(name, e)| (*name, e.len())).collect();
        assert_eq!(shape, vec![("first", 1), ("middle-empty", 0), ("last", 1)]);
    }

    #[test]
    fn entries_for_unconfigured_channels_are_dropped() {
        let sw = software(&["stable"]);
        let entries = vec![entry("stable", "github-release"), entry("ghost", "winget")];

        let grouped = group_by_channel(&sw, &entries);
        assert_eq!(grouped.len(), 1);
        assert_eq!(grouped[0].0, "stable");
        assert_eq!(grouped[0].1.len(), 1);
    }

    #[test]
    fn channel_description_takes_priority_over_software_description() {
        let mut channel_sources = crate::repo::SourceConfig::new();
        channel_sources.insert(
            SourceKind::GitHubRelease,
            [(
                "description".to_string(),
                toml::Value::String("from channel".into()),
            )]
            .into_iter()
            .collect(),
        );
        let mut software_sources = crate::repo::SourceConfig::new();
        software_sources.insert(
            SourceKind::GitHubRelease,
            [(
                "description".to_string(),
                toml::Value::String("from software".into()),
            )]
            .into_iter()
            .collect(),
        );

        assert_eq!(
            resolve_instance_description(
                &channel_sources,
                &software_sources,
                &SourceKind::GitHubRelease
            )
            .as_deref(),
            Some("from channel")
        );
        assert_eq!(
            resolve_instance_description(
                &crate::repo::SourceConfig::new(),
                &software_sources,
                &SourceKind::GitHubRelease
            )
            .as_deref(),
            Some("from software")
        );
        assert_eq!(
            resolve_instance_description(
                &crate::repo::SourceConfig::new(),
                &crate::repo::SourceConfig::new(),
                &SourceKind::GitHubRelease
            ),
            None
        );
    }
}
