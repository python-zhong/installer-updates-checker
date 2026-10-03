//! Parameter metadata for source kinds.
//!
//! [`ParamHint`] describes one parameter (type, requiredness, choices, help text)
//! and [`Param`] is the trait the `#[derive(Param)]` macro implements for each
//! source's parameter struct, which is what
//! [`param_hints_for`](crate::sources::param_hints_for) and the GUI's form builder
//! read.

use serde::Serialize;

pub use instckr_derive::*;

use crate::common::RuntimeError;
use crate::data::TOMLTable;

/// The expected type of a source parameter value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum ParamType {
    /// Free-form text.
    String,
    /// `true` / `false`.
    Bool,
    /// A JSON document, stored as a string.
    Json,
    /// An integer or float.
    Number,
    /// A TOML array, e.g. `args = ["cmd", "arg"]`.
    Array,
}

/// Metadata describing one parameter of a source kind.
#[derive(Debug, Clone, Serialize)]
pub struct ParamHint {
    /// The parameter name as written in `repo.toml`.
    pub name: &'static str,
    /// The type the value must have.
    pub param_type: ParamType,
    /// Whether a source of this kind is unusable without it.
    pub required: bool,
    /// The values a frontend should offer, when the parameter is an enum. Empty
    /// means "free-form".
    pub choices: &'static [&'static str],
    /// One-line help text.
    pub description: &'static str,
    /// Whether the value is a template that may contain `{key}` placeholders.
    pub template_key: bool,
}

/// Trait for source-kind-specific parameter handling.
///
/// Each source kind defines a `*Params` struct with typed fields matching its
/// TOML configuration keys. The struct implements this trait to provide:
/// - Parsing from a `TOMLTable` (raw `toml::Value` map from config)
/// - Static metadata for every parameter (name, type, required flag)
pub trait Param: Sized {
    /// Parse and validate a configuration table into the typed params struct.
    fn from_table(config: &TOMLTable) -> Result<Self, RuntimeError>;

    /// Return the static parameter definitions for this source kind.
    fn param_hints() -> &'static [ParamHint];

    /// A human-readable description of this source kind (from `///` doc comment).
    fn source_description() -> &'static str {
        ""
    }
}

/// Parse the `headers` table from a source configuration.
pub fn parse_headers_table(config: &TOMLTable) -> Option<Vec<(String, String)>> {
    let table = config.get("headers")?.as_table()?;
    let mut headers = Vec::with_capacity(table.len());
    for (key, value) in table {
        let val = match value {
            toml::Value::String(s) => s.clone(),
            other => other.to_string(),
        };
        headers.push((key.clone(), val));
    }
    Some(headers)
}

/// Validate that a string value is one of the allowed choices.
/// Returns `Ok(())` if `choices` is empty (no restriction) or `value` is in `choices`.
pub fn check_choices(field_name: &str, value: &str, choices: &[&str]) -> Result<(), RuntimeError> {
    if !choices.is_empty() && !choices.contains(&value) {
        return Err(RuntimeError::InvalidValue(format!(
            "invalid value '{value}' for '{field_name}': expected one of: {}",
            choices.join(", ")
        )));
    }
    Ok(())
}
