use instckr_core::{Runtime, known_param_names_for};
use tauri::State;
use toml_edit::{ArrayOfTables, DocumentMut, Item, Table, Value};

use crate::AppState;

// ── Helpers ──────────────────────────────────────────────────────────────

/// Error string for "no repository is open", recognisable by the frontend.
///
/// All 20-odd write commands funnel through [`read_doc`], so tagging this one
/// case here gives every caller a stable signal and removes the frontend's need
/// to guess from OS text (`"No such file"`, `"os error 2"`, ...), which varies
/// by platform and locale and used to swallow unrelated failures.
fn missing_repo_error() -> String {
    format!(
        "{}: no repository is open (repo.toml not found)",
        crate::commands::MISSING_REPO_BRAND
    )
}

fn read_doc(runtime: &Runtime) -> Result<DocumentMut, String> {
    if !runtime.is_configured() || !runtime.repo_file_path().exists() {
        return Err(missing_repo_error());
    }
    let path = runtime.repo_file_path();
    let content = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    content
        .parse::<DocumentMut>()
        .map_err(|e| format!("TOML parse error: {e}"))
}

fn write_doc(runtime: &Runtime, doc: &DocumentMut) -> Result<(), String> {
    // Parse the rendered document before touching the file. Every write command
    // edits an already-working config, so producing something the parser rejects
    // is always a bug in the command; refusing the write keeps check/list usable
    // and surfaces the fault instead of silently corrupting repo.toml.
    let rendered = doc.to_string();
    instckr_core::parse_config(&rendered).map_err(|e| format!("Invalid config: {e}"))?;

    let path = runtime.repo_file_path();
    atomic_write(&path, rendered.as_bytes()).map_err(|e| e.to_string())
}

/// Write `contents` to `path` without ever leaving a half-written file behind.
///
/// `std::fs::write` truncates in place, so a crash or a full disk mid-write
/// destroys the user's configuration. Writing to a sibling temp file and
/// renaming makes the swap atomic on the same filesystem.
fn atomic_write(path: &std::path::Path, contents: &[u8]) -> std::io::Result<()> {
    use std::io::Write;

    let dir = path.parent().unwrap_or_else(|| std::path::Path::new("."));
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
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
    result
}

fn softwares_mut(doc: &mut DocumentMut) -> &mut ArrayOfTables {
    doc["softwares"]
        .or_insert(Item::ArrayOfTables(ArrayOfTables::new()))
        .as_array_of_tables_mut()
        .expect("softwares key was just inserted as ArrayOfTables")
}

fn find_software_mut<'a>(array: &'a mut ArrayOfTables, id: &str) -> Result<&'a mut Table, String> {
    let pos = array
        .iter()
        .position(|t| t["id"].as_str() == Some(id))
        .ok_or_else(|| format!("software '{id}' not found"))?;
    array.get_mut(pos).ok_or_else(|| {
        format!("internal error: software '{id}' position vanished after position()")
    })
}

fn channels_mut(entry: &mut Table) -> &mut ArrayOfTables {
    entry["channels"]
        .or_insert(Item::ArrayOfTables(ArrayOfTables::new()))
        .as_array_of_tables_mut()
        .expect("channels key was just inserted as ArrayOfTables")
}

fn find_channel_mut<'a>(array: &'a mut ArrayOfTables, name: &str) -> Result<&'a mut Table, String> {
    let pos = array
        .iter()
        .position(|t| t["name"].as_str() == Some(name))
        .ok_or_else(|| format!("channel '{name}' not found"))?;
    array.get_mut(pos).ok_or_else(|| {
        format!("internal error: channel '{name}' position vanished after position()")
    })
}

fn sources_mut(entry: &mut Table) -> &mut Table {
    entry["sources"]
        .or_insert(Item::Table(Table::new()))
        .as_table_mut()
        .expect("sources key was just inserted as Table")
}

fn custom_sources_mut(doc: &mut DocumentMut) -> &mut ArrayOfTables {
    doc["sources"]
        .or_insert(Item::ArrayOfTables(ArrayOfTables::new()))
        .as_array_of_tables_mut()
        .expect("sources key was just inserted as ArrayOfTables")
}

fn find_custom_mut<'a>(array: &'a mut ArrayOfTables, name: &str) -> Result<&'a mut Table, String> {
    let pos = array
        .iter()
        .position(|t| t["name"].as_str() == Some(name))
        .ok_or_else(|| format!("custom source '{name}' not found"))?;
    array.get_mut(pos).ok_or_else(|| {
        format!("internal error: custom source '{name}' position vanished after position()")
    })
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

fn config_mut(doc: &mut DocumentMut) -> &mut Table {
    doc["config"]
        .or_insert(Item::Table(Table::new()))
        .as_table_mut()
        .expect("config key was just inserted as Table")
}

fn find_config_source_mut<'a>(
    config: &'a mut Table,
    source_type: &str,
) -> Result<&'a mut Table, String> {
    config[source_type]
        .as_table_mut()
        .ok_or_else(|| format!("config for '{source_type}' not found"))
}

/// Build a params Table, writing the `if` key as ArrayOfTables instead of
/// an inline array so it renders as [[sources.params.if]].
fn custom_params_table(params: serde_json::Map<String, serde_json::Value>) -> Table {
    let mut params_table = Table::new();
    for (key, val) in params {
        if is_empty_param(&val) {
            continue;
        }
        if key == "if" {
            if let serde_json::Value::Array(conditions) = val {
                let mut if_aot = ArrayOfTables::new();
                for cond in conditions {
                    if let serde_json::Value::Object(cond_map) = cond {
                        let mut cond_table = Table::new();
                        for (ck, cv) in cond_map {
                            if is_empty_param(&cv) {
                                continue;
                            }
                            if ck == "params" {
                                if let serde_json::Value::Object(p) = cv {
                                    let mut p_table = Table::new();
                                    for (pk, pv) in p {
                                        if is_empty_param(&pv) {
                                            continue;
                                        }
                                        p_table[&pk] = Item::Value(json_to_typed_toml(&pk, &pv));
                                    }
                                    cond_table["params"] = Item::Table(p_table);
                                }
                            } else {
                                cond_table[&ck] = Item::Value(json_to_typed_toml(&ck, &cv));
                            }
                        }
                        if_aot.push(cond_table);
                    }
                }
                params_table["if"] = Item::ArrayOfTables(if_aot);
            }
        } else {
            params_table[&key] = Item::Value(json_to_typed_toml(&key, &val));
        }
    }
    params_table
}

/// Rename a source-kind key in all [[softwares]] sources and channel sources.
fn rename_source_kind_in_softwares(
    doc: &mut DocumentMut,
    old: &str,
    new: &str,
) -> Result<(), String> {
    if let Some(softwares) = doc
        .get_mut("softwares")
        .and_then(|i| i.as_array_of_tables_mut())
    {
        for sw in softwares.iter_mut() {
            // Software-level sources
            if let Some(srcs) = sw.get_mut("sources").and_then(|i| i.as_table_mut())
                && let Some(val) = srcs.remove(old)
            {
                srcs[new] = val;
            }
            // Channel-level sources
            if let Some(chs) = sw
                .get_mut("channels")
                .and_then(|i| i.as_array_of_tables_mut())
            {
                for ch in chs.iter_mut() {
                    if let Some(srcs) = ch.get_mut("sources").and_then(|i| i.as_table_mut())
                        && let Some(val) = srcs.remove(old)
                    {
                        srcs[new] = val;
                    }
                }
            }
        }
    }
    Ok(())
}

/// Check if any software uses the given custom source kind, returning their names.
fn custom_in_use_softwares(doc: &DocumentMut, name: &str) -> Vec<String> {
    let mut result = Vec::new();
    if let Some(softwares) = doc.get("softwares").and_then(|i| i.as_array_of_tables()) {
        for sw in softwares {
            // Software-level
            if let Some(srcs) = sw.get("sources").and_then(|i| i.as_table())
                && srcs.contains_key(name)
                && let Some(n) = sw.get("name").and_then(|i| i.as_str())
            {
                result.push(n.to_string());
            }
            // Channel-level
            if let Some(chs) = sw.get("channels").and_then(|i| i.as_array_of_tables()) {
                for ch in chs {
                    if let Some(srcs) = ch.get("sources").and_then(|i| i.as_table())
                        && srcs.contains_key(name)
                        && let Some(n) = sw.get("name").and_then(|i| i.as_str())
                    {
                        result.push(n.to_string());
                    }
                }
            }
        }
    }
    result
}

/// Whether the core declares this parameter name for any built-in source kind.
///
/// `param_type()` deliberately falls back to `String` for names it does not
/// know, so it cannot be used alone to tell "declared as a string" from
/// "unknown": treating the latter as a string would stop `arg3` or a
/// custom-source key from ever being inferred as a number.
fn is_declared_param(name: &str) -> bool {
    static NAMES: std::sync::OnceLock<std::collections::HashSet<&'static str>> =
        std::sync::OnceLock::new();
    let names = NAMES.get_or_init(|| {
        instckr_core::ALL_BUILTIN_KINDS
            .iter()
            .filter_map(|k| instckr_core::known_param_names_for(k))
            .flatten()
            .collect()
    });
    names.contains(name)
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
fn json_to_typed_toml(param_name: impl AsRef<str>, val: &serde_json::Value) -> Value {
    let name = param_name.as_ref();
    if let serde_json::Value::String(text) = val
        && is_declared_param(name)
        && instckr_core::param_type(name) == instckr_core::ParamType::String
    {
        return Value::from(text.as_str());
    }
    serde_to_toml_value(val)
}

fn serde_to_toml_value(val: &serde_json::Value) -> Value {
    match val {
        serde_json::Value::String(s) => {
            if let Ok(b) = s.parse::<bool>() {
                Value::from(b)
            } else if let Ok(i) = s.parse::<i64>() {
                Value::from(i)
            } else if let Ok(f) = s.parse::<f64>() {
                Value::from(f)
            } else {
                Value::from(s.as_str())
            }
        }
        serde_json::Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Value::from(i)
            } else if let Some(f) = n.as_f64() {
                Value::from(f)
            } else {
                Value::from(val.to_string())
            }
        }
        serde_json::Value::Bool(b) => Value::from(*b),
        serde_json::Value::Object(obj) => {
            let mut inline = toml_edit::InlineTable::new();
            for (k, v) in obj {
                inline.insert(k, json_to_typed_toml(k, v));
            }
            Value::InlineTable(inline)
        }
        serde_json::Value::Array(arr) => {
            let array: toml_edit::Array =
                arr.iter().map(|v| serde_to_toml_value(v).clone()).collect();
            Value::from(array)
        }
        serde_json::Value::Null => Value::from(""),
    }
}

/// Returns `true` when a JSON value represents an empty/unset parameter that
/// should be omitted from the TOML config rather than written as `""`.
fn is_empty_param(val: &serde_json::Value) -> bool {
    match val {
        serde_json::Value::String(s) => s.is_empty(),
        serde_json::Value::Object(m) => m.is_empty(),
        serde_json::Value::Array(a) => a.is_empty(),
        serde_json::Value::Null => true,
        _ => false,
    }
}

fn toml_item_to_json(item: &Item) -> serde_json::Value {
    match item {
        Item::Value(v) => toml_value_to_json(v),
        Item::Table(t) => {
            let mut map = serde_json::Map::new();
            for (k, v) in t.iter() {
                map.insert(k.to_string(), toml_item_to_json(v));
            }
            serde_json::Value::Object(map)
        }
        Item::ArrayOfTables(arr) => serde_json::Value::Array(
            arr.iter()
                .map(|t| {
                    let mut map = serde_json::Map::new();
                    for (k, v) in t.iter() {
                        map.insert(k.to_string(), toml_item_to_json(v));
                    }
                    serde_json::Value::Object(map)
                })
                .collect(),
        ),
        _ => serde_json::Value::Null,
    }
}

fn toml_value_to_json(v: &Value) -> serde_json::Value {
    match v {
        Value::String(s) => serde_json::Value::String(s.value().to_string()),
        Value::Integer(i) => serde_json::json!(i.value()),
        Value::Float(f) => serde_json::json!(f.value()),
        Value::Boolean(b) => serde_json::Value::Bool(*b.value()),
        Value::Datetime(dt) => serde_json::Value::String(dt.to_string()),
        Value::Array(arr) => serde_json::Value::Array(arr.iter().map(toml_value_to_json).collect()),
        Value::InlineTable(t) => {
            let mut map = serde_json::Map::new();
            for (k, v) in t.iter() {
                map.insert(k.to_string(), toml_value_to_json(v));
            }
            serde_json::Value::Object(map)
        }
    }
}

/// Apply a three-state description update to a TOML table entry:
/// `None`   = unchanged
/// `Some("")` = remove the key
/// `Some(non-empty)` = set the value
fn apply_description(entry: &mut Table, key: &str, description: &Option<String>) {
    match description {
        Some(d) if !d.is_empty() => {
            entry[key] = Item::Value(Value::from(d.as_str()));
        }
        Some(_) => {
            entry.remove(key);
        }
        None => { /* unchanged */ }
    }
}

fn doc_to_json(doc: &DocumentMut) -> serde_json::Value {
    let mut map = serde_json::Map::new();

    // Softwares
    if let Some(softwares) = doc.get("softwares").and_then(|i| i.as_array_of_tables()) {
        let sw_list: Vec<serde_json::Value> = softwares
            .iter()
            .map(|sw| {
                let mut sw_map = serde_json::Map::new();
                if let Some(id) = sw.get("id").and_then(|i| i.as_str()) {
                    sw_map.insert("id".into(), serde_json::Value::String(id.to_string()));
                }
                if let Some(name) = sw.get("name").and_then(|i| i.as_str()) {
                    sw_map.insert("name".into(), serde_json::Value::String(name.to_string()));
                }
                if let Some(d) = sw.get("description").and_then(|i| i.as_str()) {
                    sw_map.insert(
                        "description".into(),
                        serde_json::Value::String(d.to_string()),
                    );
                }
                if let Some(chs) = sw.get("channels").and_then(|i| i.as_array_of_tables()) {
                    let ch_list: Vec<serde_json::Value> = chs
                        .iter()
                        .map(|ch| {
                            let mut ch_map = serde_json::Map::new();
                            if let Some(n) = ch.get("name").and_then(|i| i.as_str()) {
                                ch_map.insert(
                                    "name".into(),
                                    serde_json::Value::String(n.to_string()),
                                );
                            }
                            if let Some(d) = ch.get("description").and_then(|i| i.as_str()) {
                                ch_map.insert(
                                    "description".into(),
                                    serde_json::Value::String(d.to_string()),
                                );
                            }
                            if let Some(srcs) = ch.get("sources").and_then(|i| i.as_table()) {
                                let mut srcs_map = serde_json::Map::new();
                                for (sk, sv) in srcs.iter() {
                                    srcs_map.insert(sk.to_string(), toml_item_to_json(sv));
                                }
                                ch_map
                                    .insert("sources".into(), serde_json::Value::Object(srcs_map));
                            }
                            serde_json::Value::Object(ch_map)
                        })
                        .collect();
                    sw_map.insert("channels".into(), serde_json::Value::Array(ch_list));
                }
                // Software-level sources
                if let Some(srcs) = sw.get("sources").and_then(|i| i.as_table()) {
                    let mut srcs_map = serde_json::Map::new();
                    for (sk, sv) in srcs.iter() {
                        srcs_map.insert(sk.to_string(), toml_item_to_json(sv));
                    }
                    sw_map.insert("sources".into(), serde_json::Value::Object(srcs_map));
                }
                serde_json::Value::Object(sw_map)
            })
            .collect();
        map.insert("softwares".into(), serde_json::Value::Array(sw_list));
    }

    // Custom sources
    if let Some(sources) = doc.get("sources").and_then(|i| i.as_array_of_tables()) {
        let cs_list: Vec<serde_json::Value> = sources
            .iter()
            .map(|cs| {
                let mut cs_map = serde_json::Map::new();
                if let Some(n) = cs.get("name").and_then(|i| i.as_str()) {
                    cs_map.insert("name".into(), serde_json::Value::String(n.to_string()));
                }
                if let Some(b) = cs.get("base").and_then(|i| i.as_str()) {
                    cs_map.insert("base".into(), serde_json::Value::String(b.to_string()));
                }
                if let Some(d) = cs.get("description").and_then(|i| i.as_str()) {
                    cs_map.insert(
                        "description".into(),
                        serde_json::Value::String(d.to_string()),
                    );
                }
                if let Some(args) = cs.get("args").and_then(|i| i.as_array_of_tables()) {
                    let args_list: Vec<serde_json::Value> = args
                        .iter()
                        .map(|a| {
                            let mut a_map = serde_json::Map::new();
                            if let Some(an) = a.get("name").and_then(|i| i.as_str()) {
                                a_map.insert(
                                    "name".into(),
                                    serde_json::Value::String(an.to_string()),
                                );
                            }
                            if let Some(r) = a.get("required").and_then(|i| i.as_bool()) {
                                a_map.insert("required".into(), serde_json::Value::Bool(r));
                            } else {
                                a_map.insert("required".into(), serde_json::Value::Bool(false));
                            }
                            if let Some(d) = a.get("description").and_then(|i| i.as_str()) {
                                a_map.insert(
                                    "description".into(),
                                    serde_json::Value::String(d.to_string()),
                                );
                            }
                            serde_json::Value::Object(a_map)
                        })
                        .collect();
                    cs_map.insert("args".into(), serde_json::Value::Array(args_list));
                }
                if let Some(params) = cs.get("params").and_then(|i| i.as_table()) {
                    let mut p_map = serde_json::Map::new();
                    for (k, v) in params.iter() {
                        p_map.insert(k.to_string(), toml_item_to_json(v));
                    }
                    cs_map.insert("params".into(), serde_json::Value::Object(p_map));
                }
                serde_json::Value::Object(cs_map)
            })
            .collect();
        map.insert("custom_sources".into(), serde_json::Value::Array(cs_list));
    }

    // Config
    if let Some(config) = doc.get("config").and_then(|i| i.as_table()) {
        let mut c_map = serde_json::Map::new();
        for (k, v) in config.iter() {
            c_map.insert(k.to_string(), toml_item_to_json(v));
        }
        map.insert("config".into(), serde_json::Value::Object(c_map));
    }

    serde_json::Value::Object(map)
}

// ── Tauri Commands ───────────────────────────────────────────────────────

#[tauri::command]
pub async fn get_repository_json(state: State<'_, AppState>) -> Result<String, String> {
    let rt = state.runtime.lock().map_err(|e| e.to_string())?.clone();
    let doc = read_doc(&rt)?;
    let json = doc_to_json(&doc);
    serde_json::to_string_pretty(&json).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_source_kinds() -> Vec<String> {
    vec![
        "github-release".into(),
        "github-tag".into(),
        "github-repo".into(),
        "winget".into(),
        "webpage-tag".into(),
        "webpage-text".into(),
        "fixed-link".into(),
        "external-command".into(),
        "json".into(),
        "sourceforge-release".into(),
        "webpage-script".into(),
    ]
}

#[tauri::command]
pub async fn add_software(
    state: State<'_, AppState>,
    sw_id: String,
    sw_name: String,
    description: Option<String>,
) -> Result<(), String> {
    let rt = state.runtime.lock().map_err(|e| e.to_string())?.clone();
    let mut doc = read_doc(&rt)?;
    let softwares = softwares_mut(&mut doc);

    if softwares.iter().any(|t| t["id"].as_str() == Some(&sw_id)) {
        return Err(format!("software '{sw_id}' already exists"));
    }

    let mut entry = Table::new();
    entry["id"] = Item::Value(Value::from(sw_id.as_str()));
    entry["name"] = Item::Value(Value::from(sw_name.as_str()));
    if let Some(ref d) = description
        && !d.is_empty()
    {
        entry["description"] = Item::Value(Value::from(d.as_str()));
    }
    let mut channel = Table::new();
    channel["name"] = Item::Value(Value::from("stable"));
    let mut channels = ArrayOfTables::new();
    channels.push(channel);
    entry["channels"] = Item::ArrayOfTables(channels);
    softwares.push(entry);
    write_doc(&rt, &doc)
}

#[tauri::command]
pub async fn remove_software(state: State<'_, AppState>, sw_id: String) -> Result<(), String> {
    let rt = state.runtime.lock().map_err(|e| e.to_string())?.clone();
    let mut doc = read_doc(&rt)?;
    let softwares = softwares_mut(&mut doc);
    if !remove_from_array(softwares, |t| t["id"].as_str() == Some(&sw_id)) {
        return Err(format!("software '{sw_id}' not found"));
    }
    write_doc(&rt, &doc)
}

#[tauri::command]
pub async fn add_channel(
    state: State<'_, AppState>,
    sw_id: String,
    channel_name: String,
    description: Option<String>,
) -> Result<(), String> {
    let rt = state.runtime.lock().map_err(|e| e.to_string())?.clone();
    let mut doc = read_doc(&rt)?;
    let entry = find_software_mut(softwares_mut(&mut doc), &sw_id)?;
    let channels = channels_mut(entry);

    if channels
        .iter()
        .any(|t| t["name"].as_str() == Some(&channel_name))
    {
        return Err(format!(
            "channel '{channel_name}' already exists in '{sw_id}'"
        ));
    }

    let mut ch = Table::new();
    ch["name"] = Item::Value(Value::from(channel_name.as_str()));
    if let Some(ref d) = description
        && !d.is_empty()
    {
        ch["description"] = Item::Value(Value::from(d.as_str()));
    }
    channels.push(ch);
    write_doc(&rt, &doc)
}

#[tauri::command]
pub async fn remove_channel(
    state: State<'_, AppState>,
    sw_id: String,
    channel_name: String,
) -> Result<(), String> {
    let rt = state.runtime.lock().map_err(|e| e.to_string())?.clone();
    let mut doc = read_doc(&rt)?;
    let entry = find_software_mut(softwares_mut(&mut doc), &sw_id)?;
    let channels = channels_mut(entry);
    if !remove_from_array(channels, |t| t["name"].as_str() == Some(&channel_name)) {
        return Err(format!("channel '{channel_name}' not found in '{sw_id}'"));
    }
    write_doc(&rt, &doc)
}

#[tauri::command]
pub async fn add_source(
    state: State<'_, AppState>,
    sw_id: String,
    channel_name: String,
    kind: String,
    params_json: String,
) -> Result<(), String> {
    let rt = state.runtime.lock().map_err(|e| e.to_string())?.clone();
    let mut doc = read_doc(&rt)?;
    let entry = find_software_mut(softwares_mut(&mut doc), &sw_id)?;

    let target = if channel_name.is_empty() {
        sources_mut(entry)
    } else {
        let channels = channels_mut(entry);
        let ch = find_channel_mut(channels, &channel_name)?;
        sources_mut(ch)
    };

    if target.contains_key(&kind) {
        return Err(format!("source '{kind}' already exists"));
    }

    let params: serde_json::Map<String, serde_json::Value> =
        serde_json::from_str(&params_json).map_err(|e| format!("invalid params JSON: {e}"))?;

    let mut source_table = Table::new();
    for (key, val) in params {
        if is_empty_param(&val) {
            continue;
        }
        source_table[&key] = Item::Value(json_to_typed_toml(&key, &val));
    }
    target[&kind] = Item::Table(source_table);

    write_doc(&rt, &doc)
}

#[tauri::command]
pub async fn remove_source(
    state: State<'_, AppState>,
    sw_id: String,
    channel_name: String,
    kind: String,
) -> Result<(), String> {
    let rt = state.runtime.lock().map_err(|e| e.to_string())?.clone();
    let mut doc = read_doc(&rt)?;
    let entry = find_software_mut(softwares_mut(&mut doc), &sw_id)?;

    let target = if channel_name.is_empty() {
        sources_mut(entry)
    } else {
        let channels = channels_mut(entry);
        let ch = find_channel_mut(channels, &channel_name)?;
        sources_mut(ch)
    };

    if target.remove(&kind).is_none() {
        return Err(format!("source '{kind}' not found"));
    }

    write_doc(&rt, &doc)
}

#[tauri::command]
pub async fn update_software(
    state: State<'_, AppState>,
    sw_id: String,
    sw_name: String,
    description: Option<String>,
) -> Result<(), String> {
    let rt = state.runtime.lock().map_err(|e| e.to_string())?.clone();
    let mut doc = read_doc(&rt)?;
    let entry = find_software_mut(softwares_mut(&mut doc), &sw_id)?;
    entry["name"] = Item::Value(Value::from(sw_name.as_str()));
    apply_description(entry, "description", &description);
    write_doc(&rt, &doc)
}

#[tauri::command]
pub async fn update_channel(
    state: State<'_, AppState>,
    sw_id: String,
    channel_name: String,
    new_name: String,
    description: Option<String>,
) -> Result<(), String> {
    let rt = state.runtime.lock().map_err(|e| e.to_string())?.clone();
    let mut doc = read_doc(&rt)?;
    let entry = find_software_mut(softwares_mut(&mut doc), &sw_id)?;
    let channels = channels_mut(entry);
    let ch = find_channel_mut(channels, &channel_name)?;
    ch["name"] = Item::Value(Value::from(new_name.as_str()));
    apply_description(ch, "description", &description);
    write_doc(&rt, &doc)
}

#[tauri::command]
pub async fn update_source(
    state: State<'_, AppState>,
    sw_id: String,
    channel_name: String,
    kind: String,
    params_json: String,
) -> Result<(), String> {
    let rt = state.runtime.lock().map_err(|e| e.to_string())?.clone();
    let mut doc = read_doc(&rt)?;
    let entry = find_software_mut(softwares_mut(&mut doc), &sw_id)?;

    let target = if channel_name.is_empty() {
        sources_mut(entry)
    } else {
        let channels = channels_mut(entry);
        let ch = find_channel_mut(channels, &channel_name)?;
        sources_mut(ch)
    };

    let params: serde_json::Map<String, serde_json::Value> =
        serde_json::from_str(&params_json).map_err(|e| format!("invalid params JSON: {e}"))?;

    let mut source_table = Table::new();
    for (key, val) in params {
        source_table[&key] = Item::Value(json_to_typed_toml(&key, &val));
    }
    // Preserve reserved keys (download, download-url) that the frontend does not send
    if let Some(existing) = target.get(&kind).and_then(|i| i.as_table()) {
        for preserve in ["download", "download-url"] {
            if existing.contains_key(preserve) {
                source_table[preserve] = existing[preserve].clone();
            }
        }
    }
    target[&kind] = Item::Table(source_table);

    write_doc(&rt, &doc)
}

#[tauri::command]
pub async fn add_custom_source(
    state: State<'_, AppState>,
    name: String,
    base: String,
    description: Option<String>,
    args_json: String,
    params_json: String,
) -> Result<(), String> {
    let rt = state.runtime.lock().map_err(|e| e.to_string())?.clone();
    let mut doc = read_doc(&rt)?;
    let sources = custom_sources_mut(&mut doc);

    if sources.iter().any(|t| t["name"].as_str() == Some(&name)) {
        return Err(format!("custom source '{name}' already exists"));
    }

    if instckr_core::param_hints_for(&base).is_none() {
        return Err(format!("base '{base}' is not a valid built-in source type"));
    }

    let mut entry = Table::new();
    entry["name"] = Item::Value(Value::from(name.as_str()));
    entry["base"] = Item::Value(Value::from(base.as_str()));
    if let Some(ref d) = description
        && !d.is_empty()
    {
        entry["description"] = Item::Value(Value::from(d.as_str()));
    }

    // Parse and add args
    let args: Vec<serde_json::Value> =
        serde_json::from_str(&args_json).map_err(|e| format!("invalid args JSON: {e}"))?;
    if !args.is_empty() {
        let mut args_aot = ArrayOfTables::new();
        for arg in args {
            let mut a = Table::new();
            if let Some(name_val) = arg.get("name").and_then(|v| v.as_str()) {
                a["name"] = Item::Value(Value::from(name_val));
            }
            a["required"] = Item::Value(Value::from(
                arg.get("required")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false),
            ));
            if let Some(d) = arg.get("description").and_then(|v| v.as_str())
                && !d.is_empty()
            {
                a["description"] = Item::Value(Value::from(d));
            }
            args_aot.push(a);
        }
        entry["args"] = Item::ArrayOfTables(args_aot);
    }

    // Parse and add params
    let params: serde_json::Map<String, serde_json::Value> =
        serde_json::from_str(&params_json).map_err(|e| format!("invalid params JSON: {e}"))?;
    if !params.is_empty() {
        entry["params"] = Item::Table(custom_params_table(params));
    }

    sources.push(entry);
    write_doc(&rt, &doc)
}

#[tauri::command]
pub async fn remove_custom_source(state: State<'_, AppState>, name: String) -> Result<(), String> {
    let rt = state.runtime.lock().map_err(|e| e.to_string())?.clone();
    let mut doc = read_doc(&rt)?;

    // Check if any software uses this custom source
    {
        let in_use = custom_in_use_softwares(&doc, &name);
        if !in_use.is_empty() {
            return Err(format!(
                "cannot remove custom source '{name}': used by software: {}",
                in_use.join(", ")
            ));
        }
    }

    let sources = custom_sources_mut(&mut doc);
    if !remove_from_array(sources, |t| t["name"].as_str() == Some(&name)) {
        return Err(format!("custom source '{name}' not found"));
    }
    write_doc(&rt, &doc)
}

#[tauri::command]
pub async fn update_custom_source(
    state: State<'_, AppState>,
    name: String,
    new_name: Option<String>,
    base: String,
    description: Option<String>,
    args_json: String,
    params_json: String,
) -> Result<(), String> {
    let rt = state.runtime.lock().map_err(|e| e.to_string())?.clone();
    let mut doc = read_doc(&rt)?;

    // Check for duplicate name before mutable access
    if let Some(ref nm) = new_name
        && nm != &name
    {
        let exists = doc
            .get("sources")
            .and_then(|i| i.as_array_of_tables())
            .map(|s| s.iter().any(|t| t["name"].as_str() == Some(nm)))
            .unwrap_or(false);
        if exists {
            return Err(format!("custom source '{nm}' already exists"));
        }
    }

    if instckr_core::param_hints_for(&base).is_none() {
        return Err(format!("base '{base}' is not a valid built-in source type"));
    }

    // Phase 1: update the custom source entry itself
    let did_rename = {
        let sources = custom_sources_mut(&mut doc);
        let entry = find_custom_mut(sources, &name)?;

        let renamed = if let Some(ref nm) = new_name {
            if nm != &name {
                entry["name"] = Item::Value(Value::from(nm.as_str()));
                true
            } else {
                false
            }
        } else {
            false
        };

        entry["base"] = Item::Value(Value::from(base.as_str()));
        apply_description(entry, "description", &description);

        // Update args
        if entry.contains_key("args") {
            entry.remove("args");
        }
        let args: Vec<serde_json::Value> =
            serde_json::from_str(&args_json).map_err(|e| format!("invalid args JSON: {e}"))?;
        if !args.is_empty() {
            let mut args_aot = ArrayOfTables::new();
            for arg in args {
                let mut a = Table::new();
                if let Some(name_val) = arg.get("name").and_then(|v| v.as_str()) {
                    a["name"] = Item::Value(Value::from(name_val));
                }
                a["required"] = Item::Value(Value::from(
                    arg.get("required")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false),
                ));
                if let Some(d) = arg.get("description").and_then(|v| v.as_str())
                    && !d.is_empty()
                {
                    a["description"] = Item::Value(Value::from(d));
                }
                args_aot.push(a);
            }
            entry["args"] = Item::ArrayOfTables(args_aot);
        }

        // Update params
        if entry.contains_key("params") {
            entry.remove("params");
        }
        let params: serde_json::Map<String, serde_json::Value> =
            serde_json::from_str(&params_json).map_err(|e| format!("invalid params JSON: {e}"))?;
        if !params.is_empty() {
            entry["params"] = Item::Table(custom_params_table(params));
        }

        renamed
    };

    // Phase 2: sync references if renamed (entry/sources borrows released)
    if did_rename {
        rename_source_kind_in_softwares(
            &mut doc,
            &name,
            new_name.as_ref().ok_or_else(|| {
                "internal error: new_name was Some for did_rename but is now None".to_string()
            })?,
        )?;
    }

    write_doc(&rt, &doc)
}

// ── Arg commands ───────────────────────────────────────────────────────────

#[tauri::command]
pub async fn add_custom_arg(
    state: State<'_, AppState>,
    name: String,
    arg_name: String,
    required: bool,
    description: Option<String>,
) -> Result<(), String> {
    let rt = state.runtime.lock().map_err(|e| e.to_string())?.clone();
    let mut doc = read_doc(&rt)?;
    let sources = custom_sources_mut(&mut doc);
    let entry = find_custom_mut(sources, &name)?;
    let args = entry["args"]
        .or_insert(Item::ArrayOfTables(ArrayOfTables::new()))
        .as_array_of_tables_mut()
        .expect("args key was just inserted as ArrayOfTables");
    let mut a = Table::new();
    a["name"] = Item::Value(Value::from(arg_name.as_str()));
    a["required"] = Item::Value(Value::from(required));
    if let Some(ref d) = description
        && !d.is_empty()
    {
        a["description"] = Item::Value(Value::from(d.as_str()));
    }
    args.push(a);
    write_doc(&rt, &doc)
}

#[tauri::command]
pub async fn remove_custom_arg(
    state: State<'_, AppState>,
    name: String,
    arg_name: String,
) -> Result<(), String> {
    let rt = state.runtime.lock().map_err(|e| e.to_string())?.clone();
    let mut doc = read_doc(&rt)?;
    let sources = custom_sources_mut(&mut doc);
    let entry = find_custom_mut(sources, &name)?;
    let args = entry["args"]
        .as_array_of_tables_mut()
        .ok_or_else(|| format!("no args found for custom source '{name}'"))?;
    if !remove_from_array(args, |t| t["name"].as_str() == Some(&arg_name)) {
        return Err(format!(
            "arg '{arg_name}' not found in custom source '{name}'"
        ));
    }
    write_doc(&rt, &doc)
}

// ── Conditional params management ──────────────────────────────────────────

#[tauri::command]
pub async fn add_custom_condition(
    state: State<'_, AppState>,
    name: String,
    arg: String,
    condition: String,
    params_json: String,
) -> Result<(), String> {
    let rt = state.runtime.lock().map_err(|e| e.to_string())?.clone();
    let mut doc = read_doc(&rt)?;
    let sources = custom_sources_mut(&mut doc);
    let entry = find_custom_mut(sources, &name)?;

    let if_arr = entry["params"]["if"]
        .or_insert(Item::ArrayOfTables(ArrayOfTables::new()))
        .as_array_of_tables_mut()
        .expect("params.if key was just inserted as ArrayOfTables");

    let pos = if_arr.iter().position(|t| {
        t["condition"].as_str() == Some(&condition) && t["arg"].as_str() == Some(&arg)
    });

    let params: serde_json::Map<String, serde_json::Value> =
        serde_json::from_str(&params_json).map_err(|e| format!("invalid params JSON: {e}"))?;

    let conditional = if let Some(p) = pos {
        if_arr
            .get_mut(p)
            .expect("pos confirmed by position() above")
    } else {
        let mut t = Table::new();
        t["condition"] = Item::Value(Value::from(condition.as_str()));
        t["arg"] = Item::Value(Value::from(arg.as_str()));
        if_arr.push(t);
        if_arr
            .get_mut(if_arr.len() - 1)
            .expect("just pushed a new entry to non-empty array")
    };

    let mut inline = toml_edit::InlineTable::new();
    // Preserve existing params if updating
    if let Some(existing) = conditional["params"].as_inline_table() {
        for (k, v) in existing.iter() {
            inline.insert(k, v.clone());
        }
    }
    for (k, v) in &params {
        if is_empty_param(v) {
            continue;
        }
        inline.insert(k, json_to_typed_toml(k, v));
    }
    conditional["params"] = Item::Value(Value::InlineTable(inline));

    write_doc(&rt, &doc)
}

#[tauri::command]
pub async fn remove_custom_condition(
    state: State<'_, AppState>,
    name: String,
    arg: String,
    condition: String,
) -> Result<(), String> {
    let rt = state.runtime.lock().map_err(|e| e.to_string())?.clone();
    let mut doc = read_doc(&rt)?;
    let sources = custom_sources_mut(&mut doc);
    let entry = find_custom_mut(sources, &name)?;

    let if_arr = entry["params"]["if"]
        .as_array_of_tables_mut()
        .ok_or_else(|| format!("no conditional params found for custom source '{name}'"))?;

    let found = remove_from_array(if_arr, |t| {
        t["condition"].as_str() == Some(&condition) && t["arg"].as_str() == Some(&arg)
    });

    if !found {
        return Err(format!(
            "conditional (arg='{arg}', condition='{condition}') not found"
        ));
    }

    // Remove the `if` key entirely if no conditions remain
    if if_arr.is_empty()
        && let Some(params) = entry["params"].as_table_mut()
    {
        params.remove("if");
    }

    write_doc(&rt, &doc)
}

// ── Move commands ──────────────────────────────────────────────────────────

fn move_in_array(array: &mut ArrayOfTables, from_idx: usize, to_idx: usize) -> Result<(), String> {
    if from_idx >= array.len() || to_idx >= array.len() {
        return Err("index out of bounds".into());
    }
    let mut entries: Vec<Table> = array.iter().cloned().collect();
    let entry = entries.remove(from_idx);
    entries.insert(to_idx, entry);
    array.clear();
    for e in entries {
        array.push(e);
    }
    Ok(())
}

#[tauri::command]
pub async fn move_software(
    state: State<'_, AppState>,
    sw_id: String,
    direction: String,
) -> Result<(), String> {
    let rt = state.runtime.lock().map_err(|e| e.to_string())?.clone();
    let mut doc = read_doc(&rt)?;
    let softwares = softwares_mut(&mut doc);
    let pos = softwares
        .iter()
        .position(|t| t["id"].as_str() == Some(&sw_id))
        .ok_or_else(|| format!("software '{sw_id}' not found"))?;
    let new_pos = match direction.as_str() {
        "up" if pos > 0 => pos - 1,
        "down" if pos < softwares.len() - 1 => pos + 1,
        _ => return Err("cannot move further".into()),
    };
    move_in_array(softwares, pos, new_pos)?;
    write_doc(&rt, &doc)
}

#[tauri::command]
pub async fn move_channel(
    state: State<'_, AppState>,
    sw_id: String,
    channel_name: String,
    direction: String,
) -> Result<(), String> {
    let rt = state.runtime.lock().map_err(|e| e.to_string())?.clone();
    let mut doc = read_doc(&rt)?;
    let entry = find_software_mut(softwares_mut(&mut doc), &sw_id)?;
    let channels = channels_mut(entry);
    let pos = channels
        .iter()
        .position(|t| t["name"].as_str() == Some(&channel_name))
        .ok_or_else(|| format!("channel '{channel_name}' not found"))?;
    let new_pos = match direction.as_str() {
        "up" if pos > 0 => pos - 1,
        "down" if pos < channels.len() - 1 => pos + 1,
        _ => return Err("cannot move further".into()),
    };
    move_in_array(channels, pos, new_pos)?;
    write_doc(&rt, &doc)
}

#[tauri::command]
pub async fn move_custom_source(
    state: State<'_, AppState>,
    name: String,
    direction: String,
) -> Result<(), String> {
    let rt = state.runtime.lock().map_err(|e| e.to_string())?.clone();
    let mut doc = read_doc(&rt)?;
    let sources = custom_sources_mut(&mut doc);
    let pos = sources
        .iter()
        .position(|t| t["name"].as_str() == Some(&name))
        .ok_or_else(|| format!("custom source '{name}' not found"))?;
    let new_pos = match direction.as_str() {
        "up" if pos > 0 => pos - 1,
        "down" if pos < sources.len() - 1 => pos + 1,
        _ => return Err("cannot move further".into()),
    };
    move_in_array(sources, pos, new_pos)?;
    write_doc(&rt, &doc)
}

// ── Config commands ────────────────────────────────────────────────────────

#[tauri::command]
pub async fn add_config(state: State<'_, AppState>, source_type: String) -> Result<(), String> {
    let rt = state.runtime.lock().map_err(|e| e.to_string())?.clone();
    let mut doc = read_doc(&rt)?;
    let config = config_mut(&mut doc);
    if config.contains_key(&source_type) {
        return Err(format!("config for '{source_type}' already exists"));
    }
    config[&source_type] = Item::Table(Table::new());
    write_doc(&rt, &doc)
}

#[tauri::command]
pub async fn remove_config(state: State<'_, AppState>, source_type: String) -> Result<(), String> {
    let rt = state.runtime.lock().map_err(|e| e.to_string())?.clone();
    let mut doc = read_doc(&rt)?;
    let config = config_mut(&mut doc);
    if config.remove(&source_type).is_none() {
        return Err(format!("config for '{source_type}' not found"));
    }
    write_doc(&rt, &doc)
}

#[tauri::command]
pub async fn set_config(
    state: State<'_, AppState>,
    source_type: String,
    params_json: String,
) -> Result<(), String> {
    let rt = state.runtime.lock().map_err(|e| e.to_string())?.clone();
    let mut doc = read_doc(&rt)?;
    let config = config_mut(&mut doc);
    let entry = find_config_source_mut(config, &source_type)?;
    let params: serde_json::Map<String, serde_json::Value> =
        serde_json::from_str(&params_json).map_err(|e| format!("invalid params JSON: {e}"))?;
    for key in entry.iter().map(|(k, _)| k.to_string()).collect::<Vec<_>>() {
        entry.remove(&key);
    }
    for (key, val) in params {
        if is_empty_param(&val) {
            continue;
        }
        entry[&key] = Item::Value(json_to_typed_toml(&key, &val));
    }
    write_doc(&rt, &doc)
}

// ── Source params info ─────────────────────────────────────────────────────

#[tauri::command]
pub async fn get_source_params_info(
    state: State<'_, AppState>,
    kind: String,
) -> Result<String, String> {
    let rt = state.runtime.lock().map_err(|e| e.to_string())?.clone();
    let doc = read_doc(&rt)?;

    #[derive(serde::Serialize)]
    struct ConditionalRule {
        condition: String,
        arg: String,
        params: std::collections::HashMap<String, String>,
    }

    #[derive(serde::Serialize)]
    struct SourceParamsInfo {
        kind: String,
        base: String,
        description: Option<String>,
        params: Vec<String>,
        is_custom: bool,
        /// Params defined by the custom source itself (not inherited from base).
        custom_params: Vec<String>,
        /// Default values for params that the custom source pre-fills.
        defaults: std::collections::HashMap<String, String>,
        /// Custom source arg names (from [[sources.args]]), required by convention.
        args: Vec<String>,
        /// Descriptions for custom source args (arg name -> description).
        arg_descriptions: std::collections::HashMap<String, String>,
        /// Conditional injection rules: when an arg meets the condition, these params are auto-filled.
        conditionals: Vec<ConditionalRule>,
    }

    // Check if kind is a custom source
    if let Some(sources) = doc.get("sources").and_then(|i| i.as_array_of_tables()) {
        for cs in sources {
            if cs.get("name").and_then(|i| i.as_str()) == Some(&kind) {
                let description = cs
                    .get("description")
                    .and_then(|i| i.as_str())
                    .filter(|s| !s.is_empty())
                    .map(String::from);
                let base = cs
                    .get("base")
                    .and_then(|i| i.as_str())
                    .unwrap_or("")
                    .to_string();
                let mut params: Vec<String> = known_param_names_for(&base)
                    .unwrap_or_default()
                    .into_iter()
                    .map(String::from)
                    .collect();
                let mut custom_params = Vec::new();
                let mut defaults = std::collections::HashMap::new();
                let mut conditionals = Vec::new();
                let mut args = Vec::new();
                let mut arg_descriptions = std::collections::HashMap::new();
                // Collect args (required params that the user must fill when using this custom source)
                if let Some(arr) = cs.get("args").and_then(|i| i.as_array_of_tables()) {
                    for arg in arr.iter() {
                        if let Some(name) = arg.get("name").and_then(|i| i.as_str()) {
                            args.push(name.to_string());
                            if !params.contains(&name.to_string()) {
                                params.push(name.to_string());
                                custom_params.push(name.to_string());
                            }
                            if let Some(d) = arg.get("description").and_then(|i| i.as_str())
                                && !d.is_empty()
                            {
                                arg_descriptions.insert(name.to_string(), d.to_string());
                            }
                        }
                    }
                }
                // Add custom source's own params and default values
                if let Some(p) = cs.get("params").and_then(|i| i.as_table()) {
                    for (k, v) in p.iter() {
                        if k == "description" || k == "download-url" || k == "download" {
                            continue;
                        }
                        if k == "if" {
                            // Conditional params — record both flat defaults (for unfilled check)
                            // and structured rules (so frontend can evaluate conditions dynamically)
                            if let Some(arr) = v.as_array_of_tables() {
                                for cond in arr {
                                    let cond_cond = cond
                                        .get("condition")
                                        .and_then(|i| i.as_str())
                                        .unwrap_or("")
                                        .to_string();
                                    let cond_arg = cond
                                        .get("arg")
                                        .and_then(|i| i.as_str())
                                        .unwrap_or("")
                                        .to_string();
                                    let mut cond_params = std::collections::HashMap::new();
                                    if let Some(cp) = cond.get("params").and_then(|i| i.as_table())
                                    {
                                        for (ck, cv) in cp.iter() {
                                            cond_params.insert(ck.to_string(), cv.to_string());
                                            defaults.insert(ck.to_string(), cv.to_string());
                                        }
                                    }
                                    conditionals.push(ConditionalRule {
                                        condition: cond_cond,
                                        arg: cond_arg,
                                        params: cond_params,
                                    });
                                }
                            }
                            continue;
                        }
                        if !params.contains(&k.to_string()) {
                            params.push(k.to_string());
                            custom_params.push(k.to_string());
                        }
                        // Record default value
                        defaults.insert(k.to_string(), v.to_string());
                    }
                }
                return serde_json::to_string(&SourceParamsInfo {
                    kind,
                    base,
                    description,
                    params,
                    is_custom: true,
                    custom_params,
                    defaults,
                    args,
                    arg_descriptions,
                    conditionals,
                })
                .map_err(|e| e.to_string());
            }
        }
    }

    // Built-in type
    let params: Vec<String> = known_param_names_for(&kind)
        .unwrap_or_default()
        .into_iter()
        .map(String::from)
        .collect();
    if params.is_empty() && !kind.is_empty() {
        return Err(format!("unknown source kind '{kind}'"));
    }
    serde_json::to_string(&SourceParamsInfo {
        kind: kind.clone(),
        base: kind,
        description: None,
        params,
        is_custom: false,
        custom_params: vec![],
        defaults: std::collections::HashMap::new(),
        args: vec![],
        arg_descriptions: std::collections::HashMap::new(),
        conditionals: vec![],
    })
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn unset_config_param(
    state: State<'_, AppState>,
    source_type: String,
    key: String,
) -> Result<(), String> {
    let rt = state.runtime.lock().map_err(|e| e.to_string())?.clone();
    let mut doc = read_doc(&rt)?;
    let config = config_mut(&mut doc);
    let entry = find_config_source_mut(config, &source_type)?;
    entry.remove(&key);
    write_doc(&rt, &doc)
}

// ── Resolved source params ─────────────────────────────────────────────────

#[derive(serde::Serialize)]
struct ResolvedParam {
    key: String,
    value: Option<String>,
    source: String,
}

#[tauri::command]
pub async fn get_resolved_source_params(
    state: State<'_, AppState>,
    sw_id: String,
    channel_name: String,
    kind: String,
) -> Result<String, String> {
    let rt = state.runtime.lock().map_err(|e| e.to_string())?.clone();
    let doc = read_doc(&rt)?;
    let mut resolved: Vec<ResolvedParam> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();

    let push_param = |resolved: &mut Vec<ResolvedParam>,
                      seen: &mut std::collections::HashSet<String>,
                      key: &str,
                      value: Option<&str>,
                      source: &str| {
        // "description" / "download-url" / "download" are reserved meta keys
        if key == "description" || key == "download-url" || key == "download" {
            return;
        }
        if seen.insert(key.to_string()) {
            resolved.push(ResolvedParam {
                key: key.to_string(),
                value: value.map(String::from),
                source: source.to_string(),
            });
        }
    };

    // 1. Channel-level sources
    if let Some(softwares) = doc.get("softwares").and_then(|i| i.as_array_of_tables()) {
        for sw in softwares {
            if sw.get("id").and_then(|i| i.as_str()) != Some(&sw_id) {
                continue;
            }
            // Channel-level
            if let Some(chs) = sw.get("channels").and_then(|i| i.as_array_of_tables()) {
                for ch in chs {
                    if ch.get("name").and_then(|i| i.as_str()) != Some(&channel_name) {
                        continue;
                    }
                    if let Some(srcs) = ch.get("sources").and_then(|i| i.as_table())
                        && let Some(src) = srcs.get(&kind).and_then(|i| i.as_table())
                    {
                        for (k, v) in src.iter() {
                            if let Some(s) = v.as_str() {
                                push_param(&mut resolved, &mut seen, k, Some(s), "channel");
                            }
                        }
                    }
                }
            }

            // 2. Software-level sources (same kind)
            if let Some(srcs) = sw.get("sources").and_then(|i| i.as_table())
                && let Some(src) = srcs.get(&kind).and_then(|i| i.as_table())
            {
                for (k, v) in src.iter() {
                    if let Some(s) = v.as_str() {
                        push_param(&mut resolved, &mut seen, k, Some(s), "software");
                    }
                }
            }
            break;
        }
    }

    // 3. Custom source template params
    if let Some(sources) = doc.get("sources").and_then(|i| i.as_array_of_tables()) {
        for cs in sources {
            if cs.get("name").and_then(|i| i.as_str()) != Some(&kind) {
                continue;
            }
            if let Some(params) = cs.get("params").and_then(|i| i.as_table()) {
                for (k, v) in params.iter() {
                    if let Some(s) = v.as_str() {
                        push_param(&mut resolved, &mut seen, k, Some(s), "custom-source");
                    }
                }
            }
            // Also get base type and check repo config
            if let Some(base) = cs.get("base").and_then(|i| i.as_str()) {
                // 4. Repo-level [config] defaults
                if let Some(config) = doc.get("config").and_then(|i| i.as_table())
                    && let Some(entry) = config.get(base).and_then(|i| i.as_table())
                {
                    for (k, v) in entry.iter() {
                        if let Some(s) = v.as_str() {
                            push_param(&mut resolved, &mut seen, k, Some(s), "repo-config");
                        }
                    }
                }
            }
            break;
        }
    } else {
        // Not a custom source — check repo config for the base type directly
        if let Some(config) = doc.get("config").and_then(|i| i.as_table())
            && let Some(entry) = config.get(&kind).and_then(|i| i.as_table())
        {
            for (k, v) in entry.iter() {
                if let Some(s) = v.as_str() {
                    push_param(&mut resolved, &mut seen, k, Some(s), "repo-config");
                }
            }
        }
    }

    // Collect all known params for this source type
    let all_params = {
        let mut params: Vec<String> = known_param_names_for(&kind)
            .unwrap_or_default()
            .into_iter()
            .map(String::from)
            .collect();
        // If custom source, merge base type params
        if let Some(sources) = doc.get("sources").and_then(|i| i.as_array_of_tables()) {
            for cs in sources {
                if cs.get("name").and_then(|i| i.as_str()) == Some(&kind) {
                    if let Some(base) = cs.get("base").and_then(|i| i.as_str()) {
                        let base_params: Vec<String> = known_param_names_for(base)
                            .unwrap_or_default()
                            .into_iter()
                            .map(String::from)
                            .collect();
                        for p in base_params {
                            if !params.contains(&p) {
                                params.push(p);
                            }
                        }
                    }
                    if let Some(p) = cs.get("params").and_then(|i| i.as_table()) {
                        for (k, _) in p.iter() {
                            if k == "description" || k == "download-url" || k == "download" {
                                continue;
                            }
                            if !params.contains(&k.to_string()) {
                                params.push(k.to_string());
                            }
                        }
                    }
                    break;
                }
            }
        }
        params
    };

    #[derive(serde::Serialize)]
    struct ResolvedResult {
        params: Vec<ResolvedParam>,
        all_params: Vec<String>,
        missing: Vec<String>,
    }

    let missing: Vec<String> = all_params
        .iter()
        .filter(|k| !resolved.iter().any(|r| &r.key == *k))
        .cloned()
        .collect();

    serde_json::to_string(&ResolvedResult {
        params: resolved,
        all_params,
        missing,
    })
    .map_err(|e| e.to_string())
}

// ── Download URL management (channel sources only) ──────────────────────────

fn download_array_mut<'a>(
    target: &'a mut Table,
    kind: &str,
) -> Result<&'a mut ArrayOfTables, String> {
    let src = target[kind]
        .or_insert(Item::Table(Table::new()))
        .as_table_mut()
        .ok_or_else(|| format!("source '{kind}' is not a table"))?;
    if !src.contains_key("download") {
        src["download"] = Item::ArrayOfTables(ArrayOfTables::new());
    }
    src["download"]
        .as_array_of_tables_mut()
        .ok_or_else(|| "'download' is not an array of tables".to_string())
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn add_download_entry(
    state: State<'_, AppState>,
    sw_id: String,
    channel_name: String,
    kind: String,
    url: Option<String>,
    url_raw: Option<String>,
    glob: Option<String>,
    prefix_type: Option<String>,
    description: Option<String>,
) -> Result<(), String> {
    let has = [url.is_some(), url_raw.is_some(), glob.is_some()];
    if has.iter().filter(|&&x| x).count() != 1 {
        return Err("exactly one of url, url_raw, or glob is required".to_string());
    }
    let rt = state.runtime.lock().map_err(|e| e.to_string())?.clone();
    let mut doc = read_doc(&rt)?;
    let entry = find_software_mut(softwares_mut(&mut doc), &sw_id)?;
    let channels = channels_mut(entry);
    let ch = find_channel_mut(channels, &channel_name)?;
    let sources = sources_mut(ch);
    let arr = download_array_mut(sources, &kind)?;
    let mut tbl = Table::new();
    if let Some(u) = &url {
        tbl["url"] = Item::Value(Value::from(u.as_str()));
    }
    if let Some(r) = &url_raw {
        tbl["url-raw"] = Item::Value(Value::from(r.as_str()));
    }
    if let Some(g) = &glob {
        tbl["glob"] = Item::Value(Value::from(g.as_str()));
    }
    if let Some(p) = &prefix_type {
        tbl["prefix-type"] = Item::Value(Value::from(p.as_str()));
    }
    if let Some(d) = &description {
        tbl["description"] = Item::Value(Value::from(d.as_str()));
    }
    arr.push(tbl);
    write_doc(&rt, &doc)
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn modify_download_entry(
    state: State<'_, AppState>,
    sw_id: String,
    channel_name: String,
    kind: String,
    index: usize,
    url: Option<String>,
    url_raw: Option<String>,
    glob: Option<String>,
    prefix_type: Option<String>,
    description: Option<String>,
) -> Result<(), String> {
    let has = [url.is_some(), url_raw.is_some(), glob.is_some()];
    if has.iter().filter(|&&x| x).count() > 1 {
        return Err("only one of url, url_raw, or glob can be specified".to_string());
    }
    let idx = index.checked_sub(1).ok_or("index must be >= 1")?;
    let rt = state.runtime.lock().map_err(|e| e.to_string())?.clone();
    let mut doc = read_doc(&rt)?;
    let entry = find_software_mut(softwares_mut(&mut doc), &sw_id)?;
    let channels = channels_mut(entry);
    let ch = find_channel_mut(channels, &channel_name)?;
    let sources = sources_mut(ch);
    let arr = download_array_mut(sources, &kind)?;
    let total = arr.len();
    let entry = arr
        .get_mut(idx)
        .ok_or_else(|| format!("index {index} out of range (only {total} entries exist)"))?;
    if url.is_some() {
        entry["url"] = Item::Value(Value::from(url.as_deref().unwrap_or("")));
        entry.remove("url-raw");
        entry.remove("glob");
    }
    if url_raw.is_some() {
        entry["url-raw"] = Item::Value(Value::from(url_raw.as_deref().unwrap_or("")));
        entry.remove("url");
        entry.remove("glob");
    }
    if glob.is_some() {
        entry["glob"] = Item::Value(Value::from(glob.as_deref().unwrap_or("")));
        entry.remove("url");
        entry.remove("url-raw");
    }
    if let Some(p) = &prefix_type {
        entry["prefix-type"] = Item::Value(Value::from(p.as_str()));
    }
    if let Some(d) = &description {
        if d.is_empty() {
            entry.remove("description");
        } else {
            entry["description"] = Item::Value(Value::from(d.as_str()));
        }
    }
    write_doc(&rt, &doc)
}

#[tauri::command]
pub async fn remove_download_entry(
    state: State<'_, AppState>,
    sw_id: String,
    channel_name: String,
    kind: String,
    index: usize,
) -> Result<(), String> {
    let idx = index.checked_sub(1).ok_or("index must be >= 1")?;
    let rt = state.runtime.lock().map_err(|e| e.to_string())?.clone();
    let mut doc = read_doc(&rt)?;
    let entry = find_software_mut(softwares_mut(&mut doc), &sw_id)?;
    let channels = channels_mut(entry);
    let ch = find_channel_mut(channels, &channel_name)?;
    let sources = sources_mut(ch);
    let arr = download_array_mut(sources, &kind)?;
    if idx >= arr.len() {
        return Err(format!(
            "index {index} out of range (only {} entries exist)",
            arr.len()
        ));
    }
    arr.remove(idx);
    write_doc(&rt, &doc)
}

// ── Bulk download entries ─────────────────────────────────────────────────

#[derive(serde::Deserialize)]
struct SetEntryInput {
    url: Option<String>,
    url_raw: Option<String>,
    glob: Option<String>,
    prefix_type: Option<String>,
    description: Option<String>,
}

#[tauri::command]
pub async fn set_download_entries(
    state: State<'_, AppState>,
    sw_id: String,
    channel_name: String,
    kind: String,
    entries_json: String,
) -> Result<(), String> {
    let entries: Vec<SetEntryInput> =
        serde_json::from_str(&entries_json).map_err(|e| format!("invalid entries JSON: {e}"))?;
    // Validate: exactly one of url/url_raw/glob per entry
    for (i, e) in entries.iter().enumerate() {
        let count = [e.url.is_some(), e.url_raw.is_some(), e.glob.is_some()]
            .iter()
            .filter(|&&x| x)
            .count();
        if count != 1 {
            return Err(format!(
                "entry #{}: exactly one of url, url_raw, or glob required",
                i + 1
            ));
        }
    }

    let rt = state.runtime.lock().map_err(|e| e.to_string())?.clone();
    let mut doc = read_doc(&rt)?;
    let entry = find_software_mut(softwares_mut(&mut doc), &sw_id)?;
    let channels = channels_mut(entry);
    let ch = find_channel_mut(channels, &channel_name)?;
    let sources = sources_mut(ch);

    // Remove existing download entries
    if let Some(src) = sources.get_mut(&kind).and_then(|i| i.as_table_mut()) {
        src.remove("download");
    }

    // Add new entries
    if !entries.is_empty() {
        let mut arr = ArrayOfTables::new();
        for e in entries {
            let mut tbl = Table::new();
            if let Some(u) = &e.url {
                tbl["url"] = Item::Value(Value::from(u.as_str()));
            }
            if let Some(r) = &e.url_raw {
                tbl["url-raw"] = Item::Value(Value::from(r.as_str()));
            }
            if let Some(g) = &e.glob {
                tbl["glob"] = Item::Value(Value::from(g.as_str()));
            }
            if let Some(p) = &e.prefix_type
                && !p.is_empty()
            {
                tbl["prefix-type"] = Item::Value(Value::from(p.as_str()));
            }
            if let Some(d) = &e.description
                && !d.is_empty()
            {
                tbl["description"] = Item::Value(Value::from(d.as_str()));
            }
            arr.push(tbl);
        }
        let src = sources[&kind]
            .or_insert(Item::Table(Table::new()))
            .as_table_mut()
            .ok_or_else(|| format!("source '{}' is not a table", kind))?;
        src["download"] = Item::ArrayOfTables(arr);
    }

    write_doc(&rt, &doc)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn as_toml(name: &str, value: serde_json::Value) -> String {
        json_to_typed_toml(name, &value).to_string()
    }

    /// Regression: a text input always arrives as a JSON string, and the raw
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
            let out = as_toml(name, json!(text));
            assert_eq!(
                out,
                format!("\"{text}\""),
                "'{name}' must stay a string, got {out}"
            );
        }
    }

    #[test]
    fn declared_bool_params_still_accept_true_and_false() {
        // `include-prerelease` is declared as a Bool; the UI sends the string
        // "true", which has to become a TOML boolean.
        assert_eq!(as_toml("include-prerelease", json!("true")), "true");
        assert_eq!(as_toml("entire-tag", json!("false")), "false");
    }

    #[test]
    fn declared_number_params_still_accept_numbers() {
        // `timeout` and `sha-length` declare a Number hint, so a numeric entry
        // stays numeric.
        assert_eq!(as_toml("timeout", json!("30")), "30");
        assert_eq!(as_toml("sha-length", json!("12")), "12");
    }

    /// Names the core does not know (numbered `external-command` args, custom
    /// source keys, header entries) keep the old inference, because there is no
    /// declared type to honour.
    #[test]
    fn unknown_params_fall_back_to_inference() {
        assert_eq!(as_toml("arg3", json!("7")), "7");
        assert_eq!(as_toml("arg3", json!("true")), "true");
        assert_eq!(as_toml("some-custom-key", json!("hello")), "\"hello\"");
    }

    #[test]
    fn nested_containers_still_convert() {
        let out = as_toml("headers", json!({"Referer": "https://example.com"}));
        assert!(out.contains("Referer"), "{out}");
        assert!(out.contains("https://example.com"), "{out}");
    }
}
