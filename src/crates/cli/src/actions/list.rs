use std::collections::HashSet;

use anstream::print;
use anstream::println;
use async_trait::async_trait;
use colored::Colorize;

use crate::actions::Action;
use crate::cli::ListFormat;
use crate::display::build_table;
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
/// (version_info, last_check, local_version, download_urls, version_type)
type SourceInfo = (
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    String,
);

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
            description: None,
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
            local.as_ref().map(|i| i.version_info.clone()),
            current
                .as_ref()
                .and_then(|i| i.download_urls.clone())
                .or_else(|| local.as_ref().and_then(|i| i.download_urls.clone())),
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
                    let (version_info, last_check, local_version, _download_urls, version_type) =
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

                // Pick the latest remote version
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
                        }
                    }
                }

                // Also pick the latest local version for comparison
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

    let header: Vec<String> = base_columns.iter().map(|s| s.bold().to_string()).collect();
    let mut rows: Vec<Vec<String>> = Vec::with_capacity(entries.len());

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

        let mut row = vec![
            entry.sw_name.bold().to_string(),
            entry.sw_id.cyan().to_string(),
            channel_str,
            List::type_label(&entry.version_type).to_string(),
            version_str,
        ];
        if with_check_time {
            row.push(check_str);
        }
        rows.push(row);
    }

    // Build row spans: merge name (col 0) and id (col 1) across consecutive
    // rows of the same software.
    let mut row_spans = Vec::new();
    let mut group_start = 0;
    for i in 1..entries.len() {
        if entries[i].sw_name != entries[group_start].sw_name
            || entries[i].sw_id != entries[group_start].sw_id
        {
            let size = i - group_start;
            if size > 1 {
                row_spans.push((group_start, 0, size as isize));
                row_spans.push((group_start, 1, size as isize));
            }
            group_start = i;
        }
    }
    let size = entries.len() - group_start;
    if size > 1 {
        row_spans.push((group_start, 0, size as isize));
        row_spans.push((group_start, 1, size as isize));
    }

    let table = build_table(&header, &rows, &row_spans);
    print!("{table}");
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

    println!(
        "{}",
        serde_json::to_string_pretty(&output).expect("JSON serialization failed")
    );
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
