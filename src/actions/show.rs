use std::collections::HashSet;

use async_trait::async_trait;
use colored::Colorize;

use crate::actions::Action;
use crate::cli::ShowFormat;
use crate::common::RuntimeError;
use crate::database::SoftwareInfoDB;
use crate::repo::{Channel, Software, SourceConfig, SourceKind, resolve_sources};
use crate::runtime::Runtime;

/// The "show" subcommand: displays detailed info for a single software by id.
pub struct Show {
    id: String,
    format: ShowFormat,
}

/// A single source entry in the show output.
/// (version_info, last_check, local_version)
type SourceInfo = (Option<String>, Option<String>, Option<String>);

struct SourceEntry {
    channel_name: String,
    source_name: String,
    version_info: Option<String>,
    last_check: Option<String>,
    local_version: Option<String>,
}

impl Show {
    pub fn new(id: String, format: ShowFormat) -> Self {
        Self { id, format }
    }

    /// Fetch version info, last check time, and local version for a single source.
    fn fetch_source_info(
        current_db: &SoftwareInfoDB,
        local_db: &SoftwareInfoDB,
        sw: &Software,
        channel_name: &str,
        sk: &SourceKind,
    ) -> Result<SourceInfo, RuntimeError> {
        let ch = Channel {
            name: channel_name.to_string(),
            sources: Default::default(),
        };
        let current = current_db.fetch_info(sw, &ch, sk)?;
        let local = local_db.fetch_info(sw, &ch, sk)?;
        Ok((
            current.as_ref().map(|i| i.version_info.clone()),
            current.as_ref().map(|i| i.last_check.clone()),
            local.map(|i| i.version_info),
        ))
    }

    /// Determine whether an update is available by comparing version and local version.
    fn is_update_available(version_info: Option<&str>, local_version: Option<&str>) -> bool {
        match version_info {
            Some(v) => local_version != Some(v),
            None => false,
        }
    }

    /// Collect all source entries for the given software.
    fn collect_entries(
        current_db: &SoftwareInfoDB,
        local_db: &SoftwareInfoDB,
        sw: &Software,
        costom_sources: &[crate::repo::CostomSource],
        default_config: &SourceConfig,
    ) -> Result<Vec<SourceEntry>, RuntimeError> {
        let mut entries = Vec::new();
        for ch in &sw.channels {
            let resolved = resolve_sources(
                &ch.sources,
                &sw.source_configs,
                costom_sources,
                default_config,
            )?;

            let mut seen = HashSet::new();
            for sk in resolved.keys() {
                if !seen.insert(sk) {
                    continue;
                }
                let (version_info, last_check, local_version) =
                    Self::fetch_source_info(current_db, local_db, sw, &ch.name, sk)?;
                entries.push(SourceEntry {
                    channel_name: ch.name.clone(),
                    source_name: sk.to_string(),
                    version_info,
                    last_check,
                    local_version,
                });
            }
        }
        Ok(entries)
    }

    /// Render output as colored human-readable text.
    fn output_text(&self, sw: &Software, entries: &[SourceEntry]) {
        println!("{} {} [{}]", "Name:".bold(), sw.name, sw.id.cyan());

        println!("{}", "Channels:".bold());

        let mut i = 0;
        while i < entries.len() {
            let ch_name = &entries[i].channel_name;
            println!("    {}", ch_name.green());

            while i < entries.len() && entries[i].channel_name == *ch_name {
                let src_name = entries[i].source_name.green();
                match &entries[i].version_info {
                    Some(ver) => {
                        let check = entries[i].last_check.as_deref().unwrap_or("unknown");
                        let update_available = Self::is_update_available(
                            Some(ver.as_str()),
                            entries[i].local_version.as_deref(),
                        );
                        if update_available {
                            println!(
                                "        {}: {} {} {}",
                                src_name,
                                "(update available)".bright_black(),
                                ver.magenta().bold(),
                                format!("(checked at {check})").bright_black()
                            );
                        } else {
                            println!(
                                "        {}: {} {}",
                                src_name,
                                ver.magenta(),
                                format!("(checked at {check})").bright_black()
                            );
                        }
                    }
                    None => {
                        println!("        {}: {}", src_name, "-".bright_black());
                    }
                }
                i += 1;
            }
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
                let update_available = Self::is_update_available(
                    entries[i].version_info.as_deref(),
                    entries[i].local_version.as_deref(),
                );
                sources.push(serde_json::json!({
                    "name": entries[i].source_name,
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

        println!("{}", serde_json::to_string_pretty(&output).unwrap());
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
            if self.format == ShowFormat::JSON {
                println!("{{}}");
            }
            return Ok(());
        };

        let current_db = runtime.load_database("current.db")?;
        current_db.create_tables()?;

        let local_db = runtime.load_database("local.db")?;
        local_db.create_tables()?;

        let entries = Self::collect_entries(
            &current_db,
            &local_db,
            sw,
            &config.costom_sources,
            &config.default_config,
        )?;

        match self.format {
            ShowFormat::Text => self.output_text(sw, &entries),
            ShowFormat::JSON => self.output_json(sw, &entries),
        }

        Ok(())
    }
}
