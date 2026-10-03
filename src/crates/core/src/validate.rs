//! Checking a parsed configuration for problems that parsing alone cannot catch:
//! unknown source kinds, missing required parameters, contradictory version
//! types, unreachable `[[sources]]` definitions.
//!
//! Problems are returned, never printed;
//! [`Instance::validate`](crate::instance::Instance::validate) is the entry point
//! that frontends use.

use std::collections::{HashMap, HashSet};

use serde::Serialize;

use crate::data::{ParamCondition, Repository, SourceConfig, SourceKind, TOMLTable};
use crate::params::{ParamHint, ParamType};
use crate::sources::param_hints_for;

/// A single validation issue with structured context for JSON output.
#[derive(Debug, Clone, Serialize)]
pub struct ValidationIssue {
    /// The software the issue was found in, when it is about one.
    pub software: Option<String>,
    /// The channel, when the issue is about a channel-level setting.
    pub channel: Option<String>,
    /// The source, when the issue is about one source instance.
    pub source: Option<String>,
    /// The problem, phrased for a user. [`ValidationIssue::location`] renders the
    /// `software/channel/source` part as a prefix.
    pub description: String,
}

impl ValidationIssue {
    /// A human-readable prefix naming where the issue is, e.g.
    /// `"software 'vim.vim', channel 'stable': "`.
    ///
    /// Returns an empty string when no location is known, so callers can always
    /// concatenate it in front of [`ValidationIssue::description`].
    pub fn location(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if let Some(ref sw) = self.software {
            parts.push(format!("software '{sw}'"));
        }
        if let Some(ref ch) = self.channel {
            parts.push(format!("channel '{ch}'"));
        }
        if let Some(ref src) = self.source {
            parts.push(format!("source '{src}'"));
        }
        if parts.is_empty() {
            String::new()
        } else {
            format!("{}: ", parts.join(", "))
        }
    }
}

/// Internal context carried through the validation call chain.
struct Ctx {
    software: Option<String>,
    channel: Option<String>,
    source: Option<String>,
}

impl Ctx {
    fn new() -> Self {
        Self {
            software: None,
            channel: None,
            source: None,
        }
    }

    fn issue(&self, description: String) -> ValidationIssue {
        ValidationIssue {
            software: self.software.clone(),
            channel: self.channel.clone(),
            source: self.source.clone(),
            description,
        }
    }
}

/// Validate a parsed `repo.toml` configuration and return a list of issues.
/// Returns an empty `Vec` when no issues are found.
pub fn validate_config(config: &Repository) -> Vec<ValidationIssue> {
    let mut issues: Vec<ValidationIssue> = Vec::new();

    // 1. At least one software entry
    if config.softwares.is_empty() {
        issues.push(Ctx::new().issue("no [[softwares]] entries defined".to_string()));
    }

    // 2. Duplicate software IDs
    let mut seen_ids = HashSet::new();
    for sw in &config.softwares {
        if !seen_ids.insert(sw.id.as_str()) {
            issues.push(
                Ctx {
                    software: Some(sw.id.clone()),
                    ..Ctx::new()
                }
                .issue("duplicate id".to_string()),
            );
        }
    }

    // 3. Collect custom source names for reference checking
    let custom_source_names: HashSet<&str> = config
        .custom_sources
        .iter()
        .map(|cs| cs.name.as_str())
        .collect();

    // 4. Validate [config] section
    for (kind, params) in &config.default_config {
        validate_source_params(
            &Ctx {
                source: Some(kind.to_string()),
                ..Ctx::new()
            },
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
                &Ctx {
                    software: Some(sw.id.clone()),
                    source: Some(kind.to_string()),
                    ..Ctx::new()
                },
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
                    &Ctx {
                        software: Some(sw.id.clone()),
                        channel: Some(ch.name.clone()),
                        source: Some(kind.to_string()),
                    },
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
    for cs in &config.custom_sources {
        let base_kind_str = cs.base.to_string();
        if let Some(hints) = param_hints_for(&base_kind_str) {
            validate_params_against_hints(
                &Ctx {
                    source: Some(cs.name.clone()),
                    ..Ctx::new()
                },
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
                    &Ctx {
                        source: Some(format!("{} (if {})", cs.name, cond_label)),
                        ..Ctx::new()
                    },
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
    ctx: &Ctx,
    kind: &SourceKind,
    params: &TOMLTable,
    custom_source_names: &HashSet<&str>,
    check_required: bool,
    issues: &mut Vec<ValidationIssue>,
) {
    // ── Special rules for external-command ──
    if matches!(kind, SourceKind::ExternalCommand) {
        let has_args_array = params.contains_key("args")
            && matches!(params.get("args"), Some(toml::Value::Array(a)) if !a.is_empty());
        let has_arg_n = params
            .keys()
            .any(|k| k.starts_with("arg") && k[3..].parse::<usize>().is_ok());
        if has_args_array && has_arg_n {
            issues.push(
                ctx.issue(
                    "cannot use both `args` array and `arg<N>` numbered keys at the same time"
                        .to_string(),
                ),
            );
        }
    }

    match kind {
        SourceKind::Custom(name) => {
            if !custom_source_names.contains(name.as_str()) {
                issues.push(ctx.issue(format!(
                    "custom source '{}' is not defined in [[sources]]",
                    name
                )));
            }
        }
        _ => {
            if let Some(hints) = param_hints_for(&kind.to_string()) {
                validate_params_against_hints(ctx, params, hints, check_required, issues);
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
    ctx: &Ctx,
    params: &TOMLTable,
    hints: &[ParamHint],
    check_required: bool,
    issues: &mut Vec<ValidationIssue>,
) {
    let hint_map: HashMap<&str, &ParamHint> = hints.iter().map(|h| (h.name, h)).collect();

    // Required params must be present (unless skipped for template contexts).
    // When the table is just a structural container (only sub-keys like `download`),
    // emit a single warning instead of individual missing-param noise.
    if check_required {
        if has_source_params(params) {
            for hint in hints {
                if hint.required && !params.contains_key(hint.name) {
                    issues.push(ctx.issue(format!("missing required parameter '{}'", hint.name)));
                }
            }
        } else if !params.is_empty() {
            // Table exists but has no source parameters — likely a
            // download-container or a potential typo.
            issues.push(ctx.issue("table exists but has no source parameters".to_string()));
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
        if is_external_command_arg(key, ctx) {
            continue;
        }

        match hint_map.get(key.as_str()) {
            Some(hint) => {
                validate_param_value(ctx, key, value, hint, issues);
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
                        issues.push(ctx.issue(format!(
                            "unknown parameter '{}', did you mean '{}'?",
                            key, similar
                        )));
                    }
                    None => {
                        issues.push(ctx.issue(format!("unknown parameter '{}'", key)));
                    }
                }
            }
        }
    }
}

/// Check if `key` is an `argN` pattern in an `external-command` source context.
fn is_external_command_arg(key: &str, ctx: &Ctx) -> bool {
    ctx.source
        .as_deref()
        .is_some_and(|s| s.contains("external-command"))
        && key.starts_with("arg")
        && key[3..].parse::<usize>().is_ok()
}

/// Validate a single parameter value against its `ParamHint`.
fn validate_param_value(
    ctx: &Ctx,
    key: &str,
    value: &toml::Value,
    hint: &ParamHint,
    issues: &mut Vec<ValidationIssue>,
) {
    // Template-key params may contain `{placeholder}` — skip type checking.
    if hint.template_key {
        return;
    }

    match hint.param_type {
        ParamType::String => match value {
            toml::Value::String(s) => {
                if !hint.choices.is_empty() && !hint.choices.contains(&s.as_str()) {
                    issues.push(ctx.issue(format!(
                        "'{}' has invalid value '{}', expected one of: {}",
                        key,
                        s,
                        hint.choices.join(", ")
                    )));
                }
            }
            _ => {
                issues.push(ctx.issue(format!(
                    "'{}' should be a string, got {}",
                    key,
                    toml_type_name(value)
                )));
            }
        },
        ParamType::Bool => {
            if !matches!(value, toml::Value::Boolean(_)) {
                issues.push(ctx.issue(format!(
                    "'{}' should be a boolean, got {}",
                    key,
                    toml_type_name(value)
                )));
            }
        }
        ParamType::Number => {
            if !matches!(value, toml::Value::Integer(_) | toml::Value::Float(_)) {
                issues.push(ctx.issue(format!(
                    "'{}' should be a number, got {}",
                    key,
                    toml_type_name(value)
                )));
            }
        }
        ParamType::Json => match value {
            toml::Value::String(_) | toml::Value::Table(_) => {}
            _ => {
                issues.push(ctx.issue(format!(
                    "'{}' should be a string or table, got {}",
                    key,
                    toml_type_name(value)
                )));
            }
        },
        ParamType::Array => {
            if !matches!(value, toml::Value::Array(_)) {
                issues.push(ctx.issue(format!(
                    "'{}' should be an array, got {}",
                    key,
                    toml_type_name(value)
                )));
            }
        }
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
