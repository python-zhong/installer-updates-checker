use anstream::println;
use colored::Colorize;
use instckr_core::Runtime;
use instckr_core::RuntimeError;
use toml_edit::{Table, value};

use super::helpers;

pub fn add(
    runtime: &Runtime,
    id: &str,
    name: &str,
    description: Option<&str>,
) -> Result<(), RuntimeError> {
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
    if let Some(d) = description
        && !d.is_empty()
    {
        entry["description"] = value(d);
    }

    softwares.push(entry);
    helpers::write_doc(runtime, &doc)?;
    println!("{} software '{id}' ('{name}')", "Added".green().bold());
    println!(
        "{} use 'repo software channel add' to add a channel",
        "hint:".bold().cyan()
    );
    Ok(())
}

pub fn modify(
    runtime: &Runtime,
    id: &str,
    new_id: Option<&str>,
    new_name: Option<&str>,
    new_description: Option<&str>,
) -> Result<(), RuntimeError> {
    if new_id.is_none() && new_name.is_none() && new_description.is_none() {
        return Err(RuntimeError::RepoDirError(
            "at least one of --new-id, --new-name, or --description must be provided".to_string(),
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
    match new_description {
        Some(d) if !d.is_empty() => {
            entry["description"] = value(d);
        }
        Some(_) => {
            entry.remove("description");
        }
        None => {}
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
    println!("{} software '{id}'", "Removed".green().bold());
    Ok(())
}
