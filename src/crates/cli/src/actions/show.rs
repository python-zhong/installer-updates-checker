use std::collections::HashSet;

use anstream::println;
use async_trait::async_trait;
use colored::Colorize;

use crate::actions::Action;
use crate::cli::ShowFormat;
use instckr_core::Runtime;
use instckr_core::RuntimeError;
use instckr_core::Software;
use instckr_core::version;

/// The "show" subcommand: displays detailed info for a single software by id.
pub struct Show {
    id: String,
    format: ShowFormat,
}

struct SourceEntry {
    channel_name: String,
    source_name: String,
    version_info: Option<String>,
    last_check: Option<String>,
    local_version: Option<String>,
    download_urls: Option<String>,
    version_type: String,
    instance_description: Option<String>,
}

impl Show {
    pub fn new(id: String, format: ShowFormat) -> Self {
        Self { id, format }
    }

    /// Collect all source entries for the given software.
    fn collect_entries(
        current_db: &instckr_core::SoftwareInfoDB,
        local_db: &instckr_core::SoftwareInfoDB,
        sw: &Software,
    ) -> Result<Vec<SourceEntry>, RuntimeError> {
        fn desc_from_params(
            ch_sources: &instckr_core::SourceConfig,
            sw_sources: &instckr_core::SourceConfig,
            sk: &instckr_core::SourceKind,
        ) -> Option<String> {
            // Channel-level description takes priority over software-level
            let lookup = |sc: &instckr_core::SourceConfig| {
                sc.get(sk)
                    .and_then(|p| p.get("description"))
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string())
            };
            lookup(ch_sources).or_else(|| lookup(sw_sources))
        }

        let mut entries = Vec::new();
        for ch in &sw.channels {
            let mut seen = HashSet::new();
            for sk in ch.sources.keys().chain(sw.source_configs.keys()) {
                if !seen.insert(sk) {
                    continue;
                }
                let (version_info, last_check, local_version, download_urls, version_type) =
                    instckr_core::db_query::fetch_source_info(
                        current_db, local_db, sw, &ch.name, sk,
                    )?;
                entries.push(SourceEntry {
                    channel_name: ch.name.clone(),
                    source_name: sk.to_string(),
                    version_info,
                    last_check,
                    local_version,
                    download_urls,
                    version_type,
                    instance_description: desc_from_params(&ch.sources, &sw.source_configs, sk),
                });
            }
        }
        Ok(entries)
    }

    /// Group entries by channel, in the order the channels are declared in
    /// `repo.toml`.
    ///
    /// Driving the display from the configuration rather than from the order of
    /// `entries` is what keeps this order correct: the caller used to sort
    /// entries by `last_check` first, which reordered the channels by whenever
    /// they happened to have been checked.
    ///
    /// Every configured channel is returned, including ones with no sources, so
    /// an empty channel renders in its declared position rather than being
    /// appended at the end. Entries whose channel is not configured are dropped;
    /// `collect_entries` only emits configured channels, so that cannot normally
    /// happen.
    fn group_by_channel<'a>(
        sw: &'a Software,
        entries: &'a [SourceEntry],
    ) -> Vec<(&'a str, Vec<&'a SourceEntry>)> {
        sw.channels
            .iter()
            .map(|ch| {
                let for_channel: Vec<&SourceEntry> = entries
                    .iter()
                    .filter(|e| e.channel_name == ch.name)
                    .collect();
                (ch.name.as_str(), for_channel)
            })
            .collect()
    }

    /// Render output as colored human-readable text.
    fn output_text(&self, sw: &Software, entries: &[SourceEntry]) {
        println!("{} {} [{}]", "Name:".bold(), sw.name, sw.id.cyan());
        if let Some(ref d) = sw.description
            && !d.is_empty()
        {
            println!("{} {}", "Description:".bold(), d);
        }

        println!("{}", "Channels:".bold());

        if sw.channels.is_empty() {
            println!("    {}", "(no channel configured)".bright_black());
            return;
        }

        // Build a map of channel name → description for quick lookup
        let ch_desc: std::collections::HashMap<&str, &str> = sw
            .channels
            .iter()
            .filter_map(|ch| {
                ch.description
                    .as_deref()
                    .filter(|d| !d.is_empty())
                    .map(|d| (ch.name.as_str(), d))
            })
            .collect();

        for (ch_name, channel_entries) in Self::group_by_channel(sw, entries) {
            // Channel header line
            if let Some(d) = ch_desc.get(ch_name) {
                println!(
                    "    {} {}",
                    ch_name.green(),
                    format!("- {d}").bright_black()
                );
            } else {
                println!("    {}", ch_name.green());
            }

            // Report an update if any source in this channel has one.
            let ch_has_update = channel_entries.iter().any(|e| {
                instckr_core::is_update_available(
                    e.version_info.as_deref(),
                    e.local_version.as_deref(),
                    &e.version_type,
                )
            });
            if ch_has_update {
                println!("        {}", "(update available)".bright_black());
            }

            for entry in &channel_entries {
                let src_name = entry.source_name.green();
                let has_ver = entry.version_info.is_some();
                let has_local = entry.local_version.is_some();

                // Source line: name + optional inline description
                if let Some(ref d) = entry.instance_description
                    && !d.is_empty()
                {
                    println!("        {} {}", src_name, format!("- {d}").bright_black());
                } else {
                    println!("        {}", src_name);
                }

                println!(
                    "            {} {}",
                    "Version Type:".bold(),
                    Self::type_label(&entry.version_type)
                );

                if let Some(ref ver) = entry.version_info {
                    println!("            {} {}", "Latest Version:".bold(), ver.magenta());
                }

                if let Some(ref local) = entry.local_version {
                    println!("            {} {}", "Local Version:".bold(), local);
                }

                if let Some(ref check) = entry.last_check {
                    println!(
                        "            {} {}",
                        "Checked at:".bold(),
                        check.as_str().bright_black()
                    );
                }

                // Download URLs
                if let Some(ref urls_json) = entry.download_urls
                    && let Ok(entries_list) =
                        serde_json::from_str::<Vec<serde_json::Value>>(urls_json)
                {
                    for (idx, dl) in entries_list.iter().enumerate() {
                        let url = dl["url"].as_str().unwrap_or("");
                        let desc = dl["description"].as_str();
                        match desc {
                            Some(d) if !d.is_empty() => {
                                println!("            (#{}) {}: {}", idx + 1, d, url.cyan(),)
                            }
                            _ => println!("            (#{}) {}", idx + 1, url.cyan(),),
                        }
                    }
                }

                if !has_ver && !has_local {
                    println!(
                        "            {}",
                        "(version info not available)".bright_black()
                    );
                }
            }

            if channel_entries.is_empty() {
                println!("        {}", "(no source configured)".bright_black());
            }
        }
    }

    /// Format the version-type label for display.
    fn type_label(ty: &str) -> &str {
        match ty {
            version::TYPE_DOTTED => "dotted",
            version::TYPE_DATETIME => "datetime",
            version::TYPE_DATE => "date",
            _ => "text",
        }
    }

    /// Render output as a JSON object.
    fn output_json(&self, sw: &Software, entries: &[SourceEntry]) {
        let ch_desc: std::collections::HashMap<&str, &str> = sw
            .channels
            .iter()
            .filter_map(|ch| ch.description.as_deref().map(|d| (ch.name.as_str(), d)))
            .collect();

        let mut channels: Vec<serde_json::Value> = Vec::new();

        for (ch_name, channel_entries) in Self::group_by_channel(sw, entries) {
            // A channel with no sources carries no information in the JSON form,
            // where an empty array would be noise. The text form does show it,
            // since seeing that the channel exists is the point there.
            if channel_entries.is_empty() {
                continue;
            }

            let mut sources = Vec::new();
            for entry in &channel_entries {
                let update_available = instckr_core::is_update_available(
                    entry.version_info.as_deref(),
                    entry.local_version.as_deref(),
                    &entry.version_type,
                );
                let mut source_obj = serde_json::json!({
                    "name": entry.source_name,
                    "type": entry.version_type,
                    "version_info": entry.version_info,
                    "last_check": entry.last_check,
                    "update_available": update_available,
                });
                if let Some(ref d) = entry.instance_description {
                    source_obj["description"] = serde_json::Value::String(d.clone());
                }
                if let Some(ref urls_json) = entry.download_urls
                    && let Ok(parsed) = serde_json::from_str::<serde_json::Value>(urls_json)
                {
                    source_obj["download_urls"] = parsed;
                }
                sources.push(source_obj);
            }

            let mut ch_obj = serde_json::json!({
                "name": ch_name,
                "sources": sources,
            });
            if let Some(d) = ch_desc.get(ch_name) {
                ch_obj["description"] = serde_json::Value::String(d.to_string());
            }
            channels.push(ch_obj);
        }

        let mut output = serde_json::json!({
            "name": sw.name,
            "id": sw.id,
            "channels": channels,
        });
        if let Some(ref d) = sw.description {
            output["description"] = serde_json::Value::String(d.clone());
        }

        println!(
            "{}",
            serde_json::to_string_pretty(&output).expect("JSON serialization failed")
        );
    }
}

#[async_trait]
impl Action for Show {
    async fn invoke(&self, runtime: &Runtime) -> Result<(), RuntimeError> {
        let config = runtime.load_config().await?;

        let sw = config
            .softwares
            .iter()
            .find(|s| s.id.eq_ignore_ascii_case(&self.id));

        let Some(sw) = sw else {
            match self.format {
                ShowFormat::JSON => println!("{{}}"),
                ShowFormat::Text => println!("software with id '{}' not found", self.id),
            }
            return Ok(());
        };

        let current_db = runtime.load_database("current.db")?;
        current_db.create_tables()?;

        let local_db = runtime.load_database("local.db")?;
        local_db.create_tables()?;

        // Deliberately not sorted: both renderers walk the channels in the order
        // `repo.toml` declares them, so entries keep the order `collect_entries`
        // produced. Sorting by `last_check` here is what used to reorder them.
        let entries = Self::collect_entries(&current_db, &local_db, sw)?;

        match self.format {
            ShowFormat::Text => self.output_text(sw, &entries),
            ShowFormat::JSON => self.output_json(sw, &entries),
        }

        Ok(())
    }
}

#[cfg(test)]
mod order_tests {
    use super::*;
    use instckr_core::Channel;

    fn software(channels: &[&str]) -> Software {
        Software {
            id: "s".into(),
            name: "S".into(),
            description: None,
            channels: channels
                .iter()
                .map(|n| Channel {
                    name: (*n).into(),
                    description: None,
                    sources: Default::default(),
                })
                .collect(),
            source_configs: Default::default(),
        }
    }

    fn entry(channel: &str, source: &str) -> SourceEntry {
        SourceEntry {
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

        let grouped = Show::group_by_channel(&sw, &entries);
        let names: Vec<&str> = grouped.iter().map(|(n, _)| *n).collect();
        assert_eq!(names, vec!["stable", "beta", "nightly"]);
    }

    #[test]
    fn sources_keep_their_within_channel_order() {
        let sw = software(&["stable"]);
        let entries = vec![entry("stable", "github-release"), entry("stable", "winget")];

        let grouped = Show::group_by_channel(&sw, &entries);
        let sources: Vec<&str> = grouped[0]
            .1
            .iter()
            .map(|e| e.source_name.as_str())
            .collect();
        assert_eq!(sources, vec!["github-release", "winget"]);
    }

    /// A configured channel with no sources must stay in position rather than
    /// being appended after the populated ones.
    #[test]
    fn empty_channels_keep_their_declared_position() {
        let sw = software(&["first", "middle-empty", "last"]);
        let entries = vec![entry("last", "github-release"), entry("first", "winget")];

        let grouped = Show::group_by_channel(&sw, &entries);
        let shape: Vec<(&str, usize)> = grouped.iter().map(|(n, e)| (*n, e.len())).collect();
        assert_eq!(shape, vec![("first", 1), ("middle-empty", 0), ("last", 1)]);
    }

    #[test]
    fn entries_for_unconfigured_channels_are_dropped() {
        let sw = software(&["stable"]);
        let entries = vec![entry("stable", "github-release"), entry("ghost", "winget")];

        let grouped = Show::group_by_channel(&sw, &entries);
        assert_eq!(grouped.len(), 1);
        assert_eq!(grouped[0].0, "stable");
        assert_eq!(grouped[0].1.len(), 1);
    }
}
