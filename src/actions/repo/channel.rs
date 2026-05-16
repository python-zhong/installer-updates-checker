use toml_edit::{Table, value};

use crate::common::RuntimeError;
use crate::runtime::Runtime;

use super::helpers;

pub fn add(runtime: &Runtime, id: &str, channel_name: &str) -> Result<(), RuntimeError> {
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
    channels.push(ch);
    helpers::write_doc(runtime, &doc)
}

pub fn modify(
    runtime: &Runtime,
    id: &str,
    channel_name: &str,
    new_name: Option<&str>,
) -> Result<(), RuntimeError> {
    let new_name = new_name
        .ok_or_else(|| RuntimeError::RepoDirError("--new-name must be provided".to_string()))?;

    let mut doc = helpers::read_doc(runtime)?;
    let softwares = helpers::softwares_mut(&mut doc);
    let entry = helpers::find_software_mut(softwares, id)?;
    let channels = helpers::channels_mut(entry);
    if channels
        .iter()
        .any(|t| t["name"].as_str() == Some(new_name))
    {
        return Err(RuntimeError::RepoDirError(format!(
            "channel '{new_name}' already exists in software '{id}'"
        )));
    }

    let ch = helpers::find_channel_mut(channels, channel_name)?;
    ch["name"] = value(new_name);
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
