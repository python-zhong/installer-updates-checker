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
                "Hint:".yellow(),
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
            "Warning:".yellow().bold(),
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
                "Hint:".cyan(),
                formatted.join(", ")
            );
        }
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
