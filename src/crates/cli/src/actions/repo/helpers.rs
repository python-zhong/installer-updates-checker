use instckr_core::Runtime;
use instckr_core::RuntimeError;
use instckr_core::{ParamType, known_param_names_for, param_type};
use toml_edit::{ArrayOfTables, DocumentMut, InlineTable, Item, Table, Value};

use super::ValueType;

pub fn read_doc(runtime: &Runtime) -> Result<DocumentMut, RuntimeError> {
    let path = runtime.repo_file_path();
    let content = std::fs::read_to_string(&path)?;
    content
        .parse::<DocumentMut>()
        .map_err(|e| RuntimeError::RepoDirError(format!("failed to parse repo.toml: {e}")))
}

pub fn write_doc(runtime: &Runtime, doc: &DocumentMut) -> Result<(), RuntimeError> {
    let path = runtime.repo_file_path();
    std::fs::write(&path, doc.to_string())?;
    Ok(())
}

pub fn softwares_mut(doc: &mut DocumentMut) -> &mut ArrayOfTables {
    doc["softwares"]
        .or_insert(Item::ArrayOfTables(ArrayOfTables::new()))
        .as_array_of_tables_mut()
        .expect("softwares key was just inserted as ArrayOfTables")
}

pub fn find_software_mut<'a>(
    array: &'a mut ArrayOfTables,
    id: &str,
) -> Result<&'a mut Table, RuntimeError> {
    let pos = array
        .iter()
        .position(|t| t["id"].as_str() == Some(id))
        .ok_or_else(|| RuntimeError::RepoDirError(format!("software '{id}' not found")))?;
    array.get_mut(pos).ok_or_else(|| {
        RuntimeError::RepoDirError(format!(
            "internal error: software '{id}' position vanished between position() and get_mut()"
        ))
    })
}

pub fn find_source_mut<'a>(
    table: &'a mut Table,
    source_type: &str,
) -> Result<&'a mut Table, RuntimeError> {
    table[source_type]
        .as_table_mut()
        .ok_or_else(|| RuntimeError::RepoDirError(format!("source '{source_type}' not found")))
}

pub fn sources_mut(entry: &mut Table) -> &mut Table {
    entry["sources"]
        .or_insert(Item::Table(Table::new()))
        .as_table_mut()
        .expect("sources key was just inserted as Table")
}

pub fn channels_mut(entry: &mut Table) -> &mut ArrayOfTables {
    entry["channels"]
        .or_insert(Item::ArrayOfTables(ArrayOfTables::new()))
        .as_array_of_tables_mut()
        .expect("channels key was just inserted as ArrayOfTables")
}

pub fn find_channel_mut<'a>(
    array: &'a mut ArrayOfTables,
    name: &str,
) -> Result<&'a mut Table, RuntimeError> {
    let pos = array
        .iter()
        .position(|t| t["name"].as_str() == Some(name))
        .ok_or_else(|| RuntimeError::RepoDirError(format!("channel '{name}' not found")))?;
    array.get_mut(pos).ok_or_else(|| {
        RuntimeError::RepoDirError(format!(
            "internal error: channel '{name}' position vanished between position() and get_mut()"
        ))
    })
}

pub fn custom_sources_mut(doc: &mut DocumentMut) -> &mut ArrayOfTables {
    doc["sources"]
        .or_insert(Item::ArrayOfTables(ArrayOfTables::new()))
        .as_array_of_tables_mut()
        .expect("sources key was just inserted as ArrayOfTables")
}

pub fn find_custom_mut<'a>(
    array: &'a mut ArrayOfTables,
    name: &str,
) -> Result<&'a mut Table, RuntimeError> {
    let pos = array
        .iter()
        .position(|t| t["name"].as_str() == Some(name))
        .ok_or_else(|| RuntimeError::RepoDirError(format!("custom source '{name}' not found")))?;
    array.get_mut(pos).ok_or_else(|| {
        RuntimeError::RepoDirError(format!(
            "internal error: custom source '{name}' position vanished between position() and get_mut()"
        ))
    })
}

pub fn config_mut(doc: &mut DocumentMut) -> &mut Table {
    doc["config"]
        .or_insert(Item::Table(Table::new()))
        .as_table_mut()
        .expect("config key was just inserted as Table")
}

pub fn remove_from_array(array: &mut ArrayOfTables, pred: impl Fn(&Table) -> bool) -> bool {
    let old = std::mem::replace(array, ArrayOfTables::new());
    let mut found = false;
    for entry in old {
        if pred(&entry) {
            found = true;
        } else {
            array.push(entry);
        }
    }
    found
}

/// Resolve a (possibly custom) source kind to its known params by
/// reading the `[[sources]]` table from a `DocumentMut`.
/// Performs a single-level lookup: custom sources must have a built-in base.
pub fn resolved_known_params(doc: &DocumentMut, kind: &str) -> Option<Vec<&'static str>> {
    if let Some(params) = known_param_names_for(kind) {
        return Some(params);
    }
    // look up custom source definition
    let sources = doc.get("sources")?.as_array_of_tables()?;
    for entry in sources {
        let name = entry.get("name")?.as_str()?;
        if name == kind {
            let base = entry.get("base")?.as_str()?;
            return known_param_names_for(base);
        }
    }
    None
}

/// Parse `key=<json_value>` — value is parsed as JSON and converted to TOML.
pub fn parse_kv_json(kv: &str) -> Result<(String, Value), RuntimeError> {
    let mut parts = kv.splitn(2, '=');
    let key = parts
        .next()
        .expect("splitn(2, '=') always yields at least one element")
        .trim()
        .to_string();
    let val_str = parts
        .next()
        .ok_or_else(|| RuntimeError::RepoDirError(format!("invalid key=value: '{kv}'")))?;
    let json: serde_json::Value = serde_json::from_str(val_str.trim())
        .map_err(|e| RuntimeError::RepoDirError(format!("invalid JSON value: {e}")))?;
    let toml_val = json_to_toml(&json)?;
    Ok((key, toml_val))
}

/// Parse `key=<bool_value>` — value is parsed as a TOML boolean.
pub fn parse_kv_bool(kv: &str) -> Result<(String, Value), RuntimeError> {
    let mut parts = kv.splitn(2, '=');
    let key = parts
        .next()
        .expect("splitn(2, '=') always yields at least one element")
        .trim()
        .to_string();
    let val_str = parts
        .next()
        .ok_or_else(|| RuntimeError::RepoDirError(format!("invalid key=value: '{kv}'")))?;
    let b: bool = val_str.trim().parse().map_err(|_| {
        RuntimeError::RepoDirError(format!("invalid boolean value: '{}'", val_str.trim()))
    })?;
    Ok((key, Value::from(b)))
}

fn parse_kv_number(kv: &str) -> Result<(String, Value), RuntimeError> {
    let mut parts = kv.splitn(2, '=');
    let key = parts
        .next()
        .expect("splitn(2, '=') always yields at least one element")
        .trim()
        .to_string();
    let val_str = parts
        .next()
        .ok_or_else(|| RuntimeError::RepoDirError(format!("invalid key=value: '{kv}'")))?;
    let trimmed = val_str.trim();
    let val = if let Ok(i) = trimmed.parse::<i64>() {
        Value::from(i)
    } else if let Ok(f) = trimmed.parse::<f64>() {
        Value::from(f)
    } else {
        return Err(RuntimeError::RepoDirError(format!(
            "invalid number value: '{}'",
            trimmed
        )));
    };
    Ok((key, val))
}

fn json_to_toml(v: &serde_json::Value) -> Result<Value, RuntimeError> {
    match v {
        serde_json::Value::Null => Err(RuntimeError::RepoDirError(
            "null values are not supported in TOML".into(),
        )),
        serde_json::Value::Bool(b) => Ok(Value::from(*b)),
        serde_json::Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Ok(Value::from(i))
            } else if let Some(f) = n.as_f64() {
                Ok(Value::from(f))
            } else {
                Err(RuntimeError::RepoDirError(format!(
                    "unsupported JSON number: {n}"
                )))
            }
        }
        serde_json::Value::String(s) => Ok(Value::from(s.as_str())),
        serde_json::Value::Array(arr) => {
            let mut tml_arr = toml_edit::Array::new();
            for item in arr {
                tml_arr.push(json_to_toml(item)?);
            }
            Ok(Value::from(tml_arr))
        }
        serde_json::Value::Object(obj) => {
            let mut table = InlineTable::new();
            for (k, v) in obj {
                table.insert(k, json_to_toml(v)?);
            }
            Ok(Value::InlineTable(table))
        }
    }
}

/// Resolve `ValueType::Auto` to a concrete type based on the param name.
/// Unknown params fall back to `ValueType::String`.
pub fn resolve_auto_type(param: &str) -> ValueType {
    match param_type(param) {
        ParamType::Bool => ValueType::Bool,
        ParamType::Json => ValueType::Json,
        ParamType::Number => ValueType::Number,
        ParamType::Array => ValueType::String,
        ParamType::String => ValueType::String,
    }
}

/// Parse `key=value` according to the given `ValueType` mode.
/// `Auto` must be pre-resolved by callers via `resolve_auto_type`.
pub fn parse_kv_typed(kv: &str, value_type: ValueType) -> Result<(String, Value), RuntimeError> {
    match value_type {
        ValueType::Auto => unreachable!("Auto must be pre-resolved before calling parse_kv_typed"),
        ValueType::String => {
            let mut parts = kv.splitn(2, '=');
            let key = parts
                .next()
                .expect("splitn(2, '=') always yields at least one element")
                .trim()
                .to_string();
            let val_str = parts
                .next()
                .ok_or_else(|| RuntimeError::RepoDirError(format!("invalid key=value: '{kv}'")))?;
            Ok((key, Value::from(val_str.trim())))
        }
        ValueType::Bool => parse_kv_bool(kv),
        ValueType::Number => parse_kv_number(kv),
        ValueType::Json => parse_kv_json(kv),
    }
}
