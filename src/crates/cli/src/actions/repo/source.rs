use toml_edit::{Item, Table};

use anstream::println;
use colored::Colorize;
use instckr_core::{
    Runtime, RuntimeError, known_param_names_for, param_hints_for, required_param_names_for,
};

use super::ValueType;
use super::helpers;

fn source_add_to_table(table: &mut toml_edit::Table, source_type: &str) {
    table[source_type] = Item::Table(Table::new());
}

fn source_set_in_table(
    table: &mut toml_edit::Table,
    source_type: &str,
    kv: &str,
    value_type: ValueType,
) -> Result<(), RuntimeError> {
    let effective = match value_type {
        ValueType::Auto => {
            let key = kv.split('=').next().unwrap_or("").trim();
            helpers::resolve_auto_type(key)
        }
        other => other,
    };
    let (key, val) = helpers::parse_kv_typed(kv, effective)?;
    let entry = helpers::find_source_mut(table, source_type)?;
    entry[&key] = Item::Value(val);
    Ok(())
}

fn source_unset_in_table(
    table: &mut toml_edit::Table,
    source_type: &str,
    key: &str,
) -> Result<(), RuntimeError> {
    let entry = helpers::find_source_mut(table, source_type)?;
    entry.remove(key);
    Ok(())
}

fn source_remove_from_table(
    table: &mut toml_edit::Table,
    source_type: &str,
) -> Result<(), RuntimeError> {
    if table.remove(source_type).is_none() {
        return Err(RuntimeError::RepoDirError(format!(
            "source '{source_type}' not found"
        )));
    }
    Ok(())
}

// -- Software-level sources --------------------------------------------------

pub fn software_add(runtime: &Runtime, id: &str, source_type: &str) -> Result<(), RuntimeError> {
    let mut doc = helpers::read_doc(runtime)?;
    let softwares = helpers::softwares_mut(&mut doc);
    let entry = helpers::find_software_mut(softwares, id)?;
    let sources = helpers::sources_mut(entry);
    if sources.contains_key(source_type) {
        return Err(RuntimeError::RepoDirError(format!(
            "source '{source_type}' already exists in software '{id}'"
        )));
    }
    source_add_to_table(sources, source_type);
    helpers::write_doc(runtime, &doc)?;
    warn_after_add(runtime, source_type);
    Ok(())
}

pub fn software_set(
    runtime: &Runtime,
    id: &str,
    source_type: &str,
    kv: &str,
    value_type: ValueType,
) -> Result<(), RuntimeError> {
    let mut doc = helpers::read_doc(runtime)?;
    let softwares = helpers::softwares_mut(&mut doc);
    let entry = helpers::find_software_mut(softwares, id)?;
    source_set_in_table(helpers::sources_mut(entry), source_type, kv, value_type)
        .and_then(|()| helpers::write_doc(runtime, &doc))
}

pub fn software_unset(
    runtime: &Runtime,
    id: &str,
    source_type: &str,
    key: &str,
) -> Result<(), RuntimeError> {
    let mut doc = helpers::read_doc(runtime)?;
    let softwares = helpers::softwares_mut(&mut doc);
    let entry = helpers::find_software_mut(softwares, id)?;
    source_unset_in_table(helpers::sources_mut(entry), source_type, key)?;
    helpers::write_doc(runtime, &doc)
}

pub fn software_remove(runtime: &Runtime, id: &str, source_type: &str) -> Result<(), RuntimeError> {
    let mut doc = helpers::read_doc(runtime)?;
    let softwares = helpers::softwares_mut(&mut doc);
    let entry = helpers::find_software_mut(softwares, id)?;
    source_remove_from_table(helpers::sources_mut(entry), source_type)?;
    helpers::write_doc(runtime, &doc)
}

// -- Channel-level sources ---------------------------------------------------

pub fn channel_add(
    runtime: &Runtime,
    id: &str,
    channel_name: &str,
    source_type: &str,
) -> Result<(), RuntimeError> {
    let mut doc = helpers::read_doc(runtime)?;
    let softwares = helpers::softwares_mut(&mut doc);
    let entry = helpers::find_software_mut(softwares, id)?;
    let channels = helpers::channels_mut(entry);
    let ch = helpers::find_channel_mut(channels, channel_name)?;
    let sources = helpers::sources_mut(ch);
    if sources.contains_key(source_type) {
        return Err(RuntimeError::RepoDirError(format!(
            "source '{source_type}' already exists in channel '{channel_name}' of software '{id}'"
        )));
    }
    source_add_to_table(sources, source_type);
    helpers::write_doc(runtime, &doc)?;
    warn_after_add(runtime, source_type);
    Ok(())
}

pub fn channel_set(
    runtime: &Runtime,
    id: &str,
    channel_name: &str,
    source_type: &str,
    kv: &str,
    value_type: ValueType,
) -> Result<(), RuntimeError> {
    let mut doc = helpers::read_doc(runtime)?;
    let softwares = helpers::softwares_mut(&mut doc);
    let entry = helpers::find_software_mut(softwares, id)?;
    let ch = helpers::find_channel_mut(helpers::channels_mut(entry), channel_name)?;
    source_set_in_table(helpers::sources_mut(ch), source_type, kv, value_type)?;
    helpers::write_doc(runtime, &doc)
}

pub fn channel_unset(
    runtime: &Runtime,
    id: &str,
    channel_name: &str,
    source_type: &str,
    key: &str,
) -> Result<(), RuntimeError> {
    let mut doc = helpers::read_doc(runtime)?;
    let softwares = helpers::softwares_mut(&mut doc);
    let entry = helpers::find_software_mut(softwares, id)?;
    let ch = helpers::find_channel_mut(helpers::channels_mut(entry), channel_name)?;
    source_unset_in_table(helpers::sources_mut(ch), source_type, key)?;
    helpers::write_doc(runtime, &doc)
}

/// Format a param name with its choices annotation, e.g. `type [tag|title]`.
fn fmt_param(name: &str, hints: &[instckr_core::params::ParamHint]) -> String {
    if let Some(h) = hints.iter().find(|h| h.name == name)
        && !h.choices.is_empty()
    {
        format!("{} [{}]", name, h.choices.join("|"))
    } else {
        name.to_string()
    }
}

/// Print warnings/hints about unfilled required and available optional params.
fn warn_after_add(runtime: &Runtime, source_type: &str) {
    let hints = param_hints_for(source_type);

    let Some(required) = required_param_names_for(source_type) else {
        // Custom source: fall back to showing all known params as hint.
        let Ok(doc) = helpers::read_doc(runtime) else {
            return;
        };
        let Some(params) = helpers::resolved_known_params(&doc, source_type) else {
            return;
        };
        if !params.is_empty() {
            println!(
                "{} known params for '{source_type}': {}",
                "hint:".yellow(),
                params.join(", ")
            );
        }
        return;
    };
    if !required.is_empty() {
        let formatted: Vec<_> = required
            .iter()
            .map(|n| {
                if let Some(h) = hints {
                    fmt_param(n, h)
                } else {
                    n.to_string()
                }
            })
            .collect();
        println!(
            "{} required params for '{source_type}': {}",
            "warning:".yellow().bold(),
            formatted.join(", ")
        );
    }
    // Show optional params as hint (all known minus required).
    if let Some(all) = known_param_names_for(source_type) {
        let optional: Vec<_> = all
            .iter()
            .filter(|p| !required.contains(p))
            .copied()
            .collect();
        if !optional.is_empty() {
            let formatted: Vec<_> = optional
                .iter()
                .map(|n| {
                    if let Some(h) = hints {
                        fmt_param(n, h)
                    } else {
                        n.to_string()
                    }
                })
                .collect();
            println!(
                "{} optional params for '{source_type}': {}",
                "hint:".cyan(),
                formatted.join(", ")
            );
        }
    }

    // Special hint for external-command: args/arg<n> mutual exclusivity
    if source_type == "external-command" {
        println!(
            "{} use `args = [\"cmd\", \"arg1\", ...]` (recommended) or `arg0`/`arg1`/... numbered keys (for custom source conditional params)",
            "hint:".cyan(),
        );
        println!(
            "{} they are mutually exclusive — use one or the other, not both",
            "hint:".cyan(),
        );
    }
}

pub fn channel_remove(
    runtime: &Runtime,
    id: &str,
    channel_name: &str,
    source_type: &str,
) -> Result<(), RuntimeError> {
    let mut doc = helpers::read_doc(runtime)?;
    let softwares = helpers::softwares_mut(&mut doc);
    let entry = helpers::find_software_mut(softwares, id)?;
    let ch = helpers::find_channel_mut(helpers::channels_mut(entry), channel_name)?;
    source_remove_from_table(helpers::sources_mut(ch), source_type)?;
    helpers::write_doc(runtime, &doc)
}

// -- Download URL management (channel sources only) ----------------------------

fn validate_download_args(
    url: Option<&str>,
    url_raw: Option<&str>,
    glob: Option<&str>,
    is_add: bool,
) -> Result<(), RuntimeError> {
    let count = [url.is_some(), url_raw.is_some(), glob.is_some()]
        .iter()
        .filter(|&&x| x)
        .count();
    if is_add && count != 1 {
        return Err(RuntimeError::RepoDirError(
            "exactly one of --url, --url-raw, or --glob is required".to_string(),
        ));
    }
    if !is_add && count > 1 {
        return Err(RuntimeError::RepoDirError(
            "only one of --url, --url-raw, or --glob can be specified".to_string(),
        ));
    }
    Ok(())
}

fn build_download_table(
    url: Option<&str>,
    url_raw: Option<&str>,
    glob: Option<&str>,
    prefix_type: Option<&str>,
    description: Option<&str>,
) -> toml_edit::Table {
    let mut t = toml_edit::Table::new();
    if let Some(u) = url {
        t["url"] = toml_edit::value(u);
    }
    if let Some(r) = url_raw {
        t["url-raw"] = toml_edit::value(r);
    }
    if let Some(g) = glob {
        t["glob"] = toml_edit::value(g);
    }
    if let Some(p) = prefix_type {
        t["prefix-type"] = toml_edit::value(p);
    }
    if let Some(d) = description {
        t["description"] = toml_edit::value(d);
    }
    t
}

fn download_array_mut<'a>(
    sources: &'a mut toml_edit::Table,
    source_type: &str,
) -> Result<&'a mut toml_edit::ArrayOfTables, RuntimeError> {
    let src = helpers::find_source_mut(sources, source_type)?;
    if !src.contains_key("download") {
        src["download"] = toml_edit::Item::ArrayOfTables(toml_edit::ArrayOfTables::new());
    }
    match &mut src["download"] {
        toml_edit::Item::ArrayOfTables(arr) => Ok(arr),
        _ => Err(RuntimeError::RepoDirError(
            "'download' is not an array of tables".to_string(),
        )),
    }
}

#[allow(clippy::too_many_arguments)]
pub fn download_add(
    runtime: &Runtime,
    id: &str,
    channel_name: &str,
    source_type: &str,
    url: Option<&str>,
    url_raw: Option<&str>,
    glob: Option<&str>,
    prefix_type: Option<&str>,
    description: Option<&str>,
) -> Result<(), RuntimeError> {
    validate_download_args(url, url_raw, glob, true)?;
    let mut doc = helpers::read_doc(runtime)?;
    let idx = {
        let softwares = helpers::softwares_mut(&mut doc);
        let entry = helpers::find_software_mut(softwares, id)?;
        let ch = helpers::find_channel_mut(helpers::channels_mut(entry), channel_name)?;
        let sources = helpers::sources_mut(ch);
        let arr = download_array_mut(sources, source_type)?;
        let tbl = build_download_table(url, url_raw, glob, prefix_type, description);
        arr.push(tbl);
        arr.len()
    };
    helpers::write_doc(runtime, &doc)?;
    println!(
        "{} download url #{} for {} - {} ({})",
        "Added".green().bold(),
        idx,
        id.bold(),
        channel_name.green(),
        source_type,
    );
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub fn download_modify(
    runtime: &Runtime,
    id: &str,
    channel_name: &str,
    source_type: &str,
    index: usize,
    url: Option<&str>,
    url_raw: Option<&str>,
    glob: Option<&str>,
    prefix_type: Option<&str>,
    description: Option<&str>,
) -> Result<(), RuntimeError> {
    validate_download_args(url, url_raw, glob, false)?;
    let idx = index
        .checked_sub(1)
        .ok_or_else(|| RuntimeError::RepoDirError("index must be >= 1".to_string()))?;
    let mut doc = helpers::read_doc(runtime)?;
    let softwares = helpers::softwares_mut(&mut doc);
    let entry = helpers::find_software_mut(softwares, id)?;
    let ch = helpers::find_channel_mut(helpers::channels_mut(entry), channel_name)?;
    let sources = helpers::sources_mut(ch);
    let arr = download_array_mut(sources, source_type)?;
    let total = arr.len();
    let entry = arr.get_mut(idx).ok_or_else(|| {
        RuntimeError::RepoDirError(format!(
            "download url #{index} not found (only {total} entries exist)"
        ))
    })?;
    if let Some(u) = url {
        entry["url"] = toml_edit::value(u);
        entry.remove("url-raw");
        entry.remove("glob");
    }
    if let Some(r) = url_raw {
        entry["url-raw"] = toml_edit::value(r);
        entry.remove("url");
        entry.remove("glob");
    }
    if let Some(g) = glob {
        entry["glob"] = toml_edit::value(g);
        entry.remove("url");
        entry.remove("url-raw");
    }
    if let Some(p) = prefix_type {
        entry["prefix-type"] = toml_edit::value(p);
    }
    if let Some(d) = description {
        if d.is_empty() {
            entry.remove("description");
        } else {
            entry["description"] = toml_edit::value(d);
        }
    }
    helpers::write_doc(runtime, &doc)?;
    println!(
        "{} download url #{index} for {} - {} ({})",
        "Modified".yellow().bold(),
        id.bold(),
        channel_name.green(),
        source_type,
    );
    Ok(())
}

pub fn download_remove(
    runtime: &Runtime,
    id: &str,
    channel_name: &str,
    source_type: &str,
    index: usize,
) -> Result<(), RuntimeError> {
    let idx = index
        .checked_sub(1)
        .ok_or_else(|| RuntimeError::RepoDirError("index must be >= 1".to_string()))?;
    let mut doc = helpers::read_doc(runtime)?;
    let softwares = helpers::softwares_mut(&mut doc);
    let entry = helpers::find_software_mut(softwares, id)?;
    let ch = helpers::find_channel_mut(helpers::channels_mut(entry), channel_name)?;
    let sources = helpers::sources_mut(ch);
    let arr = download_array_mut(sources, source_type)?;
    if idx >= arr.len() {
        return Err(RuntimeError::RepoDirError(format!(
            "download url #{index} not found (only {} entries exist)",
            arr.len()
        )));
    }
    arr.remove(idx);
    helpers::write_doc(runtime, &doc)?;
    println!(
        "{} download url #{index} from {} - {} ({})",
        "Removed".red().bold(),
        id.bold(),
        channel_name.green(),
        source_type,
    );
    Ok(())
}
