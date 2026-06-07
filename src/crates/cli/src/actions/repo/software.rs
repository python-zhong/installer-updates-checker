use anstream::println;
use instckr_core::Runtime;
use instckr_core::RuntimeError;
use toml_edit::{Table, value};

use super::helpers;

pub fn add(runtime: &Runtime, id: &str, name: &str) -> Result<(), RuntimeError> {
    let mut doc = helpers::read_doc(runtime)?;
    let softwares = helpers::softwares_mut(&mut doc);

    if softwares.iter().any(|t| t["id"].as_str() == Some(id)) {
        return Err(RuntimeError::RepoDirError(format!(
            "software '{id}' already exists"
        )));
    }

    let mut entry = Table::new();
    entry["id"] = value(id);
    entry["name"] = value(name);

    let mut channel = Table::new();
    channel["name"] = value("stable");
    let mut channels = toml_edit::ArrayOfTables::new();
    channels.push(channel);
    entry["channels"] = toml_edit::Item::ArrayOfTables(channels);

    softwares.push(entry);
    helpers::write_doc(runtime, &doc)?;
    println!("  Added software '{id}' ('{name}') with channel 'stable'");
    Ok(())
}

pub fn modify(
    runtime: &Runtime,
    id: &str,
    new_id: Option<&str>,
    new_name: Option<&str>,
) -> Result<(), RuntimeError> {
    if new_id.is_none() && new_name.is_none() {
        return Err(RuntimeError::RepoDirError(
            "at least one of --new-id or --new-name must be provided".to_string(),
        ));
    }

    let mut doc = helpers::read_doc(runtime)?;

    // Check uniqueness if renaming
    if let Some(nid) = new_id
        && nid != id
        && doc["softwares"]
            .as_array_of_tables()
            .map(|arr| arr.iter().any(|t| t["id"].as_str() == Some(nid)))
            .unwrap_or(false)
    {
        return Err(RuntimeError::RepoDirError(format!(
            "software '{nid}' already exists"
        )));
    }

    let softwares = helpers::softwares_mut(&mut doc);
    let entry = helpers::find_software_mut(softwares, id)?;
    if let Some(nid) = new_id {
        entry["id"] = value(nid);
    }
    if let Some(nm) = new_name {
        entry["name"] = value(nm);
    }

    helpers::write_doc(runtime, &doc)
}

pub fn remove(runtime: &Runtime, id: &str) -> Result<(), RuntimeError> {
    let mut doc = helpers::read_doc(runtime)?;
    let softwares = helpers::softwares_mut(&mut doc);

    if !helpers::remove_from_array(softwares, |t| t["id"].as_str() == Some(id)) {
        return Err(RuntimeError::RepoDirError(format!(
            "software '{id}' not found"
        )));
    }
    helpers::write_doc(runtime, &doc)?;
    println!("  Removed software '{id}'");
    Ok(())
}
