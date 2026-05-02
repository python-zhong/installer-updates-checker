use std::collections::HashSet;
use std::num::NonZero;

use async_trait::async_trait;
use colored::Colorize;

use crate::actions::Action;
use crate::cli::ListFormat;
use crate::common::RuntimeError;
use crate::database::SoftwareInfoDB;
use crate::display::TableDisplayer;
use crate::repo::{Channel, Software, SourceKind};
use crate::runtime::Runtime;

/// The "list" subcommand: displays all configured softwares, their channels, sources, and versions.
pub struct List {
    format: ListFormat,
    include_id: Option<String>,
    include_name: Option<String>,
}

/// A single row of source info in the list output.
/// (version_info, last_check, local_version)
type SourceInfo = (Option<String>, Option<String>, Option<String>);

struct SourceEntry {
    sw_name: String,
    sw_id: String,
    channel_name: String,
    source_name: String,
    version_info: Option<String>,
    last_check: Option<String>,
    local_version: Option<String>,
}

impl List {
    pub fn new(
        format: ListFormat,
        include_id: Option<String>,
        include_name: Option<String>,
    ) -> Self {
        Self {
            format,
            include_id,
            include_name,
        }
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

    /// Check whether a software should be included based on id/name filters.
    fn should_include(&self, sw: &Software) -> bool {
        if let Some(ref id_filter) = self.include_id {
            sw.id.to_lowercase().contains(&id_filter.to_lowercase())
        } else if let Some(ref name_filter) = self.include_name {
            sw.name.to_lowercase().contains(&name_filter.to_lowercase())
        } else {
            true
        }
    }

    /// Determine whether an update is available by comparing version and local version.
    fn is_update_available(version_info: Option<&str>, local_version: Option<&str>) -> bool {
        match version_info {
            Some(v) => local_version != Some(v),
            None => false,
        }
    }

    /// Collect all source entries from the config, filtered by include rules.
    fn collect_entries(
        &self,
        current_db: &SoftwareInfoDB,
        local_db: &SoftwareInfoDB,
        softwares: &[Software],
    ) -> Result<Vec<SourceEntry>, RuntimeError> {
        let mut entries = Vec::new();
        for sw in softwares {
            if !self.should_include(sw) {
                continue;
            }
            for ch in &sw.channels {
                let mut seen = HashSet::new();
                for sk in ch.sources.keys().chain(sw.source_configs.keys()) {
                    if !seen.insert(sk) {
                        continue;
                    }
                    let (version_info, last_check, local_version) =
                        Self::fetch_source_info(current_db, local_db, sw, &ch.name, sk)?;
                    entries.push(SourceEntry {
                        sw_name: sw.name.clone(),
                        sw_id: sw.id.clone(),
                        channel_name: ch.name.clone(),
                        source_name: sk.to_string(),
                        version_info,
                        last_check,
                        local_version,
                    });
                }
            }
        }
        Ok(entries)
    }

    /// Render the entries as a table with ANSI coloring and merged cells.
    fn output_table(&self, entries: &[SourceEntry]) {
        let mut displayer = TableDisplayer::new(NonZero::new(7).unwrap(), 1);

        let header = [
            "Name",
            "ID",
            "Channel",
            "Source",
            "Version",
            "Update Available",
            "Last Check",
        ];
        let header_refs: Vec<&str> = header.to_vec();
        displayer.update_column_length(&header_refs);

        for entry in entries {
            let update_available = Self::is_update_available(
                entry.version_info.as_deref(),
                entry.local_version.as_deref(),
            );
            let row = [
                entry.sw_name.as_str(),
                entry.sw_id.as_str(),
                entry.channel_name.as_str(),
                entry.source_name.as_str(),
                entry.version_info.as_deref().unwrap_or("-"),
                if update_available { "true" } else { "false" },
                entry.last_check.as_deref().unwrap_or("-"),
            ];
            displayer.update_column_length(&row);
        }

        let header_colored: Vec<String> = header.iter().map(|s| s.bold().to_string()).collect();
        let header_refs: Vec<&str> = header_colored.iter().map(String::as_str).collect();
        displayer.emit_row(&header_refs, &[]);

        let mut prev_name: Option<&str> = None;
        let mut prev_id: Option<&str> = None;
        let mut prev_channel: Option<&str> = None;

        for entry in entries {
            let update_available = Self::is_update_available(
                entry.version_info.as_deref(),
                entry.local_version.as_deref(),
            );

            let version_str = match entry.version_info.as_deref() {
                Some(v) => {
                    if update_available {
                        v.magenta().bold().to_string()
                    } else {
                        v.magenta().to_string()
                    }
                }
                None => "-".bright_black().to_string(),
            };

            let row = [
                entry.sw_name.bold().to_string(),
                entry.sw_id.cyan().to_string(),
                entry.channel_name.green().to_string(),
                entry.source_name.green().to_string(),
                version_str,
                if update_available {
                    "true".green().to_string()
                } else {
                    "false".bright_black().to_string()
                },
                entry
                    .last_check
                    .as_deref()
                    .unwrap_or("-")
                    .bright_black()
                    .to_string(),
            ];
            let row_refs: Vec<&str> = row.iter().map(String::as_str).collect();

            let mut merged = Vec::new();
            if prev_name == Some(entry.sw_name.as_str()) && prev_id == Some(entry.sw_id.as_str()) {
                merged.push(1);
                merged.push(2);
                if prev_channel == Some(entry.channel_name.as_str()) {
                    merged.push(3);
                }
            }
            displayer.emit_row(&row_refs, &merged);

            prev_name = Some(entry.sw_name.as_str());
            prev_id = Some(entry.sw_id.as_str());
            prev_channel = Some(entry.channel_name.as_str());
        }

        displayer.emit_end();
    }

    /// Render the entries as a JSON array.
    fn output_json(&self, entries: &[SourceEntry]) {
        let mut output: Vec<serde_json::Value> = Vec::new();

        let mut i = 0;
        while i < entries.len() {
            let sw_name = &entries[i].sw_name;
            let sw_id = &entries[i].sw_id;

            let mut channels: Vec<serde_json::Value> = Vec::new();
            while i < entries.len() && entries[i].sw_name == *sw_name && entries[i].sw_id == *sw_id
            {
                let ch_name = &entries[i].channel_name;

                let mut sources = Vec::new();
                while i < entries.len()
                    && entries[i].sw_name == *sw_name
                    && entries[i].sw_id == *sw_id
                    && entries[i].channel_name == *ch_name
                {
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

            output.push(serde_json::json!({
                "name": sw_name,
                "id": sw_id,
                "channels": channels,
            }));
        }

        println!("{}", serde_json::to_string_pretty(&output).unwrap());
    }
}

#[async_trait]
impl Action for List {
    async fn invoke(&self, runtime: &Runtime) -> Result<(), RuntimeError> {
        let config = runtime.load_config().await?;

        let current_db = runtime.load_database("current.db")?;
        current_db.create_tables()?;

        let local_db = runtime.load_database("local.db")?;
        local_db.create_tables()?;

        let entries = self.collect_entries(&current_db, &local_db, &config.softwares)?;

        match self.format {
            ListFormat::Table => self.output_table(&entries),
            ListFormat::JSON => self.output_json(&entries),
        }

        Ok(())
    }
}
