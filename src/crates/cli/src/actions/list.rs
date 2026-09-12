use anstream::print;
use anstream::println;
use async_trait::async_trait;
use colored::Colorize;

use crate::actions::Action;
use crate::cli::ListFormat;
use crate::display::build_table;
use instckr_core::Runtime;
use instckr_core::RuntimeError;

/// The "list" subcommand: displays all configured softwares, their channels, sources, and versions.
pub struct List {
    format: ListFormat,
    include_id: Option<String>,
    include_name: Option<String>,
    only_outdated: bool,
    with_check_time: bool,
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
}

/// Format the version-type label for display.
fn type_label(ty: &str) -> &str {
    match ty {
        instckr_core::TYPE_DOTTED => "dotted",
        instckr_core::TYPE_DATETIME => "datetime",
        instckr_core::TYPE_DATE => "date",
        _ => "text",
    }
}

// -- Table output ----------------------------------------------------------

fn output_table(entries: &[instckr_core::list::ListEntry], with_check_time: bool) {
    let mut base_columns = vec!["Name", "ID", "Channel", "Type", "Version"];
    if with_check_time {
        base_columns.push("Checked");
    }

    let header: Vec<String> = base_columns.iter().map(|s| s.bold().to_string()).collect();
    let mut rows: Vec<Vec<String>> = Vec::with_capacity(entries.len());

    for entry in entries {
        let update_available = instckr_core::is_update_available(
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
            type_label(&entry.version_type).to_string(),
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

fn output_json(entries: &[instckr_core::list::ListEntry], with_check_time: bool) {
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

        // Collection, merging (one row per channel+version-type) and
        // --only-outdated filtering all live in `instckr_core::list`, so the
        // CLI, the GUI and any future frontend cannot drift apart.
        let filters = instckr_core::list::ListFilters {
            include_id: self.include_id.clone(),
            include_name: self.include_name.clone(),
            only_outdated: self.only_outdated,
        };
        let merged = instckr_core::list::collect_list_entries(
            &current_db,
            &local_db,
            &config.softwares,
            &filters,
        )?;

        match self.format {
            ListFormat::Table => output_table(&merged, self.with_check_time),
            ListFormat::JSON => output_json(&merged, self.with_check_time),
        }

        Ok(())
    }
}
