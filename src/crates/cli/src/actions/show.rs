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
    version_type: String,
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
        let mut entries = Vec::new();
        for ch in &sw.channels {
            let mut seen = HashSet::new();
            for sk in ch.sources.keys().chain(sw.source_configs.keys()) {
                if !seen.insert(sk) {
                    continue;
                }
                let (version_info, last_check, local_version, version_type) =
                    instckr_core::db_query::fetch_source_info(
                        current_db, local_db, sw, &ch.name, sk,
                    )?;
                entries.push(SourceEntry {
                    channel_name: ch.name.clone(),
                    source_name: sk.to_string(),
                    version_info,
                    last_check,
                    local_version,
                    version_type,
                });
            }
        }
        Ok(entries)
    }

    /// Build a merge summary string for a channel given its source entries.
    fn channel_summary(ch_name: &str, entries: &[SourceEntry]) -> Option<String> {
        // Collect non-text entries, group by type, pick latest per type
        let mut by_type: Vec<(&str, &str)> = Vec::new(); // (version, type)
        let mut has_update = false;
        for e in entries {
            if e.channel_name != ch_name {
                continue;
            }
            if e.version_type == version::TYPE_TEXT {
                continue;
            }
            let v = match e.version_info.as_deref() {
                Some(v) => v,
                None => continue,
            };

            if !has_update {
                has_update = instckr_core::is_update_available(
                    Some(v),
                    e.local_version.as_deref(),
                    &e.version_type,
                );
            }

            // Update or insert in by_type
            let pos = by_type.iter().position(|(_, t)| *t == e.version_type);
            if let Some(pos) = pos {
                let (existing, _) = by_type[pos];
                if version::is_greater(v, existing, &e.version_type) {
                    by_type[pos] = (v, &e.version_type);
                }
            } else {
                by_type.push((v, &e.version_type));
            }
        }

        if by_type.is_empty() {
            None
        } else {
            let parts: Vec<String> = by_type
                .iter()
                .map(|(v, t)| format!("[{}] {}", t, v.magenta()))
                .collect();
            let mut result = parts.join(", ");
            if has_update {
                result = format!("{} {}", result, "(update available)".bright_black());
            }
            Some(result)
        }
    }

    /// Render output as colored human-readable text.
    fn output_text(&self, sw: &Software, entries: &[SourceEntry]) {
        println!("{} {} [{}]", "Name:".bold(), sw.name, sw.id.cyan());

        println!("{}", "Channels:".bold());

        let mut i = 0;
        while i < entries.len() {
            let ch_name = &entries[i].channel_name;
            println!("    {}", ch_name.green());

            // Merge summary line
            if let Some(summary) = Self::channel_summary(ch_name, entries) {
                println!("        -> {summary}");
            }

            while i < entries.len() && entries[i].channel_name == *ch_name {
                let src_name = entries[i].source_name.green();
                match &entries[i].version_info {
                    Some(ver) => {
                        let check = entries[i].last_check.as_deref().unwrap_or("unknown");
                        let update_available = instckr_core::is_update_available(
                            Some(ver.as_str()),
                            entries[i].local_version.as_deref(),
                            &entries[i].version_type,
                        );
                        let ty_label = Self::type_label(&entries[i].version_type);
                        if update_available {
                            println!(
                                "        {} ({}) {} {} {}",
                                src_name,
                                ty_label,
                                "(update available)".bright_black(),
                                ver.magenta().bold(),
                                format!("(checked at {check})").bright_black()
                            );
                        } else {
                            println!(
                                "        {} ({}): {} {}",
                                src_name,
                                ty_label,
                                ver.magenta(),
                                format!("(checked at {check})").bright_black()
                            );
                        }
                    }
                    None => {
                        let ty_label = Self::type_label(&entries[i].version_type);
                        println!(
                            "        {} ({}): {}",
                            src_name,
                            ty_label,
                            "-".bright_black()
                        );
                    }
                }
                i += 1;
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
                sources.push(serde_json::json!({
                    "name": entries[i].source_name,
                    "type": entries[i].version_type,
                    "version_info": entries[i].version_info,
                    "last_check": entries[i].last_check,
                    "update_available": update_available,
                }));
                i += 1;
            }

            channels.push(serde_json::json!({
                "name": ch_name,
                "sources": sources,
            }));
        }

        let output = serde_json::json!({
            "name": sw.name,
            "id": sw.id,
            "channels": channels,
        });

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
