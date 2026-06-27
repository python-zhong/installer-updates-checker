use toml_edit::{Table, value};

use instckr_core::Runtime;
use instckr_core::RuntimeError;

use super::helpers;

pub fn add(
    runtime: &Runtime,
    id: &str,
    channel_name: &str,
    description: Option<&str>,
) -> Result<(), RuntimeError> {
    let mut doc = helpers::read_doc(runtime)?;
    let softwares = helpers::softwares_mut(&mut doc);
    let entry = helpers::find_software_mut(softwares, id)?;
    let channels = helpers::channels_mut(entry);

    if channels
        .iter()
        .any(|t| t["name"].as_str() == Some(channel_name))
    {
        return Err(RuntimeError::RepoDirError(format!(
            "channel '{channel_name}' already exists in software '{id}'"
        )));
    }

    let mut ch = Table::new();
    ch["name"] = value(channel_name);
    if let Some(d) = description
        && !d.is_empty()
    {
        ch["description"] = value(d);
    }
    channels.push(ch);
    helpers::write_doc(runtime, &doc)
}

pub fn modify(
    runtime: &Runtime,
    id: &str,
    channel_name: &str,
    new_name: Option<&str>,
    new_description: Option<&str>,
) -> Result<(), RuntimeError> {
    if new_name.is_none() && new_description.is_none() {
        return Err(RuntimeError::RepoDirError(
            "--new-name or --description must be provided".to_string(),
        ));
    }

    let mut doc = helpers::read_doc(runtime)?;
    let softwares = helpers::softwares_mut(&mut doc);
    let entry = helpers::find_software_mut(softwares, id)?;
    let channels = helpers::channels_mut(entry);
    if let Some(nn) = new_name
        && channels.iter().any(|t| t["name"].as_str() == Some(nn))
    {
        return Err(RuntimeError::RepoDirError(format!(
            "channel '{nn}' already exists in software '{id}'"
        )));
    }

    let ch = helpers::find_channel_mut(channels, channel_name)?;
    if let Some(nn) = new_name {
        ch["name"] = value(nn);
    }
    match new_description {
        Some(d) if !d.is_empty() => {
            ch["description"] = value(d);
        }
        Some(_) => {
            ch.remove("description");
        }
        None => {}
    }
    helpers::write_doc(runtime, &doc)
}

pub fn remove(runtime: &Runtime, id: &str, channel_name: &str) -> Result<(), RuntimeError> {
    let mut doc = helpers::read_doc(runtime)?;
    let softwares = helpers::softwares_mut(&mut doc);
    let entry = helpers::find_software_mut(softwares, id)?;
    let channels = helpers::channels_mut(entry);

    if !helpers::remove_from_array(channels, |t| t["name"].as_str() == Some(channel_name)) {
        return Err(RuntimeError::RepoDirError(format!(
            "channel '{channel_name}' not found in software '{id}'"
        )));
    }
    helpers::write_doc(runtime, &doc)
}
