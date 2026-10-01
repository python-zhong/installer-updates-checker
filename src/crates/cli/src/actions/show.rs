use anstream::println;
use async_trait::async_trait;
use colored::Colorize;

use crate::actions::Action;
use crate::cli::ShowFormat;
use instckr_core::show::{channel_description, channel_has_update, group_by_channel};
use instckr_core::{Runtime, RuntimeError, ShowEntry, Software, version};

/// The "show" subcommand: displays detailed info for a single software by id.
///
/// Collection and channel grouping come from `instckr_core::show`; only the text
/// and JSON renderings live here.
pub struct Show {
    id: String,
    format: ShowFormat,
}

impl Show {
    pub fn new(id: String, format: ShowFormat) -> Self {
        Self { id, format }
    }

    /// Render output as colored human-readable text.
    fn output_text(&self, sw: &Software, entries: &[ShowEntry]) {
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
            .filter_map(|ch| channel_description(ch).map(|d| (ch.name.as_str(), d)))
            .collect();

        for (ch_name, channel_entries) in group_by_channel(sw, entries) {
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
            if channel_has_update(&channel_entries) {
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
                    version::type_label(&entry.version_type)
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

    /// Render output as a JSON object.
    fn output_json(&self, sw: &Software, entries: &[ShowEntry]) {
        let ch_desc: std::collections::HashMap<&str, &str> = sw
            .channels
            .iter()
            .filter_map(|ch| ch.description.as_deref().map(|d| (ch.name.as_str(), d)))
            .collect();

        let mut channels: Vec<serde_json::Value> = Vec::new();

        for (ch_name, channel_entries) in group_by_channel(sw, entries) {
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
        let local_db = runtime.load_database("local.db")?;
        let entries = instckr_core::collect_show_entries(&current_db, &local_db, sw)?;

        match self.format {
            ShowFormat::Text => self.output_text(sw, &entries),
            ShowFormat::JSON => self.output_json(sw, &entries),
        }

        Ok(())
    }
}
