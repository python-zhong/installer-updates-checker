use toml_edit::{Item, Table};

use crate::common::RuntimeError;
use crate::runtime::Runtime;

use super::helpers;

pub fn add(runtime: &Runtime, source_type: &str) -> Result<(), RuntimeError> {
    let mut doc = helpers::read_doc(runtime)?;
    let config = helpers::config_mut(&mut doc);

    if config.contains_key(source_type) {
        return Err(RuntimeError::RepoDirError(format!(
            "repo-level config for '{source_type}' already exists"
        )));
    }

    config.insert(source_type, Item::Table(Table::new()));
    helpers::write_doc(runtime, &doc)
}

pub fn remove(runtime: &Runtime, source_type: &str) -> Result<(), RuntimeError> {
    let mut doc = helpers::read_doc(runtime)?;
    let config = helpers::config_mut(&mut doc);

    if config.remove(source_type).is_none() {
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
    entry[&key] = Item::Value(val);
    helpers::write_doc(runtime, &doc)
}

pub fn unset(runtime: &Runtime, source_type: &str, key: &str) -> Result<(), RuntimeError> {
    let mut doc = helpers::read_doc(runtime)?;
    let config = helpers::config_mut(&mut doc);
    let entry = helpers::find_source_mut(config, source_type)?;
    entry.remove(key);
    helpers::write_doc(runtime, &doc)
}
