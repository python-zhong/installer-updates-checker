//! Editing operations for `repo.toml`.
//!
//! Every function here is one user-visible mutation: it loads the document,
//! applies the change, validates the result, and writes it back atomically.
//!
//! These are the file-level primitives. Frontends normally call the matching
//! method on [`crate::instance::Instance`] (or on one of its handles) instead:
//! that re-reads the configuration afterwards, bumps the revision and returns a
//! fresh handle, so a long-lived process cannot keep editing a stale view. Use
//! this module directly when there is no instance — a script that only touches
//! files — with the paths from [`crate::repo_paths::RepoPaths`].
//!
//! The module also holds the two bridges a form-based frontend needs:
//!
//! * [`json_to_toml_value`] / [`params_from_json`] / [`custom_params_from_json`]
//!   turn submitted form values into TOML, honouring the declared type of each
//!   source parameter;
//! * [`doc_to_json`] renders the whole document back as the JSON a UI displays.
//!
//! Two safety properties apply to every write:
//!
//! * the rendered document is parsed before it replaces the file, so a bug in an
//!   edit can never leave a config that the rest of the program refuses to load;
//! * the new content is written to a sibling temp file and renamed, so a crash
//!   mid-write cannot truncate the user's configuration.
//!
//! Comments and formatting are preserved because edits go through
//! [`toml_edit`] rather than a serialize/reparse round trip. Reordering
//! ([`move_software`] and friends) is the one operation that has to rewrite
//! tables' document positions; it keeps each entry's *slot*, so blank lines and
//! comments around headers stay where they were.

use std::collections::{BTreeMap, HashSet};
use std::io::Write;

use serde::Serialize;
use toml_edit::{ArrayOfTables, DocumentMut, InlineTable, Item, Table, Value};

use crate::common::RuntimeError;
use crate::data::{ParamCondition, SourceKind};
use crate::params::ParamType;
use crate::repo_paths::RepoPaths;

/// How a `key=value` argument is parsed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueType {
    /// Detect the type from the parameter name, falling back to [`ValueType::String`].
    Auto,
    /// Keep the value as a string.
    String,
    /// Parse the value as a TOML boolean.
    Bool,
    /// Parse the value as JSON and convert it to TOML.
    Json,
    /// Parse the value as an integer or float.
    Number,
}

/// A download entry to add or modify.
///
/// Exactly one of `url`, `url_raw` and `glob` must be set when adding; when
/// modifying, setting one replaces the previous target and clears the others.
#[derive(Debug, Default, Clone)]
pub struct DownloadEntryOptions {
    /// Template URL with `{key}` placeholders.
    pub url: Option<String>,
    /// Literal URL, no expansion.
    pub url_raw: Option<String>,
    /// Glob pattern matching github-release assets.
    pub glob: Option<String>,
    /// Pre-computed URL prefix shortcut.
    pub prefix_type: Option<String>,
    /// Human-readable description of this download.
    pub description: Option<String>,
}

/// Selects one conditional parameter block of a custom source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConditionalParams<'a> {
    /// The custom source argument the condition tests.
    pub arg: &'a str,
    /// Whether the argument must be present or absent.
    pub condition: ParamCondition,
}

/// One argument definition of a custom source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArgDefinition {
    /// The argument name, which templates reference as `{name}`.
    pub name: String,
    /// Whether usage sites must set it.
    pub required: bool,
    /// Help text for frontends that build a form.
    pub description: Option<String>,
}

/// A custom source definition to write.
///
/// Every field except `base` is optional so the same struct serves an "add"
/// (where a base is required) and an "update" (where `None` means "leave this
/// part alone").
#[derive(Debug, Default, Clone)]
pub struct CustomSourceDefinition {
    /// Built-in base source type.
    pub base: Option<String>,
    /// Description; `Some("")` removes it.
    pub description: Option<String>,
    /// Argument definitions; `Some(vec![])` removes the `args` key.
    pub args: Option<Vec<ArgDefinition>>,
    /// Parameter templates; `Some(table)` replaces them wholesale.
    pub params: Option<Table>,
}

// ── document access ─────────────────────────────────────────────────────────

/// Read and parse `repo.toml` while preserving its formatting.
pub fn read_doc(paths: &RepoPaths) -> Result<DocumentMut, RuntimeError> {
    let path = paths.repo_file_path();
    let content = std::fs::read_to_string(&path)?;
    content
        .parse::<DocumentMut>()
        .map_err(|e| RuntimeError::RepoDirError(format!("failed to parse repo.toml: {e}")))
}

/// Validate and write `repo.toml`, replacing it atomically.
pub fn write_doc(paths: &RepoPaths, doc: &DocumentMut) -> Result<(), RuntimeError> {
    let rendered = doc.to_string();
    // Parse the rendered document before touching the file. Every write command
    // edits an already-working config, so producing something the parser rejects
    // is always a bug in the command; refusing the write keeps check/list usable
    // and surfaces the fault instead of silently corrupting repo.toml.
    crate::config::parse_config(&rendered).map_err(|e| {
        RuntimeError::RepoDirError(format!("refusing to write an invalid repo.toml: {e}"))
    })?;
    atomic_write(&paths.repo_file_path(), rendered.as_bytes())
}

/// Write `contents` to `path` without ever leaving a half-written file behind.
///
/// `std::fs::write` truncates in place, so a crash or a full disk mid-write
/// destroys the user's configuration. Writing to a sibling temp file and
/// renaming makes the swap atomic on the same filesystem.
fn atomic_write(path: &std::path::Path, contents: &[u8]) -> Result<(), RuntimeError> {
    let dir = path.parent().unwrap_or_else(|| std::path::Path::new("."));
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| "repo.toml".to_string());
    // Include the pid so two processes cannot collide on the temp name.
    let tmp = dir.join(format!(".{file_name}.{}.tmp", std::process::id()));

    let result = (|| {
        let mut file = std::fs::File::create(&tmp)?;
        file.write_all(contents)?;
        // Flush to disk before the rename, otherwise a crash can leave the
        // renamed file present but empty.
        file.sync_all()?;
        drop(file);
        std::fs::rename(&tmp, path)
    })();

    if result.is_err() {
        // Best effort: never leave the temp file lying around in the data dir.
        let _ = std::fs::remove_file(&tmp);
    }
    result.map_err(RuntimeError::from)
}

// ── table helpers ───────────────────────────────────────────────────────────

fn softwares_mut(doc: &mut DocumentMut) -> &mut ArrayOfTables {
    doc["softwares"]
        .or_insert(Item::ArrayOfTables(ArrayOfTables::new()))
        .as_array_of_tables_mut()
        .expect("softwares key was just inserted as ArrayOfTables")
}

fn find_software_mut<'a>(
    array: &'a mut ArrayOfTables,
    id: &str,
) -> Result<&'a mut Table, RuntimeError> {
    let pos = array
        .iter()
        .position(|table| table["id"].as_str() == Some(id))
        .ok_or_else(|| RuntimeError::RepoDirError(format!("software '{id}' not found")))?;
    array.get_mut(pos).ok_or_else(|| {
        RuntimeError::RepoDirError(format!(
            "internal error: software '{id}' position vanished between position() and get_mut()"
        ))
    })
}

fn channels_mut(entry: &mut Table) -> &mut ArrayOfTables {
    entry["channels"]
        .or_insert(Item::ArrayOfTables(ArrayOfTables::new()))
        .as_array_of_tables_mut()
        .expect("channels key was just inserted as ArrayOfTables")
}

fn find_channel_mut<'a>(
    array: &'a mut ArrayOfTables,
    name: &str,
) -> Result<&'a mut Table, RuntimeError> {
    let pos = array
        .iter()
        .position(|table| table["name"].as_str() == Some(name))
        .ok_or_else(|| RuntimeError::RepoDirError(format!("channel '{name}' not found")))?;
    array.get_mut(pos).ok_or_else(|| {
        RuntimeError::RepoDirError(format!(
            "internal error: channel '{name}' position vanished between position() and get_mut()"
        ))
    })
}

fn sources_mut(entry: &mut Table) -> &mut Table {
    entry["sources"]
        .or_insert(Item::Table(Table::new()))
        .as_table_mut()
        .expect("sources key was just inserted as Table")
}

fn find_source_mut<'a>(
    table: &'a mut Table,
    source_type: &str,
) -> Result<&'a mut Table, RuntimeError> {
    table[source_type]
        .as_table_mut()
        .ok_or_else(|| RuntimeError::RepoDirError(format!("source '{source_type}' not found")))
}

fn custom_sources_mut(doc: &mut DocumentMut) -> &mut ArrayOfTables {
    doc["sources"]
        .or_insert(Item::ArrayOfTables(ArrayOfTables::new()))
        .as_array_of_tables_mut()
        .expect("sources key was just inserted as ArrayOfTables")
}

fn find_custom_mut<'a>(
    array: &'a mut ArrayOfTables,
    name: &str,
) -> Result<&'a mut Table, RuntimeError> {
    let pos = array
        .iter()
        .position(|table| table["name"].as_str() == Some(name))
        .ok_or_else(|| RuntimeError::RepoDirError(format!("custom source '{name}' not found")))?;
    array.get_mut(pos).ok_or_else(|| {
        RuntimeError::RepoDirError(format!(
            "internal error: custom source '{name}' position vanished between position() and get_mut()"
        ))
    })
}

fn config_mut(doc: &mut DocumentMut) -> &mut Table {
    doc["config"]
        .or_insert(Item::Table(Table::new()))
        .as_table_mut()
        .expect("config key was just inserted as Table")
}

fn remove_from_array(array: &mut ArrayOfTables, pred: impl Fn(&Table) -> bool) -> bool {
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

// ── value parsing ───────────────────────────────────────────────────────────

/// Resolve [`ValueType::Auto`] to a concrete type based on the parameter name.
///
/// Unknown parameters fall back to [`ValueType::String`].
pub fn resolve_auto_type(param: &str) -> ValueType {
    match crate::sources::param_type(param) {
        ParamType::Bool => ValueType::Bool,
        ParamType::Json => ValueType::Json,
        ParamType::Number => ValueType::Number,
        ParamType::Array | ParamType::String => ValueType::String,
    }
}

/// Split `key=value` into its two halves, trimming the key.
fn split_kv(kv: &str) -> Result<(&str, &str), RuntimeError> {
    let mut parts = kv.splitn(2, '=');
    let key = parts
        .next()
        .expect("splitn(2, '=') always yields at least one element")
        .trim();
    let value = parts
        .next()
        .ok_or_else(|| RuntimeError::RepoDirError(format!("invalid key=value: '{kv}'")))?;
    Ok((key, value.trim()))
}

/// Parse `key=value` according to `value_type`.
pub fn parse_kv(kv: &str, value_type: ValueType) -> Result<(String, Value), RuntimeError> {
    let (key, raw) = split_kv(kv)?;
    let effective = match value_type {
        ValueType::Auto => resolve_auto_type(key),
        other => other,
    };
    let value =
        match effective {
            ValueType::Auto => unreachable!("Auto is resolved above"),
            ValueType::String => Value::from(raw),
            ValueType::Bool => Value::from(raw.parse::<bool>().map_err(|_| {
                RuntimeError::RepoDirError(format!("invalid boolean value: '{raw}'"))
            })?),
            ValueType::Number => {
                if let Ok(int) = raw.parse::<i64>() {
                    Value::from(int)
                } else if let Ok(float) = raw.parse::<f64>() {
                    Value::from(float)
                } else {
                    return Err(RuntimeError::RepoDirError(format!(
                        "invalid number value: '{raw}'"
                    )));
                }
            }
            ValueType::Json => {
                let json: serde_json::Value = serde_json::from_str(raw)
                    .map_err(|e| RuntimeError::RepoDirError(format!("invalid JSON value: {e}")))?;
                json_to_toml(&json)?
            }
        };
    Ok((key.to_string(), value))
}

fn json_to_toml(value: &serde_json::Value) -> Result<Value, RuntimeError> {
    match value {
        serde_json::Value::Null => Err(RuntimeError::RepoDirError(
            "null values are not supported in TOML".into(),
        )),
        serde_json::Value::Bool(b) => Ok(Value::from(*b)),
        serde_json::Value::Number(n) => {
            if let Some(int) = n.as_i64() {
                Ok(Value::from(int))
            } else if let Some(float) = n.as_f64() {
                Ok(Value::from(float))
            } else {
                Err(RuntimeError::RepoDirError(format!(
                    "unsupported JSON number: {n}"
                )))
            }
        }
        serde_json::Value::String(s) => Ok(Value::from(s.as_str())),
        serde_json::Value::Array(array) => {
            let mut toml_array = toml_edit::Array::new();
            for item in array {
                toml_array.push(json_to_toml(item)?);
            }
            Ok(Value::from(toml_array))
        }
        serde_json::Value::Object(object) => {
            let mut table = InlineTable::new();
            for (key, value) in object {
                table.insert(key, json_to_toml(value)?);
            }
            Ok(Value::InlineTable(table))
        }
    }
}

/// Whether `description` should be stored or removed.
///
/// An empty description means "remove the key" rather than "store an empty
/// string", so `--description ""` clears a previously set value.
fn apply_description(entry: &mut Table, description: Option<&str>) {
    match description {
        Some(text) if !text.is_empty() => {
            entry["description"] = toml_edit::value(text);
        }
        Some(_) => {
            entry.remove("description");
        }
        None => {}
    }
}

// ── JSON bridge ─────────────────────────────────────────────────────────────
//
// GUIs edit through JSON (form state), and the same document is sent back to
// the frontend as JSON to render. Both directions belong here so the type
// coercion rules are defined once.

/// Whether the core declares this parameter name for any built-in source kind.
///
/// [`crate::sources::param_type`] deliberately falls back to `String` for names
/// it does not know, so it cannot be used alone to tell "declared as a string"
/// from "unknown": treating the latter as a string would stop `arg3` or a
/// custom-source key from ever being inferred as a number.
fn is_declared_param(name: &str) -> bool {
    static NAMES: std::sync::OnceLock<std::collections::HashSet<&'static str>> =
        std::sync::OnceLock::new();
    NAMES
        .get_or_init(|| {
            crate::sources::ALL_BUILTIN_KINDS
                .iter()
                .filter_map(|kind| crate::sources::known_param_names_for(kind))
                .flatten()
                .collect()
        })
        .contains(name)
}

/// Convert a JSON value into a TOML value, honouring the *declared* type of a
/// source parameter.
///
/// GUI text inputs always arrive as JSON strings, so a naive conversion has to
/// guess the type from the text — which turned `"1"` into the integer `1` and
/// corrupted string-valued parameters whose value merely looked numeric (a
/// `version-regex` of `"1"`, for instance). The core publishes the expected
/// type per parameter, so honour it; only fall back to inference for names the
/// core does not declare (`arg<n>`, custom-source keys, header entries).
pub fn json_to_toml_value(param_name: &str, value: &serde_json::Value) -> Value {
    if let serde_json::Value::String(text) = value
        && is_declared_param(param_name)
        && crate::sources::param_type(param_name) == ParamType::String
    {
        return Value::from(text.as_str());
    }
    serde_to_toml_value(value)
}

/// Convert a JSON value into a TOML value, inferring the type from the text.
fn serde_to_toml_value(value: &serde_json::Value) -> Value {
    match value {
        serde_json::Value::String(text) => {
            if let Ok(boolean) = text.parse::<bool>() {
                Value::from(boolean)
            } else if let Ok(integer) = text.parse::<i64>() {
                Value::from(integer)
            } else if let Ok(float) = text.parse::<f64>() {
                Value::from(float)
            } else {
                Value::from(text.as_str())
            }
        }
        serde_json::Value::Number(number) => {
            if let Some(integer) = number.as_i64() {
                Value::from(integer)
            } else if let Some(float) = number.as_f64() {
                Value::from(float)
            } else {
                Value::from(value.to_string())
            }
        }
        serde_json::Value::Bool(boolean) => Value::from(*boolean),
        serde_json::Value::Object(object) => {
            let mut inline = InlineTable::new();
            for (key, item) in object {
                inline.insert(key, json_to_toml_value(key, item));
            }
            Value::InlineTable(inline)
        }
        serde_json::Value::Array(array) => {
            let array: toml_edit::Array = array
                .iter()
                .map(|item| serde_to_toml_value(item).clone())
                .collect();
            Value::from(array)
        }
        serde_json::Value::Null => Value::from(""),
    }
}

/// Whether a JSON value means "unset" and should be left out of the file.
pub fn is_empty_json_value(value: &serde_json::Value) -> bool {
    match value {
        serde_json::Value::String(text) => text.is_empty(),
        serde_json::Value::Object(object) => object.is_empty(),
        serde_json::Value::Array(array) => array.is_empty(),
        serde_json::Value::Null => true,
        _ => false,
    }
}

/// Build a source parameter table from a JSON object, skipping unset values.
pub fn params_from_json(params: &serde_json::Map<String, serde_json::Value>) -> Table {
    let mut table = Table::new();
    for (key, value) in params {
        if is_empty_json_value(value) {
            continue;
        }
        table[key.as_str()] = Item::Value(json_to_toml_value(key, value));
    }
    table
}

/// Build a custom source `params` table from a JSON object.
///
/// Distinct from [`params_from_json`] because the `if` key holds conditional
/// blocks: it is written as an array of tables so it renders as
/// `[[sources.params.if]]`, which an inline value could not express.
pub fn custom_params_from_json(params: &serde_json::Map<String, serde_json::Value>) -> Table {
    let mut table = Table::new();
    for (key, value) in params {
        if is_empty_json_value(value) {
            continue;
        }
        if key == "if" {
            let serde_json::Value::Array(conditions) = value else {
                continue;
            };
            let mut blocks = ArrayOfTables::new();
            for condition in conditions {
                let serde_json::Value::Object(fields) = condition else {
                    continue;
                };
                let mut block = Table::new();
                for (field, field_value) in fields {
                    if is_empty_json_value(field_value) {
                        continue;
                    }
                    if field == "params" {
                        let serde_json::Value::Object(params) = field_value else {
                            continue;
                        };
                        let mut inner = Table::new();
                        for (param, param_value) in params {
                            if is_empty_json_value(param_value) {
                                continue;
                            }
                            inner[param] = Item::Value(json_to_toml_value(param, param_value));
                        }
                        block["params"] = Item::Table(inner);
                    } else {
                        block[field] = Item::Value(json_to_toml_value(field, field_value));
                    }
                }
                blocks.push(block);
            }
            table["if"] = Item::ArrayOfTables(blocks);
        } else {
            table[key.as_str()] = Item::Value(json_to_toml_value(key, value));
        }
    }
    table
}

/// Convert a TOML value to JSON.
pub fn toml_value_to_json(value: &Value) -> serde_json::Value {
    match value {
        Value::String(text) => serde_json::Value::String(text.value().to_string()),
        Value::Integer(integer) => serde_json::json!(integer.value()),
        Value::Float(float) => serde_json::json!(float.value()),
        Value::Boolean(boolean) => serde_json::Value::Bool(*boolean.value()),
        Value::Datetime(datetime) => serde_json::Value::String(datetime.to_string()),
        Value::Array(array) => {
            serde_json::Value::Array(array.iter().map(toml_value_to_json).collect())
        }
        Value::InlineTable(table) => {
            let mut map = serde_json::Map::new();
            for (key, item) in table.iter() {
                map.insert(key.to_string(), toml_value_to_json(item));
            }
            serde_json::Value::Object(map)
        }
    }
}

/// Convert a TOML item (value, table or array of tables) to JSON.
pub fn toml_item_to_json(item: &Item) -> serde_json::Value {
    match item {
        Item::Value(value) => toml_value_to_json(value),
        Item::Table(table) => {
            let mut map = serde_json::Map::new();
            for (key, item) in table.iter() {
                map.insert(key.to_string(), toml_item_to_json(item));
            }
            serde_json::Value::Object(map)
        }
        Item::ArrayOfTables(array) => serde_json::Value::Array(
            array
                .iter()
                .map(|table| {
                    let mut map = serde_json::Map::new();
                    for (key, item) in table.iter() {
                        map.insert(key.to_string(), toml_item_to_json(item));
                    }
                    serde_json::Value::Object(map)
                })
                .collect(),
        ),
        _ => serde_json::Value::Null,
    }
}

/// Render a whole `repo.toml` document as JSON.
///
/// The shape is the one the GUI renders: `softwares` (with `channels` and
/// `sources`), `custom_sources`, and `config`. Keys that are absent from the
/// file are absent from the object rather than `null`, so the frontend can tell
/// "not configured" from "configured empty".
pub fn doc_to_json(doc: &DocumentMut) -> serde_json::Value {
    let mut map = serde_json::Map::new();

    if let Some(softwares) = doc
        .get("softwares")
        .and_then(|item| item.as_array_of_tables())
    {
        let list: Vec<serde_json::Value> = softwares
            .iter()
            .map(|software| {
                let mut sw = serde_json::Map::new();
                copy_str(software, "id", &mut sw);
                copy_str(software, "name", &mut sw);
                copy_str(software, "description", &mut sw);

                if let Some(channels) = software
                    .get("channels")
                    .and_then(|item| item.as_array_of_tables())
                {
                    let list: Vec<serde_json::Value> = channels
                        .iter()
                        .map(|channel| {
                            let mut ch = serde_json::Map::new();
                            copy_str(channel, "name", &mut ch);
                            copy_str(channel, "description", &mut ch);
                            if let Some(sources) = table_to_json(channel, "sources") {
                                ch.insert("sources".into(), sources);
                            }
                            serde_json::Value::Object(ch)
                        })
                        .collect();
                    sw.insert("channels".into(), serde_json::Value::Array(list));
                }
                if let Some(sources) = table_to_json(software, "sources") {
                    sw.insert("sources".into(), sources);
                }
                serde_json::Value::Object(sw)
            })
            .collect();
        map.insert("softwares".into(), serde_json::Value::Array(list));
    }

    if let Some(sources) = doc
        .get("sources")
        .and_then(|item| item.as_array_of_tables())
    {
        let list: Vec<serde_json::Value> = sources
            .iter()
            .map(|custom| {
                let mut cs = serde_json::Map::new();
                copy_str(custom, "name", &mut cs);
                copy_str(custom, "base", &mut cs);
                copy_str(custom, "description", &mut cs);
                if let Some(args) = custom
                    .get("args")
                    .and_then(|item| item.as_array_of_tables())
                {
                    let list: Vec<serde_json::Value> = args
                        .iter()
                        .map(|arg| {
                            let mut a = serde_json::Map::new();
                            copy_str(arg, "name", &mut a);
                            let required = arg
                                .get("required")
                                .and_then(|item| item.as_bool())
                                .unwrap_or(false);
                            a.insert("required".into(), serde_json::Value::Bool(required));
                            copy_str(arg, "description", &mut a);
                            serde_json::Value::Object(a)
                        })
                        .collect();
                    cs.insert("args".into(), serde_json::Value::Array(list));
                }
                if let Some(params) = table_to_json(custom, "params") {
                    cs.insert("params".into(), params);
                }
                serde_json::Value::Object(cs)
            })
            .collect();
        map.insert("custom_sources".into(), serde_json::Value::Array(list));
    }

    if let Some(config) = doc.get("config").and_then(|item| item.as_table()) {
        let mut c = serde_json::Map::new();
        for (key, item) in config.iter() {
            c.insert(key.to_string(), toml_item_to_json(item));
        }
        map.insert("config".into(), serde_json::Value::Object(c));
    }

    serde_json::Value::Object(map)
}

/// Copy a string field into a JSON object, if it is present.
fn copy_str(table: &Table, key: &str, target: &mut serde_json::Map<String, serde_json::Value>) {
    if let Some(value) = table.get(key).and_then(|item| item.as_str()) {
        target.insert(
            key.to_string(),
            serde_json::Value::String(value.to_string()),
        );
    }
}

/// Render a sub-table field as a JSON object, if it is present.
fn table_to_json(table: &Table, key: &str) -> Option<serde_json::Value> {
    let sub = table.get(key)?.as_table_like()?;
    let mut map = serde_json::Map::new();
    for (entry, item) in sub.iter() {
        map.insert(entry.to_string(), toml_item_to_json(item));
    }
    Some(serde_json::Value::Object(map))
}

// ── [config] defaults ───────────────────────────────────────────────────────

/// Add an empty repo-level default config for `source_type`.
pub fn add_config(paths: &RepoPaths, source_type: &str) -> Result<(), RuntimeError> {
    let mut doc = read_doc(paths)?;
    let config = config_mut(&mut doc);
    if config.contains_key(source_type) {
        return Err(RuntimeError::RepoDirError(format!(
            "repo-level config for '{source_type}' already exists"
        )));
    }
    config.insert(source_type, Item::Table(Table::new()));
    write_doc(paths, &doc)
}

/// Remove the repo-level default config for `source_type`.
pub fn remove_config(paths: &RepoPaths, source_type: &str) -> Result<(), RuntimeError> {
    let mut doc = read_doc(paths)?;
    if config_mut(&mut doc).remove(source_type).is_none() {
        return Err(RuntimeError::RepoDirError(format!(
            "repo-level config for '{source_type}' not found"
        )));
    }
    write_doc(paths, &doc)
}

/// Set one parameter on a repo-level default config.
pub fn set_config_param(
    paths: &RepoPaths,
    source_type: &str,
    kv: &str,
    value_type: ValueType,
) -> Result<(), RuntimeError> {
    let (key, value) = parse_kv(kv, value_type)?;
    let mut doc = read_doc(paths)?;
    let entry = find_config_source_mut(config_mut(&mut doc), source_type)?;
    entry[&key] = Item::Value(value);
    write_doc(paths, &doc)
}

/// Remove one parameter from a repo-level default config.
pub fn unset_config_param(
    paths: &RepoPaths,
    source_type: &str,
    key: &str,
) -> Result<(), RuntimeError> {
    let mut doc = read_doc(paths)?;
    let entry = find_config_source_mut(config_mut(&mut doc), source_type)?;
    entry.remove(key);
    write_doc(paths, &doc)
}

/// Replace every parameter of a repo-level default config.
///
/// Used by form-based frontends that submit the whole parameter set at once.
pub fn set_config(paths: &RepoPaths, source_type: &str, params: Table) -> Result<(), RuntimeError> {
    let mut doc = read_doc(paths)?;
    let entry = find_config_source_mut(config_mut(&mut doc), source_type)?;
    *entry = params;
    write_doc(paths, &doc)
}

fn find_config_source_mut<'a>(
    config: &'a mut Table,
    source_type: &str,
) -> Result<&'a mut Table, RuntimeError> {
    config[source_type]
        .as_table_mut()
        .ok_or_else(|| RuntimeError::RepoDirError(format!("config for '{source_type}' not found")))
}

// ── [[softwares]] ───────────────────────────────────────────────────────────

/// Add a software entry.
pub fn add_software(
    paths: &RepoPaths,
    id: &str,
    name: &str,
    description: Option<&str>,
) -> Result<(), RuntimeError> {
    let mut doc = read_doc(paths)?;
    let softwares = softwares_mut(&mut doc);
    if softwares
        .iter()
        .any(|table| table["id"].as_str() == Some(id))
    {
        return Err(RuntimeError::RepoDirError(format!(
            "software '{id}' already exists"
        )));
    }

    let mut entry = Table::new();
    entry["id"] = toml_edit::value(id);
    entry["name"] = toml_edit::value(name);
    if let Some(text) = description
        && !text.is_empty()
    {
        entry["description"] = toml_edit::value(text);
    }
    softwares.push(entry);
    write_doc(paths, &doc)
}

/// Change the id, name and/or description of a software.
///
/// At least one of the three must be provided; an empty description clears it.
pub fn modify_software(
    paths: &RepoPaths,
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

    let mut doc = read_doc(paths)?;
    if let Some(renamed) = new_id
        && renamed != id
        && doc["softwares"].as_array_of_tables().is_some_and(|array| {
            array
                .iter()
                .any(|table| table["id"].as_str() == Some(renamed))
        })
    {
        return Err(RuntimeError::RepoDirError(format!(
            "software '{renamed}' already exists"
        )));
    }

    let entry = find_software_mut(softwares_mut(&mut doc), id)?;
    if let Some(renamed) = new_id {
        entry["id"] = toml_edit::value(renamed);
    }
    if let Some(name) = new_name {
        entry["name"] = toml_edit::value(name);
    }
    apply_description(entry, new_description);
    write_doc(paths, &doc)
}

/// Remove a software entry.
pub fn remove_software(paths: &RepoPaths, id: &str) -> Result<(), RuntimeError> {
    let mut doc = read_doc(paths)?;
    if !remove_from_array(softwares_mut(&mut doc), |table| {
        table["id"].as_str() == Some(id)
    }) {
        return Err(RuntimeError::RepoDirError(format!(
            "software '{id}' not found"
        )));
    }
    write_doc(paths, &doc)
}

// ── channels ────────────────────────────────────────────────────────────────

/// Add a channel to a software.
pub fn add_channel(
    paths: &RepoPaths,
    sw_id: &str,
    channel_name: &str,
    description: Option<&str>,
) -> Result<(), RuntimeError> {
    let mut doc = read_doc(paths)?;
    let entry = find_software_mut(softwares_mut(&mut doc), sw_id)?;
    let channels = channels_mut(entry);
    if channels
        .iter()
        .any(|table| table["name"].as_str() == Some(channel_name))
    {
        return Err(RuntimeError::RepoDirError(format!(
            "channel '{channel_name}' already exists in software '{sw_id}'"
        )));
    }

    let mut channel = Table::new();
    channel["name"] = toml_edit::value(channel_name);
    if let Some(text) = description
        && !text.is_empty()
    {
        channel["description"] = toml_edit::value(text);
    }
    channels.push(channel);
    write_doc(paths, &doc)
}

/// Change the name and/or description of a channel.
pub fn modify_channel(
    paths: &RepoPaths,
    sw_id: &str,
    channel_name: &str,
    new_name: Option<&str>,
    new_description: Option<&str>,
) -> Result<(), RuntimeError> {
    if new_name.is_none() && new_description.is_none() {
        return Err(RuntimeError::RepoDirError(
            "--new-name or --description must be provided".to_string(),
        ));
    }

    let mut doc = read_doc(paths)?;
    let entry = find_software_mut(softwares_mut(&mut doc), sw_id)?;
    let channels = channels_mut(entry);
    if let Some(renamed) = new_name
        && channels
            .iter()
            .any(|table| table["name"].as_str() == Some(renamed))
    {
        return Err(RuntimeError::RepoDirError(format!(
            "channel '{renamed}' already exists in software '{sw_id}'"
        )));
    }

    let channel = find_channel_mut(channels, channel_name)?;
    if let Some(renamed) = new_name {
        channel["name"] = toml_edit::value(renamed);
    }
    apply_description(channel, new_description);
    write_doc(paths, &doc)
}

/// Remove a channel from a software.
pub fn remove_channel(
    paths: &RepoPaths,
    sw_id: &str,
    channel_name: &str,
) -> Result<(), RuntimeError> {
    let mut doc = read_doc(paths)?;
    let entry = find_software_mut(softwares_mut(&mut doc), sw_id)?;
    if !remove_from_array(channels_mut(entry), |table| {
        table["name"].as_str() == Some(channel_name)
    }) {
        return Err(RuntimeError::RepoDirError(format!(
            "channel '{channel_name}' not found in software '{sw_id}'"
        )));
    }
    write_doc(paths, &doc)
}

// ── sources on a software or channel ────────────────────────────────────────

/// How a source location is named in error messages.
fn owner_label(sw_id: &str, channel_name: Option<&str>) -> String {
    match channel_name {
        None => format!("software '{sw_id}'"),
        Some(channel) => format!("channel '{channel}' of software '{sw_id}'"),
    }
}

/// The `sources` table of a software (`channel_name` is `None`) or of one of
/// its channels.
fn source_table_mut<'a>(
    doc: &'a mut DocumentMut,
    sw_id: &str,
    channel_name: Option<&str>,
) -> Result<&'a mut Table, RuntimeError> {
    let software = find_software_mut(softwares_mut(doc), sw_id)?;
    match channel_name {
        None => Ok(sources_mut(software)),
        Some(channel) => {
            let channel = find_channel_mut(channels_mut(software), channel)?;
            Ok(sources_mut(channel))
        }
    }
}

/// Parameters that belong to a source but are not part of the form a frontend
/// submits, so a whole-parameter replacement must carry them over.
const PRESERVED_SOURCE_KEYS: &[&str] = &["download", "download-url"];

fn add_source_to(
    table: &mut Table,
    source_type: &str,
    params: Table,
    owner: &str,
) -> Result<(), RuntimeError> {
    if table.contains_key(source_type) {
        return Err(RuntimeError::RepoDirError(format!(
            "source '{source_type}' already exists in {owner}"
        )));
    }
    table[source_type] = Item::Table(params);
    Ok(())
}

fn set_source_param_in(
    table: &mut Table,
    source_type: &str,
    kv: &str,
    value_type: ValueType,
) -> Result<(), RuntimeError> {
    let (key, value) = parse_kv(kv, value_type)?;
    let entry = find_source_mut(table, source_type)?;
    entry[&key] = Item::Value(value);
    Ok(())
}

fn unset_source_param_in(
    table: &mut Table,
    source_type: &str,
    key: &str,
) -> Result<(), RuntimeError> {
    find_source_mut(table, source_type)?.remove(key);
    Ok(())
}

fn remove_source_from(table: &mut Table, source_type: &str) -> Result<(), RuntimeError> {
    if table.remove(source_type).is_none() {
        return Err(RuntimeError::RepoDirError(format!(
            "source '{source_type}' not found"
        )));
    }
    Ok(())
}

/// Add a source with its parameters.
///
/// `channel_name` selects a channel of the software; `None` adds the source at
/// the software level, which makes it the base for every channel.
pub fn add_source(
    paths: &RepoPaths,
    sw_id: &str,
    channel_name: Option<&str>,
    source_type: &str,
    params: Table,
) -> Result<(), RuntimeError> {
    let mut doc = read_doc(paths)?;
    let owner = owner_label(sw_id, channel_name);
    let sources = source_table_mut(&mut doc, sw_id, channel_name)?;
    add_source_to(sources, source_type, params, &owner)?;
    write_doc(paths, &doc)
}

/// Replace every parameter of an existing source.
///
/// Keys holding download entries are carried over from the current definition,
/// so a frontend that does not model them cannot destroy them.
pub fn set_source_params(
    paths: &RepoPaths,
    sw_id: &str,
    channel_name: Option<&str>,
    source_type: &str,
    params: Table,
) -> Result<(), RuntimeError> {
    let mut doc = read_doc(paths)?;
    let sources = source_table_mut(&mut doc, sw_id, channel_name)?;
    let entry = find_source_mut(sources, source_type)?;
    let mut replacement = params;
    for key in PRESERVED_SOURCE_KEYS {
        if let Some(item) = entry.get(key) {
            replacement.insert(key, item.clone());
        }
    }
    *entry = replacement;
    write_doc(paths, &doc)
}

/// Remove a source from a software or one of its channels.
pub fn remove_source(
    paths: &RepoPaths,
    sw_id: &str,
    channel_name: Option<&str>,
    source_type: &str,
) -> Result<(), RuntimeError> {
    let mut doc = read_doc(paths)?;
    let sources = source_table_mut(&mut doc, sw_id, channel_name)?;
    remove_source_from(sources, source_type)?;
    write_doc(paths, &doc)
}

/// Add an empty software-level source.
pub fn add_software_source(
    paths: &RepoPaths,
    sw_id: &str,
    source_type: &str,
) -> Result<(), RuntimeError> {
    add_source(paths, sw_id, None, source_type, Table::new())
}

/// Set a parameter on a software-level source.
pub fn set_software_source_param(
    paths: &RepoPaths,
    sw_id: &str,
    source_type: &str,
    kv: &str,
    value_type: ValueType,
) -> Result<(), RuntimeError> {
    let mut doc = read_doc(paths)?;
    let entry = find_software_mut(softwares_mut(&mut doc), sw_id)?;
    set_source_param_in(sources_mut(entry), source_type, kv, value_type)?;
    write_doc(paths, &doc)
}

/// Remove a parameter from a software-level source.
pub fn unset_software_source_param(
    paths: &RepoPaths,
    sw_id: &str,
    source_type: &str,
    key: &str,
) -> Result<(), RuntimeError> {
    let mut doc = read_doc(paths)?;
    let entry = find_software_mut(softwares_mut(&mut doc), sw_id)?;
    unset_source_param_in(sources_mut(entry), source_type, key)?;
    write_doc(paths, &doc)
}

/// Remove a software-level source.
pub fn remove_software_source(
    paths: &RepoPaths,
    sw_id: &str,
    source_type: &str,
) -> Result<(), RuntimeError> {
    remove_source(paths, sw_id, None, source_type)
}

fn channel_sources_mut<'a>(
    doc: &'a mut DocumentMut,
    sw_id: &str,
    channel_name: &str,
) -> Result<&'a mut Table, RuntimeError> {
    source_table_mut(doc, sw_id, Some(channel_name))
}

/// Add an empty channel-level source.
pub fn add_channel_source(
    paths: &RepoPaths,
    sw_id: &str,
    channel_name: &str,
    source_type: &str,
) -> Result<(), RuntimeError> {
    add_source(paths, sw_id, Some(channel_name), source_type, Table::new())
}

/// Set a parameter on a channel-level source.
pub fn set_channel_source_param(
    paths: &RepoPaths,
    sw_id: &str,
    channel_name: &str,
    source_type: &str,
    kv: &str,
    value_type: ValueType,
) -> Result<(), RuntimeError> {
    let mut doc = read_doc(paths)?;
    let sources = channel_sources_mut(&mut doc, sw_id, channel_name)?;
    set_source_param_in(sources, source_type, kv, value_type)?;
    write_doc(paths, &doc)
}

/// Remove a parameter from a channel-level source.
pub fn unset_channel_source_param(
    paths: &RepoPaths,
    sw_id: &str,
    channel_name: &str,
    source_type: &str,
    key: &str,
) -> Result<(), RuntimeError> {
    let mut doc = read_doc(paths)?;
    let sources = channel_sources_mut(&mut doc, sw_id, channel_name)?;
    unset_source_param_in(sources, source_type, key)?;
    write_doc(paths, &doc)
}

/// Remove a channel-level source.
pub fn remove_channel_source(
    paths: &RepoPaths,
    sw_id: &str,
    channel_name: &str,
    source_type: &str,
) -> Result<(), RuntimeError> {
    remove_source(paths, sw_id, Some(channel_name), source_type)
}

// ── download entries (channel sources only) ─────────────────────────────────

fn validate_download_options(
    options: &DownloadEntryOptions,
    is_add: bool,
) -> Result<(), RuntimeError> {
    let count = [
        options.url.is_some(),
        options.url_raw.is_some(),
        options.glob.is_some(),
    ]
    .iter()
    .filter(|&&present| present)
    .count();
    if is_add && count != 1 {
        return Err(RuntimeError::RepoDirError(
            "exactly one of url, url-raw, or glob is required".to_string(),
        ));
    }
    if !is_add && count > 1 {
        return Err(RuntimeError::RepoDirError(
            "only one of url, url-raw, or glob can be specified".to_string(),
        ));
    }
    Ok(())
}

fn build_download_table(options: &DownloadEntryOptions) -> Table {
    let mut table = Table::new();
    if let Some(url) = &options.url {
        table["url"] = toml_edit::value(url.as_str());
    }
    if let Some(url) = &options.url_raw {
        table["url-raw"] = toml_edit::value(url.as_str());
    }
    if let Some(glob) = &options.glob {
        table["glob"] = toml_edit::value(glob.as_str());
    }
    if let Some(prefix) = &options.prefix_type {
        table["prefix-type"] = toml_edit::value(prefix.as_str());
    }
    if let Some(description) = &options.description {
        table["description"] = toml_edit::value(description.as_str());
    }
    table
}

fn download_array_mut<'a>(
    sources: &'a mut Table,
    source_type: &str,
) -> Result<&'a mut ArrayOfTables, RuntimeError> {
    let source = find_source_mut(sources, source_type)?;
    if !source.contains_key("download") {
        source["download"] = Item::ArrayOfTables(ArrayOfTables::new());
    }
    match &mut source["download"] {
        Item::ArrayOfTables(array) => Ok(array),
        _ => Err(RuntimeError::RepoDirError(
            "'download' is not an array of tables".to_string(),
        )),
    }
}

/// Append a download entry to a channel-level source and return its 1-based index.
pub fn add_download_entry(
    paths: &RepoPaths,
    sw_id: &str,
    channel_name: &str,
    source_type: &str,
    options: &DownloadEntryOptions,
) -> Result<usize, RuntimeError> {
    validate_download_options(options, true)?;
    let mut doc = read_doc(paths)?;
    let index = {
        let sources = channel_sources_mut(&mut doc, sw_id, channel_name)?;
        let array = download_array_mut(sources, source_type)?;
        array.push(build_download_table(options));
        array.len()
    };
    write_doc(paths, &doc)?;
    Ok(index)
}

/// Replace the target of the download entry at 1-based `index`.
///
/// Setting `url`, `url_raw` or `glob` clears whichever of the other two was
/// previously set, so an entry always has exactly one target.
pub fn modify_download_entry(
    paths: &RepoPaths,
    sw_id: &str,
    channel_name: &str,
    source_type: &str,
    index: usize,
    options: &DownloadEntryOptions,
) -> Result<(), RuntimeError> {
    validate_download_options(options, false)?;
    let position = index
        .checked_sub(1)
        .ok_or_else(|| RuntimeError::RepoDirError("index must be >= 1".to_string()))?;

    let mut doc = read_doc(paths)?;
    let sources = channel_sources_mut(&mut doc, sw_id, channel_name)?;
    let array = download_array_mut(sources, source_type)?;
    let total = array.len();
    let entry = array.get_mut(position).ok_or_else(|| {
        RuntimeError::RepoDirError(format!(
            "download url #{index} not found (only {total} entries exist)"
        ))
    })?;

    if let Some(url) = &options.url {
        entry["url"] = toml_edit::value(url.as_str());
        entry.remove("url-raw");
        entry.remove("glob");
    }
    if let Some(url) = &options.url_raw {
        entry["url-raw"] = toml_edit::value(url.as_str());
        entry.remove("url");
        entry.remove("glob");
    }
    if let Some(glob) = &options.glob {
        entry["glob"] = toml_edit::value(glob.as_str());
        entry.remove("url");
        entry.remove("url-raw");
    }
    if let Some(prefix) = &options.prefix_type {
        entry["prefix-type"] = toml_edit::value(prefix.as_str());
    }
    apply_description(entry, options.description.as_deref());
    write_doc(paths, &doc)
}

/// Remove the download entry at 1-based `index`.
pub fn remove_download_entry(
    paths: &RepoPaths,
    sw_id: &str,
    channel_name: &str,
    source_type: &str,
    index: usize,
) -> Result<(), RuntimeError> {
    let position = index
        .checked_sub(1)
        .ok_or_else(|| RuntimeError::RepoDirError("index must be >= 1".to_string()))?;

    let mut doc = read_doc(paths)?;
    let sources = channel_sources_mut(&mut doc, sw_id, channel_name)?;
    let array = download_array_mut(sources, source_type)?;
    if position >= array.len() {
        return Err(RuntimeError::RepoDirError(format!(
            "download url #{index} not found (only {} entries exist)",
            array.len()
        )));
    }
    array.remove(position);
    write_doc(paths, &doc)
}

/// Replace every download entry of a channel-level source.
///
/// The bulk counterpart of [`add_download_entry`], for form-based frontends
/// that submit the whole list at once. An empty `entries` removes the
/// `download` key entirely.
pub fn set_download_entries(
    paths: &RepoPaths,
    sw_id: &str,
    channel_name: &str,
    source_type: &str,
    entries: &[DownloadEntryOptions],
) -> Result<(), RuntimeError> {
    for options in entries {
        validate_download_options(options, true)?;
    }

    let mut doc = read_doc(paths)?;
    let sources = channel_sources_mut(&mut doc, sw_id, channel_name)?;
    let source = sources[source_type]
        .or_insert(Item::Table(Table::new()))
        .as_table_mut()
        .ok_or_else(|| {
            RuntimeError::RepoDirError(format!("source '{source_type}' is not a table"))
        })?;

    source.remove("download");
    if entries.is_empty() {
        return write_doc(paths, &doc);
    }

    let mut array = ArrayOfTables::new();
    for options in entries {
        let mut table = build_download_table(options);
        // Empty optional strings are "unset", not "set to empty".
        for key in ["prefix-type", "description"] {
            if table
                .get(key)
                .and_then(|item| item.as_str())
                .is_some_and(str::is_empty)
            {
                table.remove(key);
            }
        }
        array.push(table);
    }
    source["download"] = Item::ArrayOfTables(array);
    write_doc(paths, &doc)
}

// ── [[sources]] custom sources ──────────────────────────────────────────────

/// The built-in base type of a custom source defined in `repo.toml`.
///
/// Returns `Ok(None)` when no custom source with that name exists.
pub fn custom_source_base(
    paths: &RepoPaths,
    name: &str,
) -> Result<Option<SourceKind>, RuntimeError> {
    let doc = read_doc(paths)?;
    let Some(sources) = doc
        .get("sources")
        .and_then(|item| item.as_array_of_tables())
    else {
        return Ok(None);
    };
    for entry in sources {
        if entry.get("name").and_then(|item| item.as_str()) != Some(name) {
            continue;
        }
        let Some(base) = entry.get("base").and_then(|item| item.as_str()) else {
            return Ok(None);
        };
        // Unknown names parse as `SourceKind::Custom`, which is exactly the
        // "not a built-in base" answer.
        return Ok(Some(SourceKind::parse_name(base)));
    }
    Ok(None)
}

/// Add a custom source definition.
///
/// The base must be a built-in source type: a custom source built on another
/// custom source cannot be resolved.
pub fn add_custom_source(
    paths: &RepoPaths,
    name: &str,
    definition: CustomSourceDefinition,
) -> Result<(), RuntimeError> {
    let base = definition.base.clone().ok_or_else(|| {
        RuntimeError::InvalidConfig("a custom source needs a base source type".to_string())
    })?;
    validate_custom_base(&base)?;

    let mut doc = read_doc(paths)?;
    let sources = custom_sources_mut(&mut doc);
    if sources
        .iter()
        .any(|table| table["name"].as_str() == Some(name))
    {
        return Err(RuntimeError::RepoDirError(format!(
            "custom source '{name}' already exists"
        )));
    }

    let mut entry = Table::new();
    entry["name"] = toml_edit::value(name);
    entry["base"] = toml_edit::value(base.as_str());
    apply_description(&mut entry, definition.description.as_deref());
    // `params` is a required field of the config schema, so it must exist even
    // when the source defines no templates yet. It is a real table rather than
    // an inline one because `params.if` is an array of tables, which an inline
    // table cannot hold.
    entry["params"] = Item::Table(definition.params.unwrap_or_default());
    if let Some(args) = definition.args.as_deref() {
        write_arg_definitions(&mut entry, args);
    }
    sources.push(entry);
    write_doc(paths, &doc)
}

/// Change a custom source definition, optionally renaming it.
///
/// `definition.base`, `description`, `args` and `params` each behave as
/// documented on [`CustomSourceDefinition`]: `None` leaves that part alone.
/// A rename rewrites every software-level and channel-level source that
/// referenced the old name.
pub fn update_custom_source(
    paths: &RepoPaths,
    name: &str,
    new_name: Option<&str>,
    definition: CustomSourceDefinition,
) -> Result<(), RuntimeError> {
    if new_name.is_none()
        && definition.base.is_none()
        && definition.description.is_none()
        && definition.args.is_none()
        && definition.params.is_none()
    {
        return Err(RuntimeError::RepoDirError(
            "nothing to update: provide a new name, base, description, args or params".to_string(),
        ));
    }
    if let Some(base) = definition.base.as_deref() {
        validate_custom_base(base)?;
    }

    let mut doc = read_doc(paths)?;
    let renaming = new_name.is_some_and(|renamed| renamed != name);
    if let Some(renamed) = new_name.filter(|_| renaming)
        && doc["sources"].as_array_of_tables().is_some_and(|array| {
            array
                .iter()
                .any(|table| table["name"].as_str() == Some(renamed))
        })
    {
        return Err(RuntimeError::RepoDirError(format!(
            "custom source '{renamed}' already exists"
        )));
    }

    {
        let entry = find_custom_mut(custom_sources_mut(&mut doc), name)?;
        if renaming && let Some(renamed) = new_name {
            entry["name"] = toml_edit::value(renamed);
        }
        if let Some(base) = definition.base.as_deref() {
            entry["base"] = toml_edit::value(base);
        }
        apply_description(entry, definition.description.as_deref());
        if let Some(args) = definition.args.as_deref() {
            write_arg_definitions(entry, args);
        }
        if let Some(params) = definition.params {
            entry["params"] = Item::Table(params);
        }
    }

    if renaming && let Some(renamed) = new_name {
        rename_source_kind_in_softwares(&mut doc, name, renamed);
    }
    write_doc(paths, &doc)
}

/// The names of the softwares that reference a custom source.
///
/// Frontends use this to refuse a deletion that would leave dangling
/// references; the core itself does not block the removal.
pub fn custom_source_used_by(paths: &RepoPaths, name: &str) -> Result<Vec<String>, RuntimeError> {
    let doc = read_doc(paths)?;
    let mut users = Vec::new();
    let Some(softwares) = doc
        .get("softwares")
        .and_then(|item| item.as_array_of_tables())
    else {
        return Ok(users);
    };
    for software in softwares {
        let Some(software_name) = software.get("name").and_then(|item| item.as_str()) else {
            continue;
        };
        let software_uses = software
            .get("sources")
            .and_then(|item| item.as_table())
            .is_some_and(|sources| sources.contains_key(name));
        let channel_uses = software
            .get("channels")
            .and_then(|item| item.as_array_of_tables())
            .is_some_and(|channels| {
                channels.iter().any(|channel| {
                    channel
                        .get("sources")
                        .and_then(|item| item.as_table())
                        .is_some_and(|sources| sources.contains_key(name))
                })
            });
        if software_uses || channel_uses {
            users.push(software_name.to_string());
        }
    }
    Ok(users)
}

/// Reject a base type that is not built-in.
fn validate_custom_base(base: &str) -> Result<(), RuntimeError> {
    if crate::sources::param_hints_for(base).is_none() {
        return Err(RuntimeError::InvalidConfig(format!(
            "base '{base}' is not a valid built-in source type"
        )));
    }
    Ok(())
}

/// Replace (or clear) the `args` array of a custom source.
fn write_arg_definitions(entry: &mut Table, args: &[ArgDefinition]) {
    entry.remove("args");
    if args.is_empty() {
        return;
    }
    let mut array = ArrayOfTables::new();
    for arg in args {
        let mut table = Table::new();
        table["name"] = toml_edit::value(arg.name.as_str());
        table["required"] = toml_edit::value(arg.required);
        apply_description(&mut table, arg.description.as_deref());
        array.push(table);
    }
    entry["args"] = Item::ArrayOfTables(array);
}

/// Rename a source-kind key in every software-level and channel-level source.
fn rename_source_kind_in_softwares(doc: &mut DocumentMut, old: &str, new: &str) {
    let Some(softwares) = doc
        .get_mut("softwares")
        .and_then(|item| item.as_array_of_tables_mut())
    else {
        return;
    };
    for software in softwares.iter_mut() {
        if let Some(sources) = software
            .get_mut("sources")
            .and_then(|item| item.as_table_mut())
            && let Some(value) = sources.remove(old)
        {
            sources[new] = value;
        }
        if let Some(channels) = software
            .get_mut("channels")
            .and_then(|item| item.as_array_of_tables_mut())
        {
            for channel in channels.iter_mut() {
                if let Some(sources) = channel
                    .get_mut("sources")
                    .and_then(|item| item.as_table_mut())
                    && let Some(value) = sources.remove(old)
                {
                    sources[new] = value;
                }
            }
        }
    }
}

/// Remove a custom source definition.
pub fn remove_custom_source(paths: &RepoPaths, name: &str) -> Result<(), RuntimeError> {
    let mut doc = read_doc(paths)?;
    if !remove_from_array(custom_sources_mut(&mut doc), |table| {
        table["name"].as_str() == Some(name)
    }) {
        return Err(RuntimeError::RepoDirError(format!(
            "custom source '{name}' not found"
        )));
    }
    write_doc(paths, &doc)
}

/// The `args` array of a custom source, created if it does not exist yet.
fn custom_args_mut(entry: &mut Table) -> &mut ArrayOfTables {
    entry["args"]
        .or_insert(Item::ArrayOfTables(ArrayOfTables::new()))
        .as_array_of_tables_mut()
        .expect("args key was just inserted as ArrayOfTables")
}

/// The `args` array of a custom source that must already define arguments.
fn find_custom_args_mut<'a>(
    entry: &'a mut Table,
    name: &str,
) -> Result<&'a mut ArrayOfTables, RuntimeError> {
    entry["args"]
        .as_array_of_tables_mut()
        .ok_or_else(|| RuntimeError::RepoDirError(format!("no args defined for '{name}'")))
}

/// Add an argument definition to a custom source.
pub fn add_custom_arg(
    paths: &RepoPaths,
    name: &str,
    arg_name: &str,
    required: bool,
    description: Option<&str>,
) -> Result<(), RuntimeError> {
    let mut doc = read_doc(paths)?;
    let entry = find_custom_mut(custom_sources_mut(&mut doc), name)?;
    let args = custom_args_mut(entry);
    if args
        .iter()
        .any(|table| table["name"].as_str() == Some(arg_name))
    {
        return Err(RuntimeError::RepoDirError(format!(
            "arg '{arg_name}' already exists in custom source '{name}'"
        )));
    }

    let mut arg = Table::new();
    arg["name"] = toml_edit::value(arg_name);
    arg["required"] = toml_edit::value(required);
    if let Some(text) = description
        && !text.is_empty()
    {
        arg["description"] = toml_edit::value(text);
    }
    args.push(arg);
    write_doc(paths, &doc)
}

/// Change the required flag and/or description of a custom source argument.
pub fn modify_custom_arg(
    paths: &RepoPaths,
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

    let mut doc = read_doc(paths)?;
    let entry = find_custom_mut(custom_sources_mut(&mut doc), name)?;
    let args = find_custom_args_mut(entry, name)?;
    let arg = args
        .iter_mut()
        .find(|table| table["name"].as_str() == Some(arg_name))
        .ok_or_else(|| {
            RuntimeError::RepoDirError(format!(
                "arg '{arg_name}' not found in custom source '{name}'"
            ))
        })?;
    if let Some(required) = required {
        arg["required"] = toml_edit::value(required);
    }
    apply_description(arg, description);
    write_doc(paths, &doc)
}

/// Remove an argument definition from a custom source.
pub fn remove_custom_arg(
    paths: &RepoPaths,
    name: &str,
    arg_name: &str,
) -> Result<(), RuntimeError> {
    let mut doc = read_doc(paths)?;
    let entry = find_custom_mut(custom_sources_mut(&mut doc), name)?;
    let args = find_custom_args_mut(entry, name)?;
    if !remove_from_array(args, |table| table["name"].as_str() == Some(arg_name)) {
        return Err(RuntimeError::RepoDirError(format!(
            "arg '{arg_name}' not found in custom source '{name}'"
        )));
    }
    write_doc(paths, &doc)
}

/// Set one or more parameter templates on a custom source.
///
/// With `condition`, the parameters go into the matching `params.if` block
/// instead of the unconditional `params` table; `kvs` are merged into whatever
/// that block already holds.
pub fn set_custom_params(
    paths: &RepoPaths,
    name: &str,
    kvs: &[String],
    value_type: ValueType,
    condition: Option<ConditionalParams<'_>>,
) -> Result<(), RuntimeError> {
    let mut params = Table::new();
    for kv in kvs {
        let (key, value) = parse_kv(kv, value_type)?;
        params[&key] = Item::Value(value);
    }

    match condition {
        Some(condition) => set_custom_condition(paths, name, condition, &params),
        None => merge_custom_params(paths, name, &params),
    }
}

/// Merge parameters into the unconditional `params` table of a custom source.
fn merge_custom_params(paths: &RepoPaths, name: &str, params: &Table) -> Result<(), RuntimeError> {
    let mut doc = read_doc(paths)?;
    let entry = find_custom_mut(custom_sources_mut(&mut doc), name)?;
    let target = entry["params"]
        .or_insert(Item::Table(Table::new()))
        .as_table_like_mut()
        .ok_or_else(|| {
            RuntimeError::RepoDirError(format!("'params' of custom source '{name}' is not a table"))
        })?;
    for (key, value) in params.iter() {
        target.insert(key, value.clone());
    }
    write_doc(paths, &doc)
}

/// Merge parameters into the conditional block selected by `condition`.
///
/// The block is created when it does not exist; existing parameters of that
/// block are kept.
pub fn set_custom_condition(
    paths: &RepoPaths,
    name: &str,
    condition: ConditionalParams<'_>,
    params: &Table,
) -> Result<(), RuntimeError> {
    let condition_str = condition.condition.as_str();
    let mut doc = read_doc(paths)?;
    let entry = find_custom_mut(custom_sources_mut(&mut doc), name)?;

    let blocks = entry["params"]["if"]
        .or_insert(Item::ArrayOfTables(ArrayOfTables::new()))
        .as_array_of_tables_mut()
        .expect("params.if key was just inserted as ArrayOfTables");

    let position = blocks.iter().position(|table| {
        table["condition"].as_str() == Some(condition_str)
            && table["arg"].as_str() == Some(condition.arg)
    });

    let block = if let Some(position) = position {
        blocks
            .get_mut(position)
            .expect("position confirmed by position() above")
    } else {
        let mut table = Table::new();
        table["condition"] = toml_edit::value(condition_str);
        table["arg"] = toml_edit::value(condition.arg);
        table["params"] = toml_edit::value(InlineTable::new());
        blocks.push(table);
        blocks
            .get_mut(blocks.len() - 1)
            .expect("just pushed a new entry to a non-empty array")
    };

    let existing: Vec<(String, Value)> = block["params"]
        .as_table_like()
        .map(|table| {
            table
                .iter()
                .filter_map(|(key, item)| Some((key.to_string(), item.as_value()?.clone())))
                .collect()
        })
        .unwrap_or_default();

    let mut merged = InlineTable::new();
    for (key, value) in existing.iter() {
        merged.insert(key, value.clone());
    }
    for (key, item) in params.iter() {
        if let Some(value) = item.as_value() {
            merged.insert(key, value.clone());
        }
    }
    block["params"] = toml_edit::value(merged);

    write_doc(paths, &doc)
}

/// Remove a whole conditional block from a custom source.
///
/// Removes the `if` key as well when it was the last block.
pub fn remove_custom_condition(
    paths: &RepoPaths,
    name: &str,
    condition: ConditionalParams<'_>,
) -> Result<(), RuntimeError> {
    let condition_str = condition.condition.as_str();
    let mut doc = read_doc(paths)?;
    let entry = find_custom_mut(custom_sources_mut(&mut doc), name)?;

    let Some(blocks) = entry["params"]["if"].as_array_of_tables_mut() else {
        return Err(RuntimeError::RepoDirError(format!(
            "no conditional params for custom source '{name}'"
        )));
    };

    let matched = |table: &Table| {
        table["condition"].as_str() == Some(condition_str)
            && table["arg"].as_str() == Some(condition.arg)
    };
    if !remove_from_array(blocks, matched) {
        return Err(RuntimeError::RepoDirError(format!(
            "conditional (arg='{}', condition='{condition_str}') not found",
            condition.arg
        )));
    }
    if blocks.is_empty() {
        entry["params"]
            .as_table_like_mut()
            .map(|table| table.remove("if"));
    }

    write_doc(paths, &doc)
}

/// Remove one parameter template from a custom source.
///
/// With `condition`, the key is removed from that `params.if` block, and the
/// block itself is dropped once it holds no parameters.
pub fn remove_custom_param(
    paths: &RepoPaths,
    name: &str,
    key: &str,
    condition: Option<ConditionalParams<'_>>,
) -> Result<(), RuntimeError> {
    let Some(condition) = condition else {
        let mut doc = read_doc(paths)?;
        let entry = find_custom_mut(custom_sources_mut(&mut doc), name)?;
        if let Some(params) = entry["params"].as_table_like_mut() {
            params.remove(key);
        }
        return write_doc(paths, &doc);
    };

    let condition_str = condition.condition.as_str();
    let mut doc = read_doc(paths)?;
    let entry = find_custom_mut(custom_sources_mut(&mut doc), name)?;

    let blocks = entry["params"]["if"]
        .as_array_of_tables_mut()
        .ok_or_else(|| {
            RuntimeError::RepoDirError(format!("no conditional params for custom source '{name}'"))
        })?;

    let position = blocks
        .iter()
        .position(|table| {
            table["condition"].as_str() == Some(condition_str)
                && table["arg"].as_str() == Some(condition.arg)
        })
        .ok_or_else(|| {
            RuntimeError::RepoDirError(format!(
                "conditional (arg='{}', condition='{condition_str}') not found",
                condition.arg
            ))
        })?;

    if let Some(params) = blocks
        .get_mut(position)
        .and_then(|table| table["params"].as_table_like_mut())
    {
        params.remove(key);
    }

    let is_empty = blocks
        .get(position)
        .and_then(|table| table["params"].as_table_like())
        .is_some_and(toml_edit::TableLike::is_empty);

    if is_empty {
        remove_from_array(blocks, |table| {
            table["condition"].as_str() == Some(condition_str)
                && table["arg"].as_str() == Some(condition.arg)
        });
    }

    write_doc(paths, &doc)
}

// ── ordering ────────────────────────────────────────────────────────────────

/// Which way to move an entry within its list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveDirection {
    /// Towards the top of the file.
    Up,
    /// Towards the bottom of the file.
    Down,
}

impl std::str::FromStr for MoveDirection {
    type Err = RuntimeError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        match text {
            "up" => Ok(Self::Up),
            "down" => Ok(Self::Down),
            other => Err(RuntimeError::RepoDirError(format!(
                "unknown move direction '{other}'"
            ))),
        }
    }
}

/// The target index of a move, or an error at the edge of the list.
fn move_target(
    len: usize,
    position: usize,
    direction: MoveDirection,
) -> Result<usize, RuntimeError> {
    match direction {
        MoveDirection::Up if position > 0 => Ok(position - 1),
        MoveDirection::Down if position + 1 < len => Ok(position + 1),
        _ => Err(RuntimeError::RepoDirError(
            "cannot move further".to_string(),
        )),
    }
}

fn move_in_array(array: &mut ArrayOfTables, from: usize, to: usize) {
    // Entries parsed from a file carry the decor of their header, so the two
    // entries exchange *slots*: the layout (blank lines, comments above a
    // header) stays where it was while the entries move. Positions are rebuilt
    // afterwards by `renumber_tables`, because they must follow the tree.
    let displaced = if from < to { to - 1 } else { to + 1 };
    let moved_decor = array.get(from).map(|table| table.decor().clone());
    let displaced_decor = array.get(displaced).map(|table| table.decor().clone());

    let mut entries: Vec<Table> = array.iter().cloned().collect();
    let moved = entries.remove(from);
    entries.insert(to, moved);

    if let Some(decor) = moved_decor {
        *entries[to].decor_mut() = decor;
    }
    if let Some(decor) = displaced_decor
        && let Some(entry) = entries.get_mut(displaced)
    {
        *entry.decor_mut() = decor;
    }

    array.clear();
    for entry in entries {
        array.push(entry);
    }
}

/// Renumber every table in the document in document order.
///
/// Tables parsed from a file keep the position they were read from, and the
/// encoder writes them back in position order — so the position has to follow
/// the tree, including the subtables of a moved entry, or a nested table ends up
/// under the wrong parent.
fn renumber_tables(doc: &mut DocumentMut) {
    let mut next = 0isize;
    for (_, item) in doc.as_table_mut().iter_mut() {
        number_item(item, &mut next);
    }
}

fn number_item(item: &mut Item, next: &mut isize) {
    match item {
        Item::Table(table) => number_table(table, next),
        Item::ArrayOfTables(array) => {
            for table in array.iter_mut() {
                number_table(table, next);
            }
        }
        _ => {}
    }
}

fn number_table(table: &mut Table, next: &mut isize) {
    table.set_position(Some(*next));
    *next += 1;
    for (_, item) in table.iter_mut() {
        number_item(item, next);
    }
}

/// Move a software one position up or down in `[[softwares]]`.
pub fn move_software(
    paths: &RepoPaths,
    sw_id: &str,
    direction: MoveDirection,
) -> Result<(), RuntimeError> {
    let mut doc = read_doc(paths)?;
    let softwares = softwares_mut(&mut doc);
    let position = softwares
        .iter()
        .position(|table| table["id"].as_str() == Some(sw_id))
        .ok_or_else(|| RuntimeError::RepoDirError(format!("software '{sw_id}' not found")))?;
    let target = move_target(softwares.len(), position, direction)?;
    move_in_array(softwares, position, target);
    renumber_tables(&mut doc);
    write_doc(paths, &doc)
}

/// Move a channel one position up or down within its software.
pub fn move_channel(
    paths: &RepoPaths,
    sw_id: &str,
    channel_name: &str,
    direction: MoveDirection,
) -> Result<(), RuntimeError> {
    let mut doc = read_doc(paths)?;
    let software = find_software_mut(softwares_mut(&mut doc), sw_id)?;
    let channels = channels_mut(software);
    let position = channels
        .iter()
        .position(|table| table["name"].as_str() == Some(channel_name))
        .ok_or_else(|| RuntimeError::RepoDirError(format!("channel '{channel_name}' not found")))?;
    let target = move_target(channels.len(), position, direction)?;
    move_in_array(channels, position, target);
    renumber_tables(&mut doc);
    write_doc(paths, &doc)
}

/// Move a custom source one position up or down in `[[sources]]`.
pub fn move_custom_source(
    paths: &RepoPaths,
    name: &str,
    direction: MoveDirection,
) -> Result<(), RuntimeError> {
    let mut doc = read_doc(paths)?;
    let sources = custom_sources_mut(&mut doc);
    let position = sources
        .iter()
        .position(|table| table["name"].as_str() == Some(name))
        .ok_or_else(|| RuntimeError::RepoDirError(format!("custom source '{name}' not found")))?;
    let target = move_target(sources.len(), position, direction)?;
    move_in_array(sources, position, target);
    renumber_tables(&mut doc);
    write_doc(paths, &doc)
}

// ── source parameter introspection ──────────────────────────────────────────

/// A conditional injection rule of a custom source.
#[derive(Debug, Clone, Serialize)]
pub struct ConditionalRule {
    /// `arg-exists` or `arg-not-exist`.
    pub condition: String,
    /// The custom-source argument the rule is conditioned on.
    pub arg: String,
    /// Parameter name → value, as written in the file.
    pub params: BTreeMap<String, String>,
}

/// Everything a frontend needs to render the parameter form of a source kind:
/// which parameters exist, which are pre-filled, and which are injected
/// conditionally.
#[derive(Debug, Clone, Serialize)]
pub struct SourceParamsInfo {
    /// The kind that was asked about: a built-in name or a custom-source name.
    pub kind: String,
    /// The built-in base type; equal to `kind` for a built-in kind.
    pub base: String,
    /// The definition's own `description`, if it has one.
    pub description: Option<String>,
    /// Every parameter name the form should offer.
    pub params: Vec<String>,
    /// Whether `kind` is a `[[sources]]` definition rather than a built-in.
    pub is_custom: bool,
    /// Params defined by the custom source itself, not inherited from its base.
    pub custom_params: Vec<String>,
    /// Values the custom source pre-fills.
    pub defaults: BTreeMap<String, String>,
    /// Custom source argument names, which the frontend treats as required.
    pub args: Vec<String>,
    /// Help text per argument name.
    pub arg_descriptions: BTreeMap<String, String>,
    /// Conditional injection rules, in file order.
    pub conditionals: Vec<ConditionalRule>,
}

/// The plain text of a TOML value: the value itself without its layout decor,
/// which `Value`'s `Display` would include.
fn value_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.value().to_string(),
        Value::Integer(integer) => integer.value().to_string(),
        Value::Float(float) => float.value().to_string(),
        Value::Boolean(boolean) => boolean.value().to_string(),
        Value::Datetime(datetime) => datetime.value().to_string(),
        other => other.to_string(),
    }
}

/// A TOML item rendered for display: the value itself for scalars, the item
/// otherwise.
fn item_text(item: &Item) -> String {
    match item.as_value() {
        Some(value) => value_text(value),
        None => item.to_string(),
    }
}

/// A scalar item as plain text: strings are unquoted, numbers and booleans use
/// their TOML spelling. `None` for containers.
fn scalar_text(item: &Item) -> Option<String> {
    item.as_value().map(value_text)
}

/// Describe the parameters of a built-in source kind or a custom source.
pub fn source_params_info(paths: &RepoPaths, kind: &str) -> Result<SourceParamsInfo, RuntimeError> {
    let doc = read_doc(paths)?;
    if let Some(info) = custom_source_params_info(&doc, kind) {
        return Ok(info);
    }

    let params: Vec<String> = crate::sources::known_param_names_for(kind)
        .unwrap_or_default()
        .into_iter()
        .map(String::from)
        .collect();
    if params.is_empty() && !kind.is_empty() {
        return Err(RuntimeError::RepoDirError(format!(
            "unknown source kind '{kind}'"
        )));
    }
    Ok(SourceParamsInfo {
        kind: kind.to_string(),
        base: kind.to_string(),
        description: None,
        params,
        is_custom: false,
        custom_params: Vec::new(),
        defaults: BTreeMap::new(),
        args: Vec::new(),
        arg_descriptions: BTreeMap::new(),
        conditionals: Vec::new(),
    })
}

fn custom_source_params_info(doc: &DocumentMut, kind: &str) -> Option<SourceParamsInfo> {
    let sources = doc.get("sources")?.as_array_of_tables()?;
    for custom in sources {
        if custom.get("name").and_then(|item| item.as_str()) != Some(kind) {
            continue;
        }
        let description = custom
            .get("description")
            .and_then(|item| item.as_str())
            .filter(|text| !text.is_empty())
            .map(String::from);
        let base = custom
            .get("base")
            .and_then(|item| item.as_str())
            .unwrap_or("")
            .to_string();

        let mut params: Vec<String> = crate::sources::known_param_names_for(&base)
            .unwrap_or_default()
            .into_iter()
            .map(String::from)
            .collect();
        let mut custom_params = Vec::new();
        let mut defaults = BTreeMap::new();
        let mut conditionals = Vec::new();
        let mut args = Vec::new();
        let mut arg_descriptions = BTreeMap::new();

        if let Some(list) = custom
            .get("args")
            .and_then(|item| item.as_array_of_tables())
        {
            for arg in list.iter() {
                let Some(name) = arg.get("name").and_then(|item| item.as_str()) else {
                    continue;
                };
                args.push(name.to_string());
                if !params.iter().any(|param| param == name) {
                    params.push(name.to_string());
                    custom_params.push(name.to_string());
                }
                if let Some(text) = arg
                    .get("description")
                    .and_then(|item| item.as_str())
                    .filter(|text| !text.is_empty())
                {
                    arg_descriptions.insert(name.to_string(), text.to_string());
                }
            }
        }

        if let Some(table) = custom.get("params").and_then(|item| item.as_table_like()) {
            for (key, item) in table.iter() {
                // Reserved keys are not form parameters.
                if matches!(key, "description" | "download-url" | "download") {
                    continue;
                }
                if key == "if" {
                    if let Some(blocks) = item.as_array_of_tables() {
                        for block in blocks {
                            let condition = block
                                .get("condition")
                                .and_then(|item| item.as_str())
                                .unwrap_or("")
                                .to_string();
                            let arg = block
                                .get("arg")
                                .and_then(|item| item.as_str())
                                .unwrap_or("")
                                .to_string();
                            let mut block_params = BTreeMap::new();
                            if let Some(inner) =
                                block.get("params").and_then(|item| item.as_table_like())
                            {
                                for (param, value) in inner.iter() {
                                    block_params.insert(param.to_string(), item_text(value));
                                    defaults.insert(param.to_string(), item_text(value));
                                }
                            }
                            conditionals.push(ConditionalRule {
                                condition,
                                arg,
                                params: block_params,
                            });
                        }
                    }
                    continue;
                }
                if !params.iter().any(|param| param == key) {
                    params.push(key.to_string());
                    custom_params.push(key.to_string());
                }
                defaults.insert(key.to_string(), item_text(item));
            }
        }

        return Some(SourceParamsInfo {
            kind: kind.to_string(),
            base,
            description,
            params,
            is_custom: true,
            custom_params,
            defaults,
            args,
            arg_descriptions,
            conditionals,
        });
    }
    None
}

/// One parameter of a configured source, and where its value comes from.
#[derive(Debug, Clone, Serialize)]
pub struct ResolvedParam {
    /// The parameter name.
    pub key: String,
    /// Its effective value, rendered as text.
    pub value: Option<String>,
    /// `channel`, `software`, `custom-source` or `repo-config`.
    pub source: String,
}

/// The effective parameters of one source instance.
#[derive(Debug, Clone, Serialize)]
pub struct ResolvedSourceParams {
    /// The parameters that are set, with the level each value came from.
    /// Parameters that are known but set nowhere are in
    /// [`ResolvedSourceParams::missing`] instead.
    pub params: Vec<ResolvedParam>,
    /// Every parameter name the kind knows about.
    pub all_params: Vec<String>,
    /// Known parameters that are not set anywhere.
    pub missing: Vec<String>,
}

/// Collect the parameters that apply to one source instance, lowest priority
/// first, together with the known parameters that are still unset.
pub fn resolved_source_params(
    paths: &RepoPaths,
    sw_id: &str,
    channel_name: &str,
    kind: &str,
) -> Result<ResolvedSourceParams, RuntimeError> {
    let doc = read_doc(paths)?;
    let mut params: Vec<ResolvedParam> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    fn push(
        params: &mut Vec<ResolvedParam>,
        seen: &mut HashSet<String>,
        key: &str,
        value: &str,
        source: &str,
    ) {
        // Reserved meta keys are not form parameters.
        if matches!(key, "description" | "download-url" | "download") {
            return;
        }
        if seen.insert(key.to_string()) {
            params.push(ResolvedParam {
                key: key.to_string(),
                value: Some(value.to_string()),
                source: source.to_string(),
            });
        }
    }

    let software = doc
        .get("softwares")
        .and_then(|item| item.as_array_of_tables())
        .and_then(|softwares| {
            softwares
                .iter()
                .find(|sw| sw.get("id").and_then(|item| item.as_str()) == Some(sw_id))
        });

    // 1. Channel-level parameters win.
    if let Some(software) = software
        && let Some(source) = software
            .get("channels")
            .and_then(|item| item.as_array_of_tables())
            .and_then(|channels| {
                channels
                    .iter()
                    .find(|ch| ch.get("name").and_then(|item| item.as_str()) == Some(channel_name))
            })
            .and_then(|channel| channel.get("sources"))
            .and_then(|item| item.as_table_like())
            .and_then(|sources| sources.get(kind))
            .and_then(|item| item.as_table_like())
    {
        for (key, item) in source.iter() {
            if let Some(text) = scalar_text(item) {
                push(&mut params, &mut seen, key, &text, "channel");
            }
        }
    }

    // 2. Software-level parameters of the same kind.
    if let Some(software) = software
        && let Some(source) = software
            .get("sources")
            .and_then(|item| item.as_table_like())
            .and_then(|sources| sources.get(kind))
            .and_then(|item| item.as_table_like())
    {
        for (key, item) in source.iter() {
            if let Some(text) = scalar_text(item) {
                push(&mut params, &mut seen, key, &text, "software");
            }
        }
    }

    // 3. The custom source template, then 4. the repo-level defaults for its base.
    let custom = doc
        .get("sources")
        .and_then(|item| item.as_array_of_tables())
        .and_then(|sources| {
            sources
                .iter()
                .find(|custom| custom.get("name").and_then(|item| item.as_str()) == Some(kind))
        });
    if let Some(custom) = custom
        && let Some(table) = custom.get("params").and_then(|item| item.as_table_like())
    {
        for (key, item) in table.iter() {
            if let Some(text) = scalar_text(item) {
                push(&mut params, &mut seen, key, &text, "custom-source");
            }
        }
    }
    let config_kind = custom
        .and_then(|custom| custom.get("base").and_then(|item| item.as_str()))
        .unwrap_or(kind);
    if let Some(table) = doc
        .get("config")
        .and_then(|item| item.as_table())
        .and_then(|config| config.get(config_kind))
        .and_then(|item| item.as_table_like())
    {
        for (key, item) in table.iter() {
            if let Some(text) = scalar_text(item) {
                push(&mut params, &mut seen, key, &text, "repo-config");
            }
        }
    }

    // Every parameter name the kind offers: the built-in ones plus the custom
    // source's own keys.
    let mut all_params: Vec<String> = crate::sources::known_param_names_for(kind)
        .unwrap_or_default()
        .into_iter()
        .map(String::from)
        .collect();
    if let Some(base) = custom.and_then(|custom| custom.get("base").and_then(|item| item.as_str()))
        && let Some(names) = crate::sources::known_param_names_for(base)
    {
        for name in names {
            if !all_params.iter().any(|param| param == name) {
                all_params.push(name.to_string());
            }
        }
    }
    if let Some(table) =
        custom.and_then(|custom| custom.get("params").and_then(|item| item.as_table_like()))
    {
        for (key, _) in table.iter() {
            if matches!(key, "description" | "download-url" | "download") {
                continue;
            }
            if !all_params.iter().any(|param| param == key) {
                all_params.push(key.to_string());
            }
        }
    }

    let missing: Vec<String> = all_params
        .iter()
        .filter(|key| !params.iter().any(|param| &param.key == *key))
        .cloned()
        .collect();

    Ok(ResolvedSourceParams {
        params,
        all_params,
        missing,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::parse_config;
    use crate::data::ConditionalParam;

    fn temp_runtime(tag: &str) -> RepoPaths {
        let dir = std::env::temp_dir().join(format!(
            "instckr-repo-edit-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let paths = RepoPaths::new(dir);
        paths.create_data_dir().unwrap();
        std::fs::write(
            paths.repo_file_path(),
            r#"
[[softwares]]
id = "app.app"
name = "App"

[[softwares.channels]]
name = "stable"
"#,
        )
        .unwrap();
        paths
    }

    fn load(paths: &RepoPaths) -> crate::data::Repository {
        parse_config(&std::fs::read_to_string(paths.repo_file_path()).unwrap()).unwrap()
    }

    fn cleanup(paths: &RepoPaths) {
        let _ = std::fs::remove_dir_all(paths.data_dir());
    }

    fn definition(base: &str) -> CustomSourceDefinition {
        CustomSourceDefinition {
            base: Some(base.to_string()),
            ..CustomSourceDefinition::default()
        }
    }

    #[test]
    fn round_trips_are_parseable_and_preserve_comments() {
        let paths = temp_runtime("roundtrip");
        std::fs::write(
            paths.repo_file_path(),
            format!(
                "# keep me\n{}",
                std::fs::read_to_string(paths.repo_file_path()).unwrap()
            ),
        )
        .unwrap();

        add_software(&paths, "two.two", "Two", Some("second")).unwrap();
        add_channel(&paths, "two.two", "beta", None).unwrap();
        add_channel_source(&paths, "two.two", "beta", "github-release").unwrap();
        set_channel_source_param(
            &paths,
            "two.two",
            "beta",
            "github-release",
            "repo=owner/repo",
            ValueType::Auto,
        )
        .unwrap();

        let config = load(&paths);
        assert_eq!(config.softwares.len(), 2);
        let two = config
            .softwares
            .iter()
            .find(|sw| sw.id == "two.two")
            .unwrap();
        assert_eq!(two.description.as_deref(), Some("second"));
        assert_eq!(two.channels[0].name, "beta");
        assert!(
            two.channels[0]
                .sources
                .contains_key(&SourceKind::GitHubRelease)
        );

        let text = std::fs::read_to_string(paths.repo_file_path()).unwrap();
        assert!(text.starts_with("# keep me"), "{text}");
        cleanup(&paths);
    }

    #[test]
    fn auto_value_type_uses_the_parameter_name() {
        let paths = temp_runtime("auto");
        add_software_source(&paths, "app.app", "webpage-tag").unwrap();
        set_software_source_param(
            &paths,
            "app.app",
            "webpage-tag",
            "timeout=30",
            ValueType::Auto,
        )
        .unwrap();

        let text = std::fs::read_to_string(paths.repo_file_path()).unwrap();
        assert!(text.contains("timeout = 30"), "{text}");
        cleanup(&paths);
    }

    #[test]
    fn download_entries_are_indexed_from_one() {
        let paths = temp_runtime("download");
        add_channel_source(&paths, "app.app", "stable", "github-release").unwrap();
        let options = DownloadEntryOptions {
            url: Some("https://example.com/{version}.zip".into()),
            ..DownloadEntryOptions::default()
        };
        assert_eq!(
            add_download_entry(&paths, "app.app", "stable", "github-release", &options).unwrap(),
            1
        );
        assert_eq!(
            add_download_entry(&paths, "app.app", "stable", "github-release", &options).unwrap(),
            2
        );

        let modify = DownloadEntryOptions {
            glob: Some("*.exe".into()),
            description: Some("installer".into()),
            ..DownloadEntryOptions::default()
        };
        modify_download_entry(&paths, "app.app", "stable", "github-release", 2, &modify).unwrap();
        let text = std::fs::read_to_string(paths.repo_file_path()).unwrap();
        assert!(
            text.contains("glob = \"*.exe\""),
            "the new target must be written: {text}"
        );
        assert_eq!(
            text.matches("url = \"https://example.com/{version}.zip\"")
                .count(),
            1,
            "only the first entry may still use the template URL: {text}"
        );

        remove_download_entry(&paths, "app.app", "stable", "github-release", 1).unwrap();
        assert!(
            remove_download_entry(&paths, "app.app", "stable", "github-release", 2).is_err(),
            "index 2 no longer exists after removing the first entry"
        );
        cleanup(&paths);
    }

    /// Regression: the CLI used to accept `--condition token exists` and write
    /// `condition = "exists"`, which the config parser rejects
    /// (`UnknownCondition`). The stored spelling must be `arg-exists` /
    /// `arg-not-exist`.
    #[test]
    fn conditional_params_use_the_config_spelling() {
        let paths = temp_runtime("condition");
        add_custom_source(&paths, "custom", definition("github-release")).unwrap();
        add_custom_arg(&paths, "custom", "token", true, None).unwrap();
        set_custom_params(
            &paths,
            "custom",
            &["api-key={token}".to_string()],
            ValueType::String,
            Some(ConditionalParams {
                arg: "token",
                condition: ParamCondition::Exists,
            }),
        )
        .unwrap();

        let text = std::fs::read_to_string(paths.repo_file_path()).unwrap();
        assert!(text.contains("condition = \"arg-exists\""), "{text}");

        // The written file must round-trip through the real parser.
        let config = load(&paths);
        let custom = &config.custom_sources[0];
        assert!(custom.conditional_params.contains_key(&ConditionalParam {
            arg: "token".into(),
            condition: ParamCondition::Exists,
        }));

        remove_custom_param(
            &paths,
            "custom",
            "api-key",
            Some(ConditionalParams {
                arg: "token",
                condition: ParamCondition::Exists,
            }),
        )
        .unwrap();
        let text = std::fs::read_to_string(paths.repo_file_path()).unwrap();
        assert!(!text.contains("api-key"), "{text}");
        cleanup(&paths);
    }

    /// A custom source is valid as soon as it is added: the schema requires a
    /// `params` key, and the CLI used to omit it, producing a file that could
    /// not be loaded back.
    #[test]
    fn a_fresh_custom_source_round_trips() {
        let paths = temp_runtime("fresh-custom");
        add_custom_source(
            &paths,
            "custom",
            CustomSourceDefinition {
                base: Some("github-release".into()),
                description: Some("desc".into()),
                ..CustomSourceDefinition::default()
            },
        )
        .unwrap();

        let config = load(&paths);
        assert_eq!(config.custom_sources.len(), 1);
        assert_eq!(config.custom_sources[0].name, "custom");
        assert!(config.custom_sources[0].params.is_empty());
        cleanup(&paths);
    }

    #[test]
    fn unconditional_custom_params_can_be_set_and_removed() {
        let paths = temp_runtime("custom-params");
        add_custom_source(&paths, "custom", definition("github-release")).unwrap();
        set_custom_params(
            &paths,
            "custom",
            &["repo=owner/repo".to_string()],
            ValueType::Auto,
            None,
        )
        .unwrap();

        let config = load(&paths);
        assert_eq!(
            config.custom_sources[0]
                .params
                .get("repo")
                .and_then(|value| value.as_str()),
            Some("owner/repo")
        );

        remove_custom_param(&paths, "custom", "repo", None).unwrap();
        let config = load(&paths);
        assert!(config.custom_sources[0].params.is_empty());
        cleanup(&paths);
    }

    /// An edit that would produce a config the parser refuses must not be
    /// written at all.
    #[test]
    fn invalid_result_is_refused_and_leaves_the_file_untouched() {
        let paths = temp_runtime("invalid");
        add_channel_source(&paths, "app.app", "stable", "fixed-link").unwrap();
        let before = std::fs::read_to_string(paths.repo_file_path()).unwrap();

        let err = set_channel_source_param(
            &paths,
            "app.app",
            "stable",
            "fixed-link",
            "version-type=text",
            ValueType::String,
        )
        .unwrap_err();
        assert!(err.to_string().contains("invalid repo.toml"), "{err}");

        let after = std::fs::read_to_string(paths.repo_file_path()).unwrap();
        assert_eq!(before, after, "a refused write must not touch the file");
        cleanup(&paths);
    }

    #[test]
    fn custom_source_base_reports_the_builtin_base() {
        let paths = temp_runtime("base");
        add_custom_source(&paths, "mine", definition("webpage-tag")).unwrap();
        assert_eq!(
            custom_source_base(&paths, "mine").unwrap(),
            Some(SourceKind::WebPageTag)
        );
        assert_eq!(custom_source_base(&paths, "nope").unwrap(), None);
        cleanup(&paths);
    }

    // ── JSON bridge ─────────────────────────────────────────────────────

    fn as_toml(name: &str, value: serde_json::Value) -> String {
        json_to_toml_value(name, &value).to_string()
    }

    /// Regression: a GUI text input always arrives as a JSON string, and the raw
    /// conversion guessed the type from the text — so a string-valued parameter
    /// whose value looked numeric was written as a number, and the config then
    /// failed validation ("should be a string, got integer").
    #[test]
    fn declared_string_params_are_never_coerced_to_numbers_or_bools() {
        for (name, text) in [
            ("version-regex", "1"),
            ("version-regex", "1.2.3"),
            ("winget-id", "12345"),
            ("repo", "1"),
            ("json-path", "0"),
        ] {
            let out = as_toml(name, serde_json::json!(text));
            assert_eq!(
                out,
                format!("\"{text}\""),
                "'{name}' must stay a string, got {out}"
            );
        }
    }

    #[test]
    fn declared_bool_and_number_params_keep_their_types() {
        // `include-prerelease` is declared as a Bool; the UI sends the string
        // "true", which has to become a TOML boolean.
        assert_eq!(
            as_toml("include-prerelease", serde_json::json!("true")),
            "true"
        );
        assert_eq!(as_toml("entire-tag", serde_json::json!("false")), "false");
        // `timeout` declares a Number hint, so a numeric entry stays numeric.
        assert_eq!(as_toml("timeout", serde_json::json!("30")), "30");
        assert_eq!(as_toml("sha-length", serde_json::json!("12")), "12");
    }

    /// Names the core does not know (numbered `external-command` args, custom
    /// source keys, header entries) keep inference, because there is no declared
    /// type to honour.
    #[test]
    fn unknown_json_params_fall_back_to_inference() {
        assert_eq!(as_toml("arg3", serde_json::json!("7")), "7");
        assert_eq!(as_toml("arg3", serde_json::json!("true")), "true");
        assert_eq!(
            as_toml("some-custom-key", serde_json::json!("hello")),
            "\"hello\""
        );
        let nested = as_toml(
            "headers",
            serde_json::json!({"Referer": "https://example.com"}),
        );
        assert!(nested.contains("Referer"), "{nested}");
    }

    #[test]
    fn params_from_json_skips_unset_values() {
        let json = serde_json::json!({
            "repo": "owner/repo",
            "empty": "",
            "nothing": null,
            "no-list": [],
        });
        let serde_json::Value::Object(map) = json else {
            unreachable!()
        };
        let table = params_from_json(&map);
        assert!(table.contains_key("repo"));
        assert!(!table.contains_key("empty"));
        assert!(!table.contains_key("nothing"));
        assert!(!table.contains_key("no-list"));
    }

    #[test]
    fn custom_params_from_json_writes_conditionals_as_tables() {
        let json = serde_json::json!({
            "repo": "owner/repo",
            "if": [{
                "condition": "arg-exists",
                "arg": "token",
                "params": { "api-key": "{token}" },
            }],
        });
        let serde_json::Value::Object(map) = json else {
            unreachable!()
        };
        let table = custom_params_from_json(&map);
        // An inline value cannot hold an array of tables, so `if` has to be a
        // real one or the block would render as nothing.
        let blocks = table["if"]
            .as_array_of_tables()
            .expect("`if` must be an array of tables");
        assert_eq!(blocks.len(), 1);
        let block = blocks.get(0).unwrap();
        assert_eq!(block["condition"].as_str(), Some("arg-exists"));
        assert_eq!(block["arg"].as_str(), Some("token"));
        assert_eq!(block["params"]["api-key"].as_str(), Some("{token}"));
        assert_eq!(table["repo"].as_str(), Some("owner/repo"));
    }

    /// The JSON the GUI renders must contain the same configuration the parser
    /// sees, including nested sources and custom source args.
    #[test]
    fn doc_to_json_round_trips_the_configuration() {
        let paths = temp_runtime("doc-json");
        add_channel_source(&paths, "app.app", "stable", "github-release").unwrap();
        set_channel_source_param(
            &paths,
            "app.app",
            "stable",
            "github-release",
            "repo=owner/repo",
            ValueType::String,
        )
        .unwrap();
        add_custom_source(
            &paths,
            "mine",
            CustomSourceDefinition {
                base: Some("github-release".into()),
                description: Some("desc".into()),
                args: Some(vec![ArgDefinition {
                    name: "token".into(),
                    required: true,
                    description: Some("API token".into()),
                }]),
                params: Some(params_from_json(&serde_json::Map::new())),
            },
        )
        .unwrap();

        let doc = read_doc(&paths).unwrap();
        let json = doc_to_json(&doc);
        let software = &json["softwares"][0];
        assert_eq!(software["id"], "app.app");
        assert_eq!(
            software["channels"][0]["sources"]["github-release"]["repo"],
            "owner/repo"
        );
        let custom = &json["custom_sources"][0];
        assert_eq!(custom["name"], "mine");
        assert_eq!(custom["base"], "github-release");
        assert_eq!(custom["args"][0]["name"], "token");
        assert_eq!(custom["args"][0]["required"], true);
        cleanup(&paths);
    }

    // ── sources ─────────────────────────────────────────────────────────

    #[test]
    fn sources_can_be_added_with_params_at_either_level() {
        let paths = temp_runtime("add-source");
        let mut params = Table::new();
        params["repo"] = toml_edit::value("owner/repo");
        add_source(&paths, "app.app", Some("stable"), "github-release", params).unwrap();

        let mut software_params = Table::new();
        software_params["timeout"] = toml_edit::value(30);
        add_source(&paths, "app.app", None, "json", software_params).unwrap();

        let config = load(&paths);
        let software = &config.softwares[0];
        assert!(software.source_configs.contains_key(&SourceKind::Json));
        assert!(
            software.channels[0]
                .sources
                .contains_key(&SourceKind::GitHubRelease)
        );

        remove_source(&paths, "app.app", None, "json").unwrap();
        assert!(load(&paths).softwares[0].source_configs.is_empty());
        cleanup(&paths);
    }

    /// The GUI does not model download entries, so replacing a source's
    /// parameters must not drop them.
    #[test]
    fn replacing_source_params_keeps_download_entries() {
        let paths = temp_runtime("replace-source");
        add_channel_source(&paths, "app.app", "stable", "github-release").unwrap();
        set_channel_source_param(
            &paths,
            "app.app",
            "stable",
            "github-release",
            "repo=owner/repo",
            ValueType::String,
        )
        .unwrap();
        let options = DownloadEntryOptions {
            url: Some("https://example.com/{version}.zip".into()),
            ..DownloadEntryOptions::default()
        };
        set_download_entries(&paths, "app.app", "stable", "github-release", &[options]).unwrap();

        let mut replacement = Table::new();
        replacement["repo"] = toml_edit::value("other/repo");
        set_source_params(
            &paths,
            "app.app",
            Some("stable"),
            "github-release",
            replacement,
        )
        .unwrap();

        let text = std::fs::read_to_string(paths.repo_file_path()).unwrap();
        assert!(text.contains("other/repo"), "{text}");
        assert!(
            text.contains("[download]")
                || text.contains("[[softwares.channels.sources.github-release.download]]"),
            "{text}"
        );

        // An empty list clears them again.
        set_download_entries(&paths, "app.app", "stable", "github-release", &[]).unwrap();
        let text = std::fs::read_to_string(paths.repo_file_path()).unwrap();
        assert!(!text.contains("download"), "{text}");
        cleanup(&paths);
    }

    #[test]
    fn bulk_download_entries_validate_their_target() {
        let paths = temp_runtime("bulk-download");
        add_channel_source(&paths, "app.app", "stable", "github-release").unwrap();
        let invalid = DownloadEntryOptions {
            url: Some("https://example.com/a".into()),
            glob: Some("*.exe".into()),
            ..DownloadEntryOptions::default()
        };
        let err = set_download_entries(&paths, "app.app", "stable", "github-release", &[invalid])
            .unwrap_err();
        assert!(err.to_string().contains("exactly one"), "{err}");
        cleanup(&paths);
    }

    // ── ordering ────────────────────────────────────────────────────────

    #[test]
    fn entries_can_be_moved_and_stop_at_the_edges() {
        let paths = temp_runtime("move");
        add_software(&paths, "b.app", "B", None).unwrap();
        add_channel(&paths, "app.app", "beta", None).unwrap();
        add_custom_source(&paths, "one", definition("github-release")).unwrap();
        add_custom_source(&paths, "two", definition("github-release")).unwrap();

        // app.app, b.app → b.app, app.app
        move_software(&paths, "app.app", MoveDirection::Down).unwrap();
        let config = load(&paths);
        assert_eq!(config.softwares[0].id, "b.app");
        assert_eq!(config.softwares[1].id, "app.app");

        move_channel(&paths, "app.app", "beta", MoveDirection::Up).unwrap();
        let config = load(&paths);
        assert_eq!(config.softwares[1].channels[0].name, "beta");

        move_custom_source(&paths, "two", MoveDirection::Up).unwrap();
        assert_eq!(load(&paths).custom_sources[0].name, "two");

        // At the edge.
        let err = move_software(&paths, "b.app", MoveDirection::Up).unwrap_err();
        assert!(err.to_string().contains("cannot move further"), "{err}");
        cleanup(&paths);
    }

    // ── custom sources ──────────────────────────────────────────────────

    #[test]
    fn custom_sources_are_written_with_args_and_params_in_one_edit() {
        let paths = temp_runtime("custom-def");
        let json = serde_json::json!({
            "repo": "owner/repo",
            "if": [{
                "condition": "arg-exists",
                "arg": "token",
                "params": { "api-key": "{token}" },
            }],
        });
        let serde_json::Value::Object(map) = json else {
            unreachable!()
        };
        add_custom_source(
            &paths,
            "mine",
            CustomSourceDefinition {
                base: Some("github-release".into()),
                description: Some("mine".into()),
                args: Some(vec![ArgDefinition {
                    name: "token".into(),
                    required: true,
                    description: None,
                }]),
                params: Some(custom_params_from_json(&map)),
            },
        )
        .unwrap();

        let config = load(&paths);
        let custom = &config.custom_sources[0];
        assert_eq!(custom.name, "mine");
        assert!(custom.args.contains_key("token"));
        assert_eq!(
            custom.params.get("repo").and_then(|value| value.as_str()),
            Some("owner/repo")
        );
        assert!(custom.conditional_params.contains_key(&ConditionalParam {
            arg: "token".into(),
            condition: ParamCondition::Exists,
        }));
        cleanup(&paths);
    }

    #[test]
    fn renaming_a_custom_source_rewrites_its_references() {
        let paths = temp_runtime("custom-rename");
        add_custom_source(&paths, "mine", definition("github-release")).unwrap();
        add_channel_source(&paths, "app.app", "stable", "mine").unwrap();

        assert_eq!(
            custom_source_used_by(&paths, "mine").unwrap(),
            vec!["App".to_string()]
        );

        update_custom_source(
            &paths,
            "mine",
            Some("theirs"),
            CustomSourceDefinition::default(),
        )
        .unwrap();
        assert!(custom_source_used_by(&paths, "mine").unwrap().is_empty());
        assert_eq!(
            custom_source_used_by(&paths, "theirs").unwrap(),
            vec!["App".to_string()]
        );
        let text = std::fs::read_to_string(paths.repo_file_path()).unwrap();
        assert!(
            !text.contains("[softwares.channels.sources.mine]"),
            "{text}"
        );
        cleanup(&paths);
    }

    #[test]
    fn conditions_can_be_added_and_removed_wholesale() {
        let paths = temp_runtime("conditions");
        let mut prefill = Table::new();
        prefill["repo"] = toml_edit::value("owner/repo");
        add_custom_source(
            &paths,
            "mine",
            CustomSourceDefinition {
                base: Some("github-release".into()),
                args: Some(vec![ArgDefinition {
                    name: "token".into(),
                    required: false,
                    description: None,
                }]),
                params: Some(prefill),
                ..CustomSourceDefinition::default()
            },
        )
        .unwrap();

        let condition = ConditionalParams {
            arg: "token",
            condition: ParamCondition::Exists,
        };
        let mut params = Table::new();
        params["api-key"] = toml_edit::value("{token}");
        set_custom_condition(&paths, "mine", condition, &params).unwrap();
        assert!(
            load(&paths).custom_sources[0]
                .conditional_params
                .contains_key(&ConditionalParam {
                    arg: "token".into(),
                    condition: ParamCondition::Exists,
                })
        );

        remove_custom_condition(&paths, "mine", condition).unwrap();
        assert!(load(&paths).custom_sources[0].conditional_params.is_empty());
        let text = std::fs::read_to_string(paths.repo_file_path()).unwrap();
        assert!(!text.contains("[[sources.params.if]]"), "{text}");
        cleanup(&paths);
    }

    // ── introspection ───────────────────────────────────────────────────

    #[test]
    fn source_params_info_describes_builtin_and_custom_kinds() {
        let paths = temp_runtime("params-info");
        let builtin = source_params_info(&paths, "github-release").unwrap();
        assert!(!builtin.is_custom);
        assert!(builtin.params.iter().any(|param| param == "repo"));
        assert!(source_params_info(&paths, "not-a-kind").is_err());

        let mut params = Table::new();
        params["repo"] = toml_edit::value("owner/repo");
        params["extra"] = toml_edit::value("x");
        add_custom_source(
            &paths,
            "mine",
            CustomSourceDefinition {
                base: Some("github-release".into()),
                description: Some("mine".into()),
                args: Some(vec![ArgDefinition {
                    name: "token".into(),
                    required: true,
                    description: Some("API token".into()),
                }]),
                params: Some(params),
            },
        )
        .unwrap();

        let custom = source_params_info(&paths, "mine").unwrap();
        assert!(custom.is_custom);
        assert_eq!(custom.base, "github-release");
        assert_eq!(custom.description.as_deref(), Some("mine"));
        assert_eq!(custom.args, vec!["token".to_string()]);
        assert!(custom.custom_params.contains(&"token".to_string()));
        assert!(custom.custom_params.contains(&"extra".to_string()));
        assert_eq!(custom.defaults.get("extra").map(String::as_str), Some("x"));
        cleanup(&paths);
    }

    #[test]
    fn resolved_source_params_layers_channel_over_software_and_reports_missing() {
        let paths = temp_runtime("resolved");
        let mut software_params = Table::new();
        software_params["repo"] = toml_edit::value("software/repo");
        software_params["timeout"] = toml_edit::value(10);
        add_source(&paths, "app.app", None, "github-release", software_params).unwrap();

        let mut channel_params = Table::new();
        channel_params["repo"] = toml_edit::value("channel/repo");
        add_source(
            &paths,
            "app.app",
            Some("stable"),
            "github-release",
            channel_params,
        )
        .unwrap();

        let resolved =
            resolved_source_params(&paths, "app.app", "stable", "github-release").unwrap();
        let repo = resolved.params.iter().find(|p| p.key == "repo").unwrap();
        assert_eq!(repo.value.as_deref(), Some("channel/repo"));
        assert_eq!(repo.source, "channel");
        let timeout = resolved.params.iter().find(|p| p.key == "timeout").unwrap();
        assert_eq!(timeout.source, "software");
        assert!(resolved.missing.contains(&"version-regex".to_string()));
        cleanup(&paths);
    }
}
