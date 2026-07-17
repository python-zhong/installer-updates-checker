use std::collections::{HashMap, HashSet};

use crate::params::{ParamHint, ParamType};
use crate::repo::{ParamCondition, Repository, SourceConfig, SourceKind, TOMLTable};
use crate::sources::param_hints_for;

/// Validate a parsed `repo.toml` configuration and return a list of issue messages.
/// Returns an empty `Vec` when no issues are found.
pub fn validate_config(config: &Repository) -> Vec<String> {
    let mut issues: Vec<String> = Vec::new();

    // 1. At least one software entry
    if config.softwares.is_empty() {
        issues.push("no [[softwares]] entries defined".to_string());
    }

    // 2. Duplicate software IDs
    let mut seen_ids = HashSet::new();
    for sw in &config.softwares {
        if !seen_ids.insert(sw.id.as_str()) {
            issues.push(format!("software '{}': duplicate id", sw.id));
        }
    }

    // 3. Collect custom source names for reference checking
    let custom_source_names: HashSet<&str> = config
        .costom_sources
        .iter()
        .map(|cs| cs.name.as_str())
        .collect();

    // 4. Validate [config] section
    for (kind, params) in &config.default_config {
        validate_source_params(
            &format!("[config], source '{}'", kind),
            kind,
            params,
            &custom_source_names,
            true, // [config] has no inheritance above — full checks
            &mut issues,
        );
    }

    // 5. Validate each software's sources and channels (with inheritance)
    for sw in &config.softwares {
        // Software-level sources: merge [config] -> software.
        // When the software has channels, software-level params are just a
        // base for inheritance — skip required-param checks.
        let sw_check_required = sw.channels.is_empty();
        for (kind, sw_params) in &sw.source_configs {
            let merged = merge_params(&config.default_config, kind, Some(sw_params), None);
            validate_source_params(
                &format!("software '{}', source '{}'", sw.id, kind),
                kind,
                &merged,
                &custom_source_names,
                sw_check_required,
                &mut issues,
            );
        }
        // Channel-level sources: merge [config] -> software -> channel
        for ch in &sw.channels {
            for (kind, ch_params) in &ch.sources {
                let sw_params = sw.source_configs.get(kind);
                let merged = merge_params(&config.default_config, kind, sw_params, Some(ch_params));
                validate_source_params(
                    &format!(
                        "software '{}', channel '{}', source '{}'",
                        sw.id, ch.name, kind
                    ),
                    kind,
                    &merged,
                    &custom_source_names,
                    true, // channel-level: full required checks
                    &mut issues,
                );
            }
        }
    }

    // 6. Validate custom source definitions' params against their base kind.
    //    Custom source params are templates — required checks are skipped.
    for cs in &config.costom_sources {
        let base_kind_str = cs.base.to_string();
        if let Some(hints) = param_hints_for(&base_kind_str) {
            validate_params_against_hints(
                &format!("[[sources]] '{}', params", cs.name),
                &cs.params,
                hints,
                false, // skip required checks — params are templates
                &mut issues,
            );
        }
        for (cond, cond_params) in &cs.conditional_params {
            let cond_label = match cond.condition {
                ParamCondition::Exists => format!("arg-exists({})", cond.arg),
                ParamCondition::NotExist => format!("arg-not-exist({})", cond.arg),
            };
            if let Some(hints) = param_hints_for(&base_kind_str) {
                validate_params_against_hints(
                    &format!("[[sources]] '{}', if {}", cs.name, cond_label),
                    cond_params,
                    hints,
                    false, // skip required checks — conditional params are templates
                    &mut issues,
                );
            }
        }
    }

    issues
}

// ---------------------------------------------------------------------------
// Internal helpers
// ---------------------------------------------------------------------------

/// Validate a source-kind/params pair, dispatching on whether the kind is built-in or custom.
fn validate_source_params(
    location: &str,
    kind: &SourceKind,
    params: &TOMLTable,
    custom_source_names: &HashSet<&str>,
    check_required: bool,
    issues: &mut Vec<String>,
) {
    match kind {
        SourceKind::Costom(name) => {
            if !custom_source_names.contains(name.as_str()) {
                issues.push(format!(
                    "{}: custom source '{}' is not defined in [[sources]]",
                    location, name
                ));
            }
        }
        _ => {
            if let Some(hints) = param_hints_for(&kind.to_string()) {
                validate_params_against_hints(location, params, hints, check_required, issues);
            }
        }
    }
}

/// Merge params from [config] → software → channel for a given source kind.
/// Returns a new `TOMLTable` with the layered params. Later layers override earlier ones.
fn merge_params(
    config: &SourceConfig,
    kind: &SourceKind,
    sw: Option<&TOMLTable>,
    ch: Option<&TOMLTable>,
) -> TOMLTable {
    let mut merged = TOMLTable::new();
    // Layer 1: [config]
    if let Some(cfg) = config.get(kind) {
        for (k, v) in cfg {
            merged.insert(k.clone(), v.clone());
        }
    }
    // Layer 2: software-level
    if let Some(sw) = sw {
        for (k, v) in sw {
            merged.insert(k.clone(), v.clone());
        }
    }
    // Layer 3: channel-level
    if let Some(ch) = ch {
        for (k, v) in ch {
            merged.insert(k.clone(), v.clone());
        }
    }
    merged
}

/// Check whether a `TOMLTable` contains any actual source parameters
/// (as opposed to just structural sub-keys like `download`, `description`).
/// Tables that only hold download entries or descriptions are containers,
/// not real source definitions.
fn has_source_params(params: &TOMLTable) -> bool {
    for (key, value) in params {
        if key == "description" || key == "download-url" || key == "download" {
            continue;
        }
        // Structural sub-keys (tables/arrays) are not source params.
        if matches!(value, toml::Value::Table(_) | toml::Value::Array(_)) {
            continue;
        }
        return true;
    }
    false
}

/// Validate a `TOMLTable` against the parameter hints for a specific source kind.
/// When `check_required` is false, missing required params are not flagged
/// (useful for custom source templates where params are filled at resolve time).
fn validate_params_against_hints(
    location: &str,
    params: &TOMLTable,
    hints: &[ParamHint],
    check_required: bool,
    issues: &mut Vec<String>,
) {
    let hint_map: HashMap<&str, &ParamHint> = hints.iter().map(|h| (h.name, h)).collect();

    // Required params must be present (unless skipped for template contexts).
    // When the table is just a structural container (only sub-keys like `download`),
    // emit a single warning instead of individual missing-param noise.
    if check_required {
        if has_source_params(params) {
            for hint in hints {
                if hint.required && !params.contains_key(hint.name) {
                    issues.push(format!(
                        "{}: missing required parameter '{}'",
                        location, hint.name
                    ));
                }
            }
        } else if !params.is_empty() {
            // Table exists but has no source parameters — likely a
            // download-container or a potential typo.
            issues.push(format!(
                "{}: table exists but has no source parameters",
                location
            ));
        }
    }

    // Validate each provided param
    for (key, value) in params {
        // Cross-cutting params valid on all sources
        if key == "description" {
            continue;
        }
        // download-url is an array-of-tables section, not a simple param
        if key == "download-url" {
            continue;
        }
        // argN params are dynamic and valid only on external-command
        if is_external_command_arg(key, location) {
            continue;
        }

        match hint_map.get(key.as_str()) {
            Some(hint) => {
                validate_param_value(location, key, value, hint, issues);
            }
            None => {
                // Tables (headers, env, etc.) may be handled by source-specific parsers
                // even when not in the param hints — skip them gracefully.
                if matches!(value, toml::Value::Table(_) | toml::Value::Array(_)) {
                    continue;
                }
                let suggestion = suggest_param(key, &hint_map);
                match suggestion {
                    Some(similar) => {
                        issues.push(format!(
                            "{}: unknown parameter '{}', did you mean '{}'?",
                            location, key, similar
                        ));
                    }
                    None => {
                        issues.push(format!("{}: unknown parameter '{}'", location, key));
                    }
                }
            }
        }
    }
}

/// Check if `key` is an `argN` pattern in an `external-command` source context.
fn is_external_command_arg(key: &str, location: &str) -> bool {
    location.contains("external-command")
        && key.starts_with("arg")
        && key[3..].parse::<usize>().is_ok()
}

/// Validate a single parameter value against its `ParamHint`.
fn validate_param_value(
    location: &str,
    key: &str,
    value: &toml::Value,
    hint: &ParamHint,
    issues: &mut Vec<String>,
) {
    // Template-key params may contain `{placeholder}` — skip type checking.
    if hint.template_key {
        return;
    }

    match hint.param_type {
        ParamType::String => match value {
            toml::Value::String(s) => {
                if !hint.choices.is_empty() && !hint.choices.contains(&s.as_str()) {
                    issues.push(format!(
                        "{}: '{}' has invalid value '{}', expected one of: {}",
                        location,
                        key,
                        s,
                        hint.choices.join(", ")
                    ));
                }
            }
            _ => {
                issues.push(format!(
                    "{}: '{}' should be a string, got {}",
                    location,
                    key,
                    toml_type_name(value)
                ));
            }
        },
        ParamType::Bool => {
            if !matches!(value, toml::Value::Boolean(_)) {
                issues.push(format!(
                    "{}: '{}' should be a boolean, got {}",
                    location,
                    key,
                    toml_type_name(value)
                ));
            }
        }
        ParamType::Number => {
            if !matches!(value, toml::Value::Integer(_) | toml::Value::Float(_)) {
                issues.push(format!(
                    "{}: '{}' should be a number, got {}",
                    location,
                    key,
                    toml_type_name(value)
                ));
            }
        }
        ParamType::Json => match value {
            toml::Value::String(_) | toml::Value::Table(_) => {}
            _ => {
                issues.push(format!(
                    "{}: '{}' should be a string or table, got {}",
                    location,
                    key,
                    toml_type_name(value)
                ));
            }
        },
    }
}

/// Return a human-readable name for a `toml::Value` variant.
fn toml_type_name(value: &toml::Value) -> &'static str {
    match value {
        toml::Value::String(_) => "string",
        toml::Value::Integer(_) => "integer",
        toml::Value::Float(_) => "float",
        toml::Value::Boolean(_) => "boolean",
        toml::Value::Datetime(_) => "datetime",
        toml::Value::Array(_) => "array",
        toml::Value::Table(_) => "table",
    }
}

/// Suggest a known parameter name via Levenshtein distance.
fn suggest_param(key: &str, hint_map: &HashMap<&str, &ParamHint>) -> Option<String> {
    let mut best: Option<(&str, usize)> = None;
    for &known in hint_map.keys() {
        let dist = levenshtein_distance(key, known);
        let threshold = std::cmp::max(key.len(), known.len()) / 2;
        if dist <= threshold && threshold > 0 {
            match best {
                Some((_, best_dist)) if dist < best_dist => best = Some((known, dist)),
                None => best = Some((known, dist)),
                _ => {}
            }
        }
    }
    best.map(|(name, _)| name.to_string())
}

/// Compute the Levenshtein (edit) distance between two strings.
fn levenshtein_distance(a: &str, b: &str) -> usize {
    let _a_len = a.chars().count();
    let b_len = b.chars().count();
    let mut prev_row: Vec<usize> = (0..=b_len).collect();
    let mut curr_row = vec![0; b_len + 1];

    for (i, ca) in a.chars().enumerate() {
        curr_row[0] = i + 1;
        for (j, cb) in b.chars().enumerate() {
            let cost = if ca == cb { 0 } else { 1 };
            curr_row[j + 1] = std::cmp::min(
                std::cmp::min(curr_row[j] + 1, prev_row[j + 1] + 1),
                prev_row[j] + cost,
            );
        }
        std::mem::swap(&mut prev_row, &mut curr_row);
    }
    prev_row[b_len]
}
