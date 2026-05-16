use crate::common::RuntimeError;
use crate::runtime::Runtime;
use toml_edit::{ArrayOfTables, DocumentMut, Item, Table, Value};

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
        .unwrap()
}

pub fn find_software_mut<'a>(
    array: &'a mut ArrayOfTables,
    id: &str,
) -> Result<&'a mut Table, RuntimeError> {
    let pos = array
        .iter()
        .position(|t| t["id"].as_str() == Some(id))
        .ok_or_else(|| RuntimeError::RepoDirError(format!("software '{id}' not found")))?;
    Ok(array.get_mut(pos).unwrap())
}

pub fn find_source_mut<'a>(
    array: &'a mut ArrayOfTables,
    source_type: &str,
) -> Result<&'a mut Table, RuntimeError> {
    let pos = array
        .iter()
        .position(|t| t["source"].as_str() == Some(source_type))
        .ok_or_else(|| RuntimeError::RepoDirError(format!("source '{source_type}' not found")))?;
    Ok(array.get_mut(pos).unwrap())
}

pub fn sources_mut(entry: &mut Table) -> &mut ArrayOfTables {
    entry["sources"]
        .or_insert(Item::ArrayOfTables(ArrayOfTables::new()))
        .as_array_of_tables_mut()
        .unwrap()
}

pub fn channels_mut(entry: &mut Table) -> &mut ArrayOfTables {
    entry["channels"]
        .or_insert(Item::ArrayOfTables(ArrayOfTables::new()))
        .as_array_of_tables_mut()
        .unwrap()
}

pub fn find_channel_mut<'a>(
    array: &'a mut ArrayOfTables,
    name: &str,
) -> Result<&'a mut Table, RuntimeError> {
    let pos = array
        .iter()
        .position(|t| t["name"].as_str() == Some(name))
        .ok_or_else(|| RuntimeError::RepoDirError(format!("channel '{name}' not found")))?;
    Ok(array.get_mut(pos).unwrap())
}

pub fn costom_sources_mut(doc: &mut DocumentMut) -> &mut ArrayOfTables {
    doc["sources"]
        .or_insert(Item::ArrayOfTables(ArrayOfTables::new()))
        .as_array_of_tables_mut()
        .unwrap()
}

pub fn find_costom_mut<'a>(
    array: &'a mut ArrayOfTables,
    name: &str,
) -> Result<&'a mut Table, RuntimeError> {
    let pos = array
        .iter()
        .position(|t| t["name"].as_str() == Some(name))
        .ok_or_else(|| RuntimeError::RepoDirError(format!("custom source '{name}' not found")))?;
    Ok(array.get_mut(pos).unwrap())
}

pub fn config_mut(doc: &mut DocumentMut) -> &mut ArrayOfTables {
    doc["config"]
        .or_insert(Item::ArrayOfTables(ArrayOfTables::new()))
        .as_array_of_tables_mut()
        .unwrap()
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

pub fn infer_value(s: &str) -> Value {
    if let Ok(b) = s.parse::<bool>() {
        return Value::from(b);
    }
    if let Ok(i) = s.parse::<i64>() {
        return Value::from(i);
    }
    if let Ok(f) = s.parse::<f64>() {
        return Value::from(f);
    }
    Value::from(s.to_string())
}

pub fn parse_kv(kv: &str) -> Result<(String, Value), RuntimeError> {
    let mut parts = kv.splitn(2, '=');
    let key = parts.next().unwrap().trim().to_string();
    let val_str = parts
        .next()
        .ok_or_else(|| RuntimeError::RepoDirError(format!("invalid key=value: '{kv}'")))?;
    Ok((key, infer_value(val_str.trim())))
}
