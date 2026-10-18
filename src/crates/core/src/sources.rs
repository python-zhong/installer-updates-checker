//! The source kinds: one implementation per way of learning a version.
//!
//! A source is created from its resolved parameters
//! ([`dispatch_source`]) and then checked
//! ([`Source::check`]). This module holds the shared pieces: the trait itself,
//! [`CheckResult`], parameter metadata helpers, and the list of built-in kinds.

/// Browser User-Agent used by non-GitHub HTTP sources to avoid server rejection.
pub const BROWSER_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36";
/// Application User-Agent used by sources that expect an app identifier.
pub const APP_UA: &str = concat!("instckr/", env!("CARGO_PKG_VERSION"));

/// `external-command`: run a program and read its stdout.
pub mod external_command;
/// `fixed-link`: a URL whose version comes from the URL or an HTTP header.
pub mod fixed_link;
/// `gitcode-release` / `gitcode-tag` / `gitcode-repo`.
pub mod gitcode;
/// `github-release` / `github-tag` / `github-repo`.
pub mod github;
/// `json`: a version read from a JSON document over HTTP.
pub mod json;
/// `sourceforge-release`: the newest file of a SourceForge project.
pub mod sourceforge;
/// `webpage-tag` / `webpage-text`: values scraped from an HTML page.
pub mod web_page;
/// `webpage-script`: a version produced by a user-provided page script.
pub mod web_page_script;
/// `winget`: a package looked up in the WinGet index.
pub mod winget;

use std::collections::HashMap;
use std::sync::LazyLock;

use async_trait::async_trait;

use crate::common::RuntimeError;
use crate::data::{SourceConfig, SourceKind, TOMLTable};
use crate::params::{Param, ParamHint, ParamType};
use crate::repo_paths::RepoPaths;

/// The result of a source check, containing the detected version string and additional
/// metadata about the check (tag names, file URLs, raw content, etc.) that can be used
/// by `download-url` templates.
#[derive(Debug, Clone)]
pub struct CheckResult {
    /// The version the source detected.
    pub version: String,
    /// Extra values the check produced (tag names, asset URLs, raw response
    /// bodies, timestamps). They become the variables of `download-url`
    /// templates; a source documents its own keys.
    pub metadata: HashMap<String, String>,
}

/// Parse the optional `timeout` parameter from a source config table.
/// Returns the timeout in seconds, defaulting to 30.
pub fn parse_timeout(config: &TOMLTable) -> Result<u64, RuntimeError> {
    match config.get("timeout") {
        Some(toml::Value::Integer(n)) => {
            if *n < 1 {
                Err(RuntimeError::RepoDirError(
                    "timeout must be >= 1 second".into(),
                ))
            } else {
                Ok(*n as u64)
            }
        }
        None => Ok(30),
        Some(v) => Err(RuntimeError::RepoDirError(format!(
            "timeout must be a positive integer, got {v}"
        ))),
    }
}

/// Format the candidates a failed `version-regex` search looked at.
///
/// The list is truncated so the error stays readable when several API pages
/// were fetched. Shared by the GitHub and GitCode list sources.
pub(crate) fn format_tried(tried: &[String]) -> String {
    const DISPLAY_LIMIT: usize = 100;

    let shown: Vec<&str> = tried
        .iter()
        .take(DISPLAY_LIMIT)
        .map(String::as_str)
        .collect();
    if tried.len() > DISPLAY_LIMIT {
        format!(
            "[{}, ... ({} more)]",
            shown.join(", "),
            tried.len() - DISPLAY_LIMIT
        )
    } else {
        format!("[{}]", shown.join(", "))
    }
}

/// Build a `HeaderMap` from configured `headers` name/value pairs.
///
/// Invalid names/values are reported as `SourceError` against `kind` so the
/// user sees which source rejected the config. Shared by every HTTP source —
/// this used to be copy-pasted verbatim into four modules.
pub fn build_header_map(
    custom: &[(String, String)],
    kind: &SourceKind,
) -> Result<reqwest::header::HeaderMap, RuntimeError> {
    use reqwest::header::{HeaderMap, HeaderName, HeaderValue};

    let mut map = HeaderMap::new();
    for (name, value) in custom {
        let n = HeaderName::from_bytes(name.as_bytes()).map_err(|e| {
            RuntimeError::SourceError(kind.clone(), format!("invalid header name '{name}': {e}"))
        })?;
        let v = HeaderValue::from_str(value).map_err(|e| {
            RuntimeError::SourceError(
                kind.clone(),
                format!("invalid header value for '{name}': {e}"),
            )
        })?;
        map.insert(n, v);
    }
    Ok(map)
}

/// A version source that can be checked for the latest available version.
#[async_trait]
pub trait Source: Send + Sync {
    /// Create a new source from a raw configuration table.
    fn new(config: &TOMLTable) -> Result<Self, RuntimeError>
    where
        Self: Sized;
    /// Check the source for the latest version and return the result including
    /// the version string and any additional metadata.
    async fn check(&self, paths: &RepoPaths) -> Result<CheckResult, RuntimeError>;
}

/// Create a `Source` instance from a `SourceKind` and its resolved configuration.
pub fn dispatch_source(
    kind: &SourceKind,
    config: &SourceConfig,
) -> Result<Box<dyn Source>, RuntimeError> {
    let default_params = TOMLTable::new();
    let params = config.get(kind).unwrap_or(&default_params);
    match kind {
        SourceKind::ExternalCommand => {
            Ok(Box::new(external_command::ExternalCommand::new(params)?))
        }
        SourceKind::FixedLink => Ok(Box::new(fixed_link::FixedLink::new(params)?)),
        SourceKind::GitHubRelease => Ok(Box::new(github::GitHubRelease::new(params)?)),
        SourceKind::GitHubRepoArchive => Ok(Box::new(github::GitHubRepoArchive::new(params)?)),
        SourceKind::GitHubTag => Ok(Box::new(github::GitHubTag::new(params)?)),
        SourceKind::GitCodeRelease => Ok(Box::new(gitcode::GitCodeRelease::new(params)?)),
        SourceKind::GitCodeTag => Ok(Box::new(gitcode::GitCodeTag::new(params)?)),
        SourceKind::GitCodeRepoArchive => Ok(Box::new(gitcode::GitCodeRepoArchive::new(params)?)),
        SourceKind::Json => Ok(Box::new(json::Json::new(params)?)),
        SourceKind::SourceForgeRelease => {
            Ok(Box::new(sourceforge::SourceForgeRelease::new(params)?))
        }
        SourceKind::WebPageScript => Ok(Box::new(web_page_script::WebPageScript::new(params)?)),
        SourceKind::WebPageTag => Ok(Box::new(web_page::WebPageTag::new(params)?)),
        SourceKind::WebPageText => Ok(Box::new(web_page::WebPageText::new(params)?)),
        SourceKind::WinGet => Ok(Box::new(winget::WinGet::new(params)?)),
        _ => Err(RuntimeError::SourceError(
            kind.clone(),
            format!("unsupported source type: {kind}"),
        )),
    }
}

/// Return parameter metadata for a built-in source kind by its string name.
/// Returns `None` for custom/user-defined kinds.
pub fn param_hints_for(kind: &str) -> Option<&'static [ParamHint]> {
    match kind {
        "external-command" => Some(external_command::ExternalCommandParams::param_hints()),
        "fixed-link" => Some(fixed_link::FixedLinkParams::param_hints()),
        "github-release" => Some(github::GitHubReleaseParams::param_hints()),
        "github-repo" => Some(github::GitHubRepoArchiveParams::param_hints()),
        "github-tag" => Some(github::GitHubTagParams::param_hints()),
        "gitcode-release" => Some(gitcode::GitCodeReleaseParams::param_hints()),
        "gitcode-repo" => Some(gitcode::GitCodeRepoArchiveParams::param_hints()),
        "gitcode-tag" => Some(gitcode::GitCodeTagParams::param_hints()),
        "json" => Some(json::JsonParams::param_hints()),
        "sourceforge-release" => Some(sourceforge::SourceForgeReleaseParams::param_hints()),
        "webpage-script" => Some(web_page_script::WebPageScriptParams::param_hints()),
        "webpage-tag" => Some(web_page::WebPageTagParams::param_hints()),
        "webpage-text" => Some(web_page::WebPageTextParams::param_hints()),
        "winget" => Some(winget::WinGetParams::param_hints()),
        _ => None,
    }
}

/// Return a human-readable description for a built-in source kind.
pub fn source_description_for(kind: &str) -> &'static str {
    match kind {
        "external-command" => external_command::ExternalCommandParams::source_description(),
        "fixed-link" => fixed_link::FixedLinkParams::source_description(),
        "github-release" => github::GitHubReleaseParams::source_description(),
        "github-repo" => github::GitHubRepoArchiveParams::source_description(),
        "github-tag" => github::GitHubTagParams::source_description(),
        "gitcode-release" => gitcode::GitCodeReleaseParams::source_description(),
        "gitcode-repo" => gitcode::GitCodeRepoArchiveParams::source_description(),
        "gitcode-tag" => gitcode::GitCodeTagParams::source_description(),
        "json" => json::JsonParams::source_description(),
        "sourceforge-release" => sourceforge::SourceForgeReleaseParams::source_description(),
        "webpage-script" => web_page_script::WebPageScriptParams::source_description(),
        "webpage-tag" => web_page::WebPageTagParams::source_description(),
        "webpage-text" => web_page::WebPageTextParams::source_description(),
        "winget" => winget::WinGetParams::source_description(),
        _ => "",
    }
}

/// Convenience: get known param names for a source kind (all, required and optional).
pub fn known_param_names_for(kind: &str) -> Option<Vec<&'static str>> {
    param_hints_for(kind).map(|hints| hints.iter().map(|h| h.name).collect())
}

/// Convenience: get required param names for a source kind only.
pub fn required_param_names_for(kind: &str) -> Option<Vec<&'static str>> {
    param_hints_for(kind).map(|hints| {
        hints
            .iter()
            .filter(|h| h.required)
            .map(|h| h.name)
            .collect()
    })
}

/// Every built-in source kind name, in the order frontends should offer them.
///
/// Custom sources (`[[sources]]`) are not listed: they are defined by the user.
pub static ALL_BUILTIN_KINDS: &[&str] = &[
    "external-command",
    "fixed-link",
    "github-release",
    "github-repo",
    "github-tag",
    "gitcode-release",
    "gitcode-repo",
    "gitcode-tag",
    "json",
    "sourceforge-release",
    "webpage-script",
    "webpage-tag",
    "webpage-text",
    "winget",
];

static PARAM_TYPE_MAP: LazyLock<HashMap<&'static str, ParamType>> = LazyLock::new(|| {
    let mut map = HashMap::new();
    for kind in ALL_BUILTIN_KINDS {
        if let Some(hints) = param_hints_for(kind) {
            for hint in hints {
                map.entry(hint.name).or_insert(hint.param_type);
            }
        }
    }
    map
});

/// Return all built-in source kinds with their parameter metadata.
/// This is the single source of truth — adding a field to a `#[derive(Param)]`
/// struct automatically updates the returned schemas everywhere (CLI + GUI).
pub fn all_source_schemas() -> Vec<(&'static str, &'static [ParamHint])> {
    ALL_BUILTIN_KINDS
        .iter()
        .filter_map(|kind| param_hints_for(kind).map(|hints| (*kind, hints)))
        .collect()
}

/// Resolve a parameter name to its expected type across all built-in source kinds.
/// Unknown params fall back to `ParamType::String`.
pub fn param_type(param: &str) -> ParamType {
    PARAM_TYPE_MAP
        .get(param)
        .copied()
        .unwrap_or(ParamType::String)
}
