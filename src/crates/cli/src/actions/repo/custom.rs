use colored::Colorize;
use toml_edit::{InlineTable, Table, value};

use anstream::println;
use instckr_core::Runtime;
use instckr_core::RuntimeError;

use super::ValueType;
use super::helpers;

pub fn add(
    runtime: &Runtime,
    name: &str,
    base: &str,
    description: Option<&str>,
) -> Result<(), RuntimeError> {
    let mut doc = helpers::read_doc(runtime)?;
    let sources = helpers::custom_sources_mut(&mut doc);

    if sources.iter().any(|t| t["name"].as_str() == Some(name)) {
        return Err(RuntimeError::RepoDirError(format!(
            "custom source '{name}' already exists"
        )));
    }

    let mut entry = Table::new();
    entry["name"] = value(name);
    entry["base"] = value(base);
    if let Some(d) = description
        && !d.is_empty()
    {
        entry["description"] = value(d);
    }

    if instckr_core::param_hints_for(base).is_none() {
        return Err(RuntimeError::InvalidConfig(format!(
            "base '{base}' is not a valid built-in source type"
        )));
    }

    sources.push(entry);
    helpers::write_doc(runtime, &doc)?;
    println!(
        "{} custom source '{name}' (base: {base})",
        "Added".green().bold()
    );
    Ok(())
}

pub fn modify(
    runtime: &Runtime,
    name: &str,
    new_name: Option<&str>,
    new_base: Option<&str>,
    new_description: Option<&str>,
) -> Result<(), RuntimeError> {
    if new_name.is_none() && new_base.is_none() && new_description.is_none() {
        return Err(RuntimeError::RepoDirError(
            "at least one of --new-name, --new-base, or --description must be provided".to_string(),
        ));
    }

    let mut doc = helpers::read_doc(runtime)?;

    // Check uniqueness if renaming
    if let Some(nm) = new_name
        && nm != name
        && doc["sources"]
            .as_array_of_tables()
            .map(|arr| arr.iter().any(|t| t["name"].as_str() == Some(nm)))
            .unwrap_or(false)
    {
        return Err(RuntimeError::RepoDirError(format!(
            "custom source '{nm}' already exists"
        )));
    }

    let sources = helpers::custom_sources_mut(&mut doc);
    let entry = helpers::find_custom_mut(sources, name)?;
    if let Some(b) = new_base {
        if instckr_core::param_hints_for(b).is_none() {
            return Err(RuntimeError::InvalidConfig(format!(
                "base '{b}' is not a valid built-in source type"
            )));
        }
        entry["base"] = value(b);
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

pub fn remove(runtime: &Runtime, name: &str) -> Result<(), RuntimeError> {
    let mut doc = helpers::read_doc(runtime)?;
    let sources = helpers::custom_sources_mut(&mut doc);

    if !helpers::remove_from_array(sources, |t| t["name"].as_str() == Some(name)) {
        return Err(RuntimeError::RepoDirError(format!(
            "custom source '{name}' not found"
        )));
    }
    helpers::write_doc(runtime, &doc)?;
    println!("{} custom source '{name}'", "Removed".green().bold());
    Ok(())
}

pub fn args_add(
    runtime: &Runtime,
    name: &str,
    arg_name: &str,
    required: bool,
    description: Option<&str>,
) -> Result<(), RuntimeError> {
    let mut doc = helpers::read_doc(runtime)?;
    let sources = helpers::custom_sources_mut(&mut doc);
    let entry = helpers::find_custom_mut(sources, name)?;

    let args = entry["args"]
        .or_insert(toml_edit::Item::ArrayOfTables(
            toml_edit::ArrayOfTables::new(),
        ))
        .as_array_of_tables_mut()
        .expect("args key was just inserted as ArrayOfTables");

    if args.iter().any(|t| t["name"].as_str() == Some(arg_name)) {
        return Err(RuntimeError::RepoDirError(format!(
            "arg '{arg_name}' already exists in custom source '{name}'"
        )));
    }

    let mut a = Table::new();
    a["name"] = value(arg_name);
    a["required"] = value(required);
    if let Some(d) = description
        && !d.is_empty()
    {
        a["description"] = value(d);
    }
    args.push(a);
    helpers::write_doc(runtime, &doc)
}

pub fn args_modify(
    runtime: &Runtime,
    name: &str,
    arg_name: &str,
    required: Option<bool>,
    description: Option<&str>,
) -> Result<(), RuntimeError> {
    if required.is_none() && description.is_none() {
        return Err(RuntimeError::RepoDirError(
            "at least --required or --description must be provided".to_string(),
        ));
    }
    let mut doc = helpers::read_doc(runtime)?;
    let sources = helpers::custom_sources_mut(&mut doc);
    let entry = helpers::find_custom_mut(sources, name)?;
    let args = entry["args"]
        .as_array_of_tables_mut()
        .ok_or_else(|| RuntimeError::RepoDirError(format!("no args defined for '{name}'")))?;
    let a = args
        .iter_mut()
        .find(|t| t["name"].as_str() == Some(arg_name))
        .ok_or_else(|| {
            RuntimeError::RepoDirError(format!(
                "arg '{arg_name}' not found in custom source '{name}'"
            ))
        })?;
    if let Some(r) = required {
        a["required"] = value(r);
    }
    match description {
        Some(d) if !d.is_empty() => {
            a["description"] = value(d);
        }
        Some(_) => {
            a.remove("description");
        }
        None => {}
    }
    helpers::write_doc(runtime, &doc)
}

pub fn args_remove(runtime: &Runtime, name: &str, arg_name: &str) -> Result<(), RuntimeError> {
    let mut doc = helpers::read_doc(runtime)?;
    let sources = helpers::custom_sources_mut(&mut doc);
    let entry = helpers::find_custom_mut(sources, name)?;

    let args = entry["args"]
        .as_array_of_tables_mut()
        .ok_or_else(|| RuntimeError::RepoDirError(format!("no args defined for '{name}'")))?;

    if !helpers::remove_from_array(args, |t| t["name"].as_str() == Some(arg_name)) {
        return Err(RuntimeError::RepoDirError(format!(
            "arg '{arg_name}' not found in custom source '{name}'"
        )));
    }
    helpers::write_doc(runtime, &doc)
}

pub fn params_set(
    runtime: &Runtime,
    name: &str,
    kvs: &[String],
    value_type: ValueType,
    condition: Option<(&str, &str)>,
) -> Result<(), RuntimeError> {
    let mut doc = helpers::read_doc(runtime)?;
    let sources = helpers::custom_sources_mut(&mut doc);
    let entry = helpers::find_custom_mut(sources, name)?;

    let parsed: Vec<(String, toml_edit::Value)> = kvs
        .iter()
        .map(|kv| {
            let effective = match value_type {
                ValueType::Auto => {
                    let key = kv.split('=').next().unwrap_or("").trim();
                    helpers::resolve_auto_type(key)
                }
                other => other,
            };
            helpers::parse_kv_typed(kv, effective)
        })
        .collect::<Result<_, _>>()?;

    match condition {
        Some((arg, cond)) => {
            let if_arr = entry["params"]["if"]
                .or_insert(toml_edit::Item::ArrayOfTables(
                    toml_edit::ArrayOfTables::new(),
                ))
                .as_array_of_tables_mut()
                .expect("params.if key was just inserted as ArrayOfTables");

            let pos = if_arr.iter().position(|t| {
                t["condition"].as_str() == Some(cond) && t["arg"].as_str() == Some(arg)
            });

            let conditional = if let Some(p) = pos {
                if_arr
                    .get_mut(p)
                    .expect("pos confirmed by position() above")
            } else {
                let mut t = Table::new();
                t["condition"] = value(cond);
                t["arg"] = value(arg);
                t["params"] = value(InlineTable::new());
                if_arr.push(t);
                if_arr
                    .get_mut(if_arr.len() - 1)
                    .expect("just pushed a new entry to non-empty array")
            };

            let existing = conditional["params"]
                .as_inline_table()
                .map(|t| {
                    t.iter()
                        .map(|(k, v)| (k.to_string(), v.clone()))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();

            let mut inline = InlineTable::new();
            for (k, v) in &existing {
                inline.insert(k, v.clone());
            }
            for (k, v) in &parsed {
                inline.insert(k, v.clone());
            }
            conditional["params"] = value(inline);
        }
        None => {
            for (key, val) in &parsed {
                entry["params"][key.as_str()] = toml_edit::Item::Value(val.clone());
            }
        }
    }

    helpers::write_doc(runtime, &doc)
}

pub fn params_remove(
    runtime: &Runtime,
    name: &str,
    key: &str,
    condition: Option<(&str, &str)>,
) -> Result<(), RuntimeError> {
    let mut doc = helpers::read_doc(runtime)?;
    let sources = helpers::custom_sources_mut(&mut doc);
    let entry = helpers::find_custom_mut(sources, name)?;

    match condition {
        Some((arg, cond)) => {
            let if_arr = entry["params"]["if"]
                .as_array_of_tables_mut()
                .ok_or_else(|| {
                    RuntimeError::RepoDirError(format!(
                        "no conditional params for custom source '{name}'"
                    ))
                })?;

            let pos = if_arr
                .iter()
                .position(|t| {
                    t["condition"].as_str() == Some(cond) && t["arg"].as_str() == Some(arg)
                })
                .ok_or_else(|| {
                    RuntimeError::RepoDirError(format!(
                        "conditional (arg='{arg}', condition='{cond}') not found"
                    ))
                })?;

            let conditional = if_arr.get_mut(pos).ok_or_else(|| {
                RuntimeError::RepoDirError("internal error: conditional position vanished between position() and get_mut()".to_string())
            })?;

            // Modify inline table in-place
            if let Some(inline) = conditional["params"].as_inline_table_mut() {
                inline.remove(key);
            }

            // Remove conditional entry if params becomes empty
            let is_empty = if_arr
                .get(pos)
                .and_then(|t| t["params"].as_inline_table())
                .map(|t| t.is_empty())
                .unwrap_or(false);

            if is_empty {
                helpers::remove_from_array(if_arr, |t| {
                    t["condition"].as_str() == Some(cond) && t["arg"].as_str() == Some(arg)
                });
            }
        }
        None => {
            if let Some(params) = entry["params"].as_table_mut() {
                params.remove(key);
            }
        }
    }

    helpers::write_doc(runtime, &doc)
}
