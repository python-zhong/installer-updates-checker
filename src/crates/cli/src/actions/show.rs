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

        // Build a set of channel names that have runtime entries
        let active_channels: std::collections::HashSet<&str> =
            entries.iter().map(|e| e.channel_name.as_str()).collect();

        let mut i = 0;
        while i < entries.len() {
            let ch_name = &entries[i].channel_name;

            // Channel header line
            if let Some(d) = ch_desc.get(ch_name.as_str()) {
                println!(
                    "    {} {}",
                    ch_name.green(),
                    format!("- {d}").bright_black()
                );
            } else {
                println!("    {}", ch_name.green());
            }

            // Check if any source in this channel has an update available
            let mut ch_has_update = false;
            let mut j = i;
            while j < entries.len() && entries[j].channel_name == *ch_name {
                if instckr_core::is_update_available(
                    entries[j].version_info.as_deref(),
                    entries[j].local_version.as_deref(),
                    &entries[j].version_type,
                ) {
                    ch_has_update = true;
                    break;
                }
                j += 1;
            }
            if ch_has_update {
                println!("        {}", "(update available)".bright_black());
            }

            while i < entries.len() && entries[i].channel_name == *ch_name {
                let src_name = entries[i].source_name.green();
                let has_ver = entries[i].version_info.is_some();
                let has_local = entries[i].local_version.is_some();

                // Source line: name + optional inline description
                if let Some(ref d) = entries[i].instance_description
                    && !d.is_empty()
                {
                    println!("        {} {}", src_name, format!("- {d}").bright_black());
                } else {
                    println!("        {}", src_name);
                }

                println!(
                    "            {} {}",
                    "Version Type:".bold(),
                    Self::type_label(&entries[i].version_type)
                );

                if let Some(ref ver) = entries[i].version_info {
                    println!("            {} {}", "Latest Version:".bold(), ver.magenta());
                }

                if let Some(ref local) = entries[i].local_version {
                    println!("            {} {}", "Local Version:".bold(), local);
                }

                if let Some(ref check) = entries[i].last_check {
                    println!(
                        "            {} {}",
                        "Checked at:".bold(),
                        check.as_str().bright_black()
                    );
                }

                // Download URLs
                if let Some(ref urls_json) = entries[i].download_urls
                    && let Ok(entries_list) =
                        serde_json::from_str::<Vec<serde_json::Value>>(urls_json)
                {
                    for (idx, entry) in entries_list.iter().enumerate() {
                        let url = entry["url"].as_str().unwrap_or("");
                        let desc = entry["description"].as_str();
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

                i += 1;
            }
        }

        // Channels without any source configured
        for ch in &sw.channels {
            if !active_channels.contains(ch.name.as_str()) {
                if let Some(d) = ch_desc.get(ch.name.as_str()) {
                    println!(
                        "    {} {}",
                        ch.name.green(),
                        format!("- {d}").bright_black()
                    );
                } else {
                    println!("    {}", ch.name.green());
                }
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

        let mut i = 0;
        while i < entries.len() {
            let ch_name = &entries[i].channel_name;

            let mut sources = Vec::new();
            while i < entries.len() && entries[i].channel_name == *ch_name {
                let update_available = instckr_core::is_update_available(
                    entries[i].version_info.as_deref(),
                    entries[i].local_version.as_deref(),
                    &entries[i].version_type,
                );
                let mut source_obj = serde_json::json!({
                    "name": entries[i].source_name,
                    "type": entries[i].version_type,
                    "version_info": entries[i].version_info,
                    "last_check": entries[i].last_check,
                    "update_available": update_available,
                });
                if let Some(ref d) = entries[i].instance_description {
                    source_obj["description"] = serde_json::Value::String(d.clone());
                }
                if let Some(ref urls_json) = entries[i].download_urls
                    && let Ok(parsed) = serde_json::from_str::<serde_json::Value>(urls_json)
                {
                    source_obj["download_urls"] = parsed;
                }
                sources.push(source_obj);
                i += 1;
            }

            let mut ch_obj = serde_json::json!({
                "name": ch_name,
                "sources": sources,
            });
            if let Some(d) = ch_desc.get(ch_name.as_str()) {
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

        let mut entries = Self::collect_entries(&current_db, &local_db, sw)?;
        // Sort by last_check descending — channel_summary picks latest-checked for same-rank merge
        entries.sort_by(|a, b| {
            b.last_check
                .as_deref()
                .unwrap_or("")
                .cmp(a.last_check.as_deref().unwrap_or(""))
        });

        match self.format {
            ShowFormat::Text => self.output_text(sw, &entries),
            ShowFormat::JSON => self.output_json(sw, &entries),
        }

        Ok(())
    }
}
