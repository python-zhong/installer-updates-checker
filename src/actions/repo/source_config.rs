use crate::common::RuntimeError;
use crate::runtime::Runtime;
use toml_edit::{Table, value};

use super::helpers;

pub fn add(runtime: &Runtime, source_type: &str) -> Result<(), RuntimeError> {
    let mut doc = helpers::read_doc(runtime)?;
    let config = helpers::config_mut(&mut doc);

    if config
        .iter()
        .any(|t| t["source"].as_str() == Some(source_type))
    {
        return Err(RuntimeError::RepoDirError(format!(
            "repo-level config for '{source_type}' already exists"
        )));
    }

    let mut entry = Table::new();
    entry["source"] = value(source_type);
    config.push(entry);
    helpers::write_doc(runtime, &doc)
}

pub fn remove(runtime: &Runtime, source_type: &str) -> Result<(), RuntimeError> {
    let mut doc = helpers::read_doc(runtime)?;
    let config = helpers::config_mut(&mut doc);

    if !helpers::remove_from_array(config, |t| t["source"].as_str() == Some(source_type)) {
        return Err(RuntimeError::RepoDirError(format!(
            "repo-level config for '{source_type}' not found"
        )));
    }
    helpers::write_doc(runtime, &doc)
}

pub fn set(runtime: &Runtime, source_type: &str, kv: &str) -> Result<(), RuntimeError> {
    let (key, val) = helpers::parse_kv(kv)?;
    let mut doc = helpers::read_doc(runtime)?;
    let config = helpers::config_mut(&mut doc);
    let entry = helpers::find_source_mut(config, source_type)?;
    entry["params"][&key] = toml_edit::Item::Value(val);
    helpers::write_doc(runtime, &doc)
}

pub fn unset(runtime: &Runtime, source_type: &str, key: &str) -> Result<(), RuntimeError> {
    let mut doc = helpers::read_doc(runtime)?;
    let config = helpers::config_mut(&mut doc);
    let entry = helpers::find_source_mut(config, source_type)?;
    if let Some(params) = entry["params"].as_table_mut() {
        params.remove(key);
    }
    helpers::write_doc(runtime, &doc)
}
