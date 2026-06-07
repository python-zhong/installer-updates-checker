use std::collections::HashSet;
use std::num::NonZero;

use anstream::println;
use async_trait::async_trait;
use colored::Colorize;

use crate::actions::Action;
use crate::cli::ListFormat;
use crate::display::TableDisplayer;
use instckr_core::Runtime;
use instckr_core::RuntimeError;
use instckr_core::SoftwareInfoDB;
use instckr_core::version;
use instckr_core::{Channel, Software, SourceKind, TOMLTable};

/// The "list" subcommand: displays all configured softwares, their channels, sources, and versions.
pub struct List {
    format: ListFormat,
    include_id: Option<String>,
    include_name: Option<String>,
    only_outdated: bool,
    with_check_time: bool,
}

/// A single row of source info in the list output.
/// (version_info, last_check, local_version, version_type)
type SourceInfo = (Option<String>, Option<String>, Option<String>, String);

struct SourceEntry {
    sw_name: String,
    sw_id: String,
    channel_name: String,
    source_name: String,
    version_info: Option<String>,
    last_check: Option<String>,
    local_version: Option<String>,
    version_type: String,
}

/// A merged entry — one row per (channel, version_type).
struct MergeEntry {
    sw_name: String,
    sw_id: String,
    channel_name: String,
    source_label: String,
    version_type: String,
    version_info: Option<String>,
    last_check: Option<String>,
    local_version: Option<String>,
}

impl List {
    pub fn new(
        format: ListFormat,
        include_id: Option<String>,
        include_name: Option<String>,
        only_outdated: bool,
        with_check_time: bool,
    ) -> Self {
        Self {
            format,
            include_id,
            include_name,
            only_outdated,
            with_check_time,
        }
    }

    /// Fetch version info, last check time, local version, and version type for a single source.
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
        let version_type = Self::lookup_version_type(sw, channel_name, sk);
        // Validate that the fetched version matches the declared version type
        if let Some(info) = &current {
            version::validate_version(&info.version_info, &version_type).map_err(|e| {
                RuntimeError::InvalidValue(format!(
                    "software '{}', channel '{}', source '{}': {e}",
                    sw.id, channel_name, sk
                ))
            })?;
        }
        Ok((
            current.as_ref().map(|i| i.version_info.clone()),
            current.as_ref().map(|i| i.last_check.clone()),
            local.map(|i| i.version_info),
            version_type,
        ))
    }

    /// Look up the user-specified version type for a source.
    /// Checks channel-level params first, then software-level, falls back to
    /// a source-aware default (winget→dotted, fixed-link w/o extractor→datetime).
    fn lookup_version_type(sw: &Software, channel_name: &str, sk: &SourceKind) -> String {
        let ch_params = sw
            .channels
            .iter()
            .find(|c| c.name == channel_name)
            .and_then(|c| c.sources.get(sk));
        let sw_params = sw.source_configs.get(sk);

        // Check channel-level version-type (highest priority)
        if let Some(params) = ch_params
            && let Some(toml::Value::String(ty)) = params.get("version-type")
        {
            return ty.clone();
        }
        // Check software-level version-type
        if let Some(params) = sw_params
            && let Some(toml::Value::String(ty)) = params.get("version-type")
        {
            return ty.clone();
        }

        // Merge params for source-aware default (channel overrides software)
        let mut merged = TOMLTable::new();
        if let Some(p) = sw_params {
            merged.extend(p.iter().map(|(k, v)| (k.clone(), v.clone())));
        }
        if let Some(p) = ch_params {
            merged.extend(p.iter().map(|(k, v)| (k.clone(), v.clone())));
        }
        version::default_version_type(sk, &merged).to_string()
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

    /// Determine whether an update is available using type-aware comparison.
    fn is_update_available(
        version_info: Option<&str>,
        local_version: Option<&str>,
        version_type: &str,
    ) -> bool {
        match (version_info, local_version) {
            (Some(v), Some(l)) => version::is_greater(v, l, version_type),
            (Some(_), None) => true,
            (None, _) => false,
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
                    let (version_info, last_check, local_version, version_type) =
                        Self::fetch_source_info(current_db, local_db, sw, &ch.name, sk)?;
                    entries.push(SourceEntry {
                        sw_name: sw.name.clone(),
                        sw_id: sw.id.clone(),
                        channel_name: ch.name.clone(),
                        source_name: sk.to_string(),
                        version_info,
                        last_check,
                        local_version,
                        version_type,
                    });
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
    fn merge_entries(entries: Vec<SourceEntry>) -> Vec<MergeEntry> {
        let mut merged: Vec<MergeEntry> = Vec::new();

        // Group mergeable entries by (name, id, channel, version_type).
        // "text" types are not merged -- push individually.
        for entry in entries {
            if entry.version_type == version::TYPE_TEXT {
                merged.push(MergeEntry {
                    sw_name: entry.sw_name,
                    sw_id: entry.sw_id,
                    channel_name: entry.channel_name,
                    source_label: entry.source_name,
                    version_type: entry.version_type,
                    version_info: entry.version_info,
                    last_check: entry.last_check,
                    local_version: entry.local_version,
                });
                continue;
            }

            // Try to find an existing merge group of the same type
            let pos = merged.iter().position(|m| {
                m.sw_name == entry.sw_name
                    && m.sw_id == entry.sw_id
                    && m.channel_name == entry.channel_name
                    && m.version_type == entry.version_type
            });

            if let Some(pos) = pos {
                // Merge into existing group -- pick the latest version.
                // Clone comparison values to avoid borrow conflicts.
                let has_existing = merged[pos].version_info.is_some();
                let existing_v = merged[pos].version_info.clone().unwrap_or_default();
                let new_v = entry.version_info.clone().unwrap_or_default();
                let has_existing_local = merged[pos].local_version.is_some();
                let existing_l = merged[pos].local_version.clone().unwrap_or_default();
                let new_l = entry.local_version.clone().unwrap_or_default();

                // Pick the latest remote version
                if !new_v.is_empty()
                    && (new_v != existing_v)
                    && (!has_existing
                        || version::is_greater(&new_v, &existing_v, &entry.version_type))
                {
                    merged[pos].version_info = entry.version_info;
                    merged[pos].last_check = entry.last_check;
                    merged[pos].source_label = entry.source_name;
                }

                // Also pick the latest local version for comparison
                if !new_l.is_empty()
                    && (new_l != existing_l)
                    && (!has_existing_local
                        || version::is_greater(&new_l, &existing_l, &entry.version_type))
                {
                    merged[pos].local_version = entry.local_version;
                }
            } else {
                // First entry of this type in this channel
                merged.push(MergeEntry {
                    sw_name: entry.sw_name,
                    sw_id: entry.sw_id,
                    channel_name: entry.channel_name,
                    source_label: entry.source_name,
                    version_type: entry.version_type,
                    version_info: entry.version_info,
                    last_check: entry.last_check,
                    local_version: entry.local_version,
                });
            }
        }

        merged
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
}

// -- Table output ----------------------------------------------------------

fn output_table(entries: &[MergeEntry], with_check_time: bool) {
    let mut base_columns = vec!["Name", "ID", "Channel", "Type", "Version"];
    if with_check_time {
        base_columns.push("Checked");
    }
    let columns = base_columns.len();
    let mut displayer = TableDisplayer::new(
        NonZero::new(columns).unwrap_or_else(|| NonZero::new(1).expect("1 is non-zero")),
        1,
    );

    let header: Vec<&str> = base_columns.clone();
    let header_refs: Vec<&str> = header.to_vec();
    displayer.update_column_length(&header_refs);

    for entry in entries {
        let update_available = List::is_update_available(
            entry.version_info.as_deref(),
            entry.local_version.as_deref(),
            &entry.version_type,
        );
        let ch_label = if update_available {
            format!("{} *", entry.channel_name)
        } else {
            entry.channel_name.clone()
        };
        let check_label = entry.last_check.as_deref().unwrap_or("-");
        let row: Vec<&str> = if with_check_time {
            vec![
                entry.sw_name.as_str(),
                entry.sw_id.as_str(),
                ch_label.as_str(),
                List::type_label(&entry.version_type),
                entry.version_info.as_deref().unwrap_or("-"),
                check_label,
            ]
        } else {
            vec![
                entry.sw_name.as_str(),
                entry.sw_id.as_str(),
                ch_label.as_str(),
                List::type_label(&entry.version_type),
                entry.version_info.as_deref().unwrap_or("-"),
            ]
        };
        displayer.update_column_length(&row);
    }

    let header_colored: Vec<String> = header.iter().map(|s| s.bold().to_string()).collect();
    let header_refs: Vec<&str> = header_colored.iter().map(String::as_str).collect();
    displayer.emit_row(&header_refs, &[]);

    let mut prev_name: Option<&str> = None;
    let mut prev_id: Option<&str> = None;

    for entry in entries {
        let update_available = List::is_update_available(
            entry.version_info.as_deref(),
            entry.local_version.as_deref(),
            &entry.version_type,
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

        let channel_str = if update_available {
            format!("{} {}", entry.channel_name.green(), "*".bright_black())
        } else {
            entry.channel_name.green().to_string()
        };

        let check_str = match entry.last_check.as_deref() {
            Some(t) => t.bright_black().to_string(),
            None => "-".bright_black().to_string(),
        };

        let mut row: Vec<String> = vec![
            entry.sw_name.bold().to_string(),
            entry.sw_id.cyan().to_string(),
            channel_str,
            List::type_label(&entry.version_type).to_string(),
            version_str,
        ];
        if with_check_time {
            row.push(check_str);
        }
        let row_refs: Vec<&str> = row.iter().map(String::as_str).collect();

        let mut merged = Vec::new();
        if prev_name == Some(entry.sw_name.as_str()) && prev_id == Some(entry.sw_id.as_str()) {
            merged.push(1);
            merged.push(2);
        }
        displayer.emit_row(&row_refs, &merged);

        prev_name = Some(entry.sw_name.as_str());
        prev_id = Some(entry.sw_id.as_str());
    }

    displayer.emit_end();
}

// -- JSON output -----------------------------------------------------------

fn output_json(entries: &[MergeEntry], with_check_time: bool) {
    let mut output: Vec<serde_json::Value> = Vec::new();

    let mut i = 0;
    while i < entries.len() {
        let sw_name = &entries[i].sw_name;
        let sw_id = &entries[i].sw_id;

        let mut channels: Vec<serde_json::Value> = Vec::new();
        while i < entries.len() && entries[i].sw_name == *sw_name && entries[i].sw_id == *sw_id {
            let ch_name = &entries[i].channel_name;

            let mut types_or_sources = Vec::new();
            while i < entries.len()
                && entries[i].sw_name == *sw_name
                && entries[i].sw_id == *sw_id
                && entries[i].channel_name == *ch_name
            {
                let mut entry = serde_json::json!({
                    "type": entries[i].version_type,
                    "version_info": entries[i].version_info,
                });
                if with_check_time {
                    entry["last_check"] = serde_json::Value::String(
                        entries[i].last_check.clone().unwrap_or_default(),
                    );
                }
                types_or_sources.push(entry);
                i += 1;
            }

            channels.push(serde_json::json!({
                "name": ch_name,
                "versions": types_or_sources,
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

// -- Action impl -----------------------------------------------------------

#[async_trait]
impl Action for List {
    async fn invoke(&self, runtime: &Runtime) -> Result<(), RuntimeError> {
        let config = runtime.load_config().await?;

        let current_db = runtime.load_database("current.db")?;
        current_db.create_tables()?;

        let local_db = runtime.load_database("local.db")?;
        local_db.create_tables()?;

        let entries = self.collect_entries(&current_db, &local_db, &config.softwares)?;
        let merged = Self::merge_entries(entries);

        // Apply --only-outdated filter: keep only entries with update available
        let merged: Vec<MergeEntry> = if self.only_outdated {
            merged
                .into_iter()
                .filter(|e| {
                    Self::is_update_available(
                        e.version_info.as_deref(),
                        e.local_version.as_deref(),
                        &e.version_type,
                    )
                })
                .collect()
        } else {
            merged
        };

        match self.format {
            ListFormat::Table => output_table(&merged, self.with_check_time),
            ListFormat::JSON => output_json(&merged, self.with_check_time),
        }

        Ok(())
    }
}
