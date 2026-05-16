use toml_edit::{Item, Table};

use crate::common::RuntimeError;
use crate::runtime::Runtime;

use super::helpers;

fn source_add_to_table(table: &mut toml_edit::Table, source_type: &str) {
    table[source_type] = Item::Table(Table::new());
}

fn source_set_in_table(
    table: &mut toml_edit::Table,
    source_type: &str,
    kv: &str,
) -> Result<(), RuntimeError> {
    let (key, val) = helpers::parse_kv(kv)?;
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
    helpers::write_doc(runtime, &doc)
}

pub fn software_set(
    runtime: &Runtime,
    id: &str,
    source_type: &str,
    kv: &str,
) -> Result<(), RuntimeError> {
    let mut doc = helpers::read_doc(runtime)?;
    let softwares = helpers::softwares_mut(&mut doc);
    let entry = helpers::find_software_mut(softwares, id)?;
    source_set_in_table(helpers::sources_mut(entry), source_type, kv)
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
    helpers::write_doc(runtime, &doc)
}

pub fn channel_set(
    runtime: &Runtime,
    id: &str,
    channel_name: &str,
    source_type: &str,
    kv: &str,
) -> Result<(), RuntimeError> {
    let mut doc = helpers::read_doc(runtime)?;
    let softwares = helpers::softwares_mut(&mut doc);
    let entry = helpers::find_software_mut(softwares, id)?;
    let ch = helpers::find_channel_mut(helpers::channels_mut(entry), channel_name)?;
    source_set_in_table(helpers::sources_mut(ch), source_type, kv)?;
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
