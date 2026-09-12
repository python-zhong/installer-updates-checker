//! Guards `schema/repo.schema.json` against drifting away from the code.
//!
//! The schema is hand-maintained (there is no generator) and nothing else in
//! the repository reads it, so it can silently fall behind the source types and
//! parameters the tool actually accepts. That matters because the file is
//! consumed by external tooling (editors, validators) which then rejects valid
//! configuration — or accepts invalid configuration.

use std::collections::BTreeSet;

const SCHEMA: &str = include_str!("../../../../schema/repo.schema.json");

fn schema_json() -> serde_json::Value {
    serde_json::from_str(SCHEMA).expect("schema/repo.schema.json must be valid JSON")
}

/// Collect every object key that appears under `$defs.params` — each one is a
/// built-in source type the schema can validate params for.
fn schema_source_kinds(schema: &serde_json::Value) -> BTreeSet<String> {
    let mut kinds = BTreeSet::new();
    // The params definition is keyed by source type. Handle both the direct
    // `properties` shape and a pattern-properties shape so the test does not
    // depend on an incidental layout choice.
    let params = &schema["$defs"]["params"];
    for key in ["properties", "patternProperties"] {
        if let Some(map) = params.get(key).and_then(|v| v.as_object()) {
            for name in map.keys() {
                kinds.insert(name.trim_matches(['^', '$', '\\']).to_string());
            }
        }
    }
    kinds
}

#[test]
fn schema_is_valid_json() {
    let schema = schema_json();
    assert!(
        schema.get("$schema").is_some(),
        "schema should declare $schema"
    );
    assert_eq!(
        schema["type"], "object",
        "repo.toml is a TOML document / object"
    );
}

/// Every source type the code supports must be validate-able by the schema.
/// A stale schema is worse than no schema: editors will flag a valid config.
#[test]
fn every_builtin_source_kind_is_covered_by_the_schema() {
    let schema = schema_json();
    let raw = schema.to_string();
    let missing: Vec<&str> = instckr_core::ALL_BUILTIN_KINDS
        .iter()
        .copied()
        .filter(|kind| !raw.contains(&format!("\"{kind}\"")))
        .collect();
    assert!(
        missing.is_empty(),
        "these source types are missing from schema/repo.schema.json: {missing:?}"
    );
}

/// The schema must not advertise source types the code has removed.
#[test]
fn schema_does_not_advertise_unknown_source_kinds() {
    let schema = schema_json();
    let known: BTreeSet<&str> = instckr_core::ALL_BUILTIN_KINDS.iter().copied().collect();
    let unknown: Vec<String> = schema_source_kinds(&schema)
        .into_iter()
        .filter(|k| {
            // Only judge keys that look like a source type name.
            k.contains('-') && !known.contains(k.as_str())
        })
        .collect();
    assert!(
        unknown.is_empty(),
        "schema/repo.schema.json validates params for unknown source types: {unknown:?}"
    );
}

/// `version-type` has a fixed set of allowed values in the code; the schema
/// duplicates that list and must agree with it.
#[test]
fn schema_version_type_choices_match_the_code() {
    let schema = schema_json();
    let raw = schema.to_string();
    for allowed in [
        instckr_core::TYPE_TEXT,
        instckr_core::TYPE_DOTTED,
        instckr_core::TYPE_DATE,
        instckr_core::TYPE_DATETIME,
    ] {
        assert!(
            raw.contains(&format!("\"{allowed}\"")),
            "version-type value '{allowed}' is accepted by the code but absent from the schema"
        );
    }
}
