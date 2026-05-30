use instckr_core::{Param, RuntimeError};
use std::collections::HashMap;

type TOMLTable = HashMap<String, toml::Value>;

// ── Test structs ──────────────────────────────────────────────────────────

/// A source with a choice-restricted field.
#[derive(Param, Debug)]
#[param_source("test-choices")]
#[allow(dead_code)]
struct TestChoicesParams {
    /// Type of thing to fetch.
    #[param(toml = "type", type = ParamType::String, required, choices = ["tag", "title"])]
    pub release_type: String,
    /// Optional version type with known values.
    #[param(toml = "version-type", type = ParamType::String, choices = ["text", "dotted", "date", "datetime"])]
    pub version_type: Option<String>,
    /// Free-text field, no restrictions.
    #[param(toml = "url", type = ParamType::String, required)]
    pub url: String,
}

/// A source with only required choice fields.
#[derive(Param, Debug)]
#[param_source("test-required-choices")]
struct TestRequiredChoicesParams {
    /// HTTP method with known values.
    #[param(toml = "method", type = ParamType::String, required, choices = ["GET", "POST"])]
    pub method: String,
}

/// A source with empty choices (no restriction).
#[derive(Param, Debug)]
#[param_source("test-empty-choices")]
struct TestEmptyChoicesParams {
    /// Field with empty choices list.
    #[param(toml = "any", type = ParamType::String, choices = [])]
    pub any: Option<String>,
}

// ── Helper ────────────────────────────────────────────────────────────────

fn table(pairs: &[(&str, &str)]) -> TOMLTable {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), toml::Value::String(v.to_string())))
        .collect()
}

// ── check_choices unit tests ──────────────────────────────────────────────

#[test]
fn check_choices_valid() {
    assert!(instckr_core::params::check_choices("type", "tag", &["tag", "title"]).is_ok());
    assert!(instckr_core::params::check_choices("type", "title", &["tag", "title"]).is_ok());
}

#[test]
fn check_choices_invalid() {
    let err =
        instckr_core::params::check_choices("type", "invalid", &["tag", "title"]).unwrap_err();
    assert!(matches!(err, RuntimeError::InvalidValue(_)));
    let msg = err.to_string();
    assert!(msg.contains("type"));
    assert!(msg.contains("invalid"));
    assert!(msg.contains("tag"));
    assert!(msg.contains("title"));
}

#[test]
fn check_choices_empty_choices_always_ok() {
    assert!(instckr_core::params::check_choices("x", "anything", &[]).is_ok());
    assert!(instckr_core::params::check_choices("x", "", &[]).is_ok());
}

// ── ParamHint choices metadata tests ──────────────────────────────────────

#[test]
fn test_choices_params_have_correct_hints() {
    let hints = <TestChoicesParams as Param>::param_hints();

    let type_hint = hints.iter().find(|h| h.name == "type").unwrap();
    assert_eq!(type_hint.choices, &["tag", "title"]);

    let vt_hint = hints.iter().find(|h| h.name == "version-type").unwrap();
    assert_eq!(vt_hint.choices, &["text", "dotted", "date", "datetime"]);

    let url_hint = hints.iter().find(|h| h.name == "url").unwrap();
    assert!(url_hint.choices.is_empty());
}

#[test]
fn test_choices_params_have_descriptions() {
    let hints = <TestChoicesParams as Param>::param_hints();
    for h in hints {
        assert!(
            !h.description.is_empty(),
            "param '{}' should have a description",
            h.name
        );
    }
}

#[test]
fn test_required_choices_params_have_correct_choices() {
    let hints = <TestRequiredChoicesParams as Param>::param_hints();
    let method_hint = hints.iter().find(|h| h.name == "method").unwrap();
    assert_eq!(method_hint.choices, &["GET", "POST"]);
    assert!(method_hint.required);
}

#[test]
fn test_empty_choices_list_means_no_restriction() {
    let hints = <TestEmptyChoicesParams as Param>::param_hints();
    let any_hint = hints.iter().find(|h| h.name == "any").unwrap();
    assert!(any_hint.choices.is_empty());
}

// ── from_table choices validation tests ───────────────────────────────────

#[test]
fn from_table_accepts_valid_choice() {
    let cfg = table(&[("type", "tag"), ("url", "https://example.com")]);
    let params = TestChoicesParams::from_table(&cfg).unwrap();
    assert_eq!(params.release_type, "tag");
}

#[test]
fn from_table_rejects_invalid_choice() {
    let cfg = table(&[("type", "invalid"), ("url", "https://example.com")]);
    let err = TestChoicesParams::from_table(&cfg).unwrap_err();
    assert!(matches!(err, RuntimeError::InvalidValue(_)));
    let msg = err.to_string();
    assert!(msg.contains("type"));
    assert!(msg.contains("invalid"));
}

#[test]
fn from_table_accepts_valid_optional_choice() {
    let cfg = table(&[("type", "tag"), ("url", "x"), ("version-type", "date")]);
    let params = TestChoicesParams::from_table(&cfg).unwrap();
    assert_eq!(params.version_type, Some("date".to_string()));
}

#[test]
fn from_table_rejects_invalid_optional_choice() {
    let cfg = table(&[("type", "tag"), ("url", "x"), ("version-type", "bad")]);
    let err = TestChoicesParams::from_table(&cfg).unwrap_err();
    assert!(matches!(err, RuntimeError::InvalidValue(_)));
}

#[test]
fn from_table_accepts_missing_optional_choice() {
    let cfg = table(&[("type", "tag"), ("url", "x")]);
    let params = TestChoicesParams::from_table(&cfg).unwrap();
    assert_eq!(params.version_type, None);
}

#[test]
fn from_table_accepts_empty_choices_any_value() {
    let cfg = table(&[("any", "whatever")]);
    let params = TestEmptyChoicesParams::from_table(&cfg).unwrap();
    assert_eq!(params.any, Some("whatever".to_string()));
}

#[test]
fn from_table_required_rejects_invalid_choice() {
    let cfg = table(&[("method", "DELETE")]);
    let err = TestRequiredChoicesParams::from_table(&cfg).unwrap_err();
    assert!(matches!(err, RuntimeError::InvalidValue(_)));
    let msg = err.to_string();
    assert!(msg.contains("method"));
    assert!(msg.contains("DELETE"));
}

#[test]
fn from_table_required_accepts_valid_choice() {
    let cfg = table(&[("method", "GET")]);
    let params = TestRequiredChoicesParams::from_table(&cfg).unwrap();
    assert_eq!(params.method, "GET");
}
