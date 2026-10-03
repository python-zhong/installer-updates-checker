//! The parsed `repo.toml`, as plain data.
//!
//! Nothing here performs I/O: [`parse_config`](crate::parse_config) turns the file
//! into a [`Repository`], and every other layer works on that value. Elements are
//! shared through [`Arc`] (`Repository::softwares`, `Software::channels`) so that
//! the handles in [`crate::instance`] can point at one element of one snapshot
//! without copying the configuration.
//!
//! The merge rules that decide what a source instance actually resolves to live
//! in [`resolve_sources`]; they are documented in `doc/config-file.md`.

use std::collections::HashMap;
use std::str::FromStr;
use std::sync::Arc;

use scraper::{Html, Selector};
use strfmt::strfmt;

use crate::common::{RuntimeError, Void};

/// The type of a version source.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SourceKind {
    /// `external-command` — run a command and read its output.
    ExternalCommand,
    /// `fixed-link` — a URL whose version comes from the URL itself or from an
    /// HTTP header.
    FixedLink,
    /// `github-release` — the latest release of a GitHub repository, optionally
    /// filtered by asset glob.
    GitHubRelease,
    /// `github-repo` — a GitHub repository's default branch, versioned by commit
    /// archive.
    GitHubRepoArchive,
    /// `github-tag` — the newest tag of a GitHub repository.
    GitHubTag,
    /// `gitcode-release` — the GitCode equivalent of `github-release`.
    GitCodeRelease,
    /// `gitcode-tag` — the GitCode equivalent of `github-tag`.
    GitCodeTag,
    /// `gitcode-repo` — the GitCode equivalent of `github-repo`.
    GitCodeRepoArchive,
    /// `json` — a version read from a JSON document over HTTP.
    Json,
    /// `sourceforge-release` — the newest file of a SourceForge project.
    SourceForgeRelease,
    /// `webpage-script` — a version produced by a user script over a page.
    WebPageScript,
    /// `webpage-tag` — a version scraped from a page element.
    WebPageTag,
    /// `webpage-text` — a version matched by regex in a page's text.
    WebPageText,
    /// `winget` — a package looked up in the WinGet index.
    WinGet,
    /// A `[[sources]]` name rather than a built-in kind. Resolved to its `base`
    /// by [`resolve_kind`] or [`resolve_sources`].
    Custom(String),
}

impl SourceKind {
    /// Parse a source kind name.
    ///
    /// This never fails: an unrecognised name is a custom source and is carried
    /// through as [`SourceKind::Custom`], which is what allows a config to
    /// reference a `[[sources]]` definition.
    pub fn parse_name(name: &str) -> Self {
        match name {
            "external-command" => Self::ExternalCommand,
            "fixed-link" => Self::FixedLink,
            "github-release" => Self::GitHubRelease,
            "github-repo" => Self::GitHubRepoArchive,
            "github-tag" => Self::GitHubTag,
            "gitcode-release" => Self::GitCodeRelease,
            "gitcode-repo" => Self::GitCodeRepoArchive,
            "gitcode-tag" => Self::GitCodeTag,
            "json" => Self::Json,
            "sourceforge-release" => Self::SourceForgeRelease,
            "webpage-script" => Self::WebPageScript,
            "webpage-tag" => Self::WebPageTag,
            "webpage-text" => Self::WebPageText,
            "winget" => Self::WinGet,
            _ => Self::Custom(name.to_string()),
        }
    }
}

impl FromStr for SourceKind {
    type Err = Void;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Ok(Self::parse_name(s))
    }
}

impl From<&SourceKind> for SourceKind {
    fn from(kind: &SourceKind) -> Self {
        kind.clone()
    }
}

impl From<&str> for SourceKind {
    fn from(name: &str) -> Self {
        Self::parse_name(name)
    }
}

impl From<&String> for SourceKind {
    fn from(name: &String) -> Self {
        Self::parse_name(name)
    }
}

impl From<String> for SourceKind {
    fn from(name: String) -> Self {
        Self::parse_name(&name)
    }
}

impl std::fmt::Display for SourceKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ExternalCommand => write!(f, "external-command"),
            Self::FixedLink => write!(f, "fixed-link"),
            Self::GitHubRelease => write!(f, "github-release"),
            Self::GitHubRepoArchive => write!(f, "github-repo"),
            Self::GitHubTag => write!(f, "github-tag"),
            Self::GitCodeRelease => write!(f, "gitcode-release"),
            Self::GitCodeTag => write!(f, "gitcode-tag"),
            Self::GitCodeRepoArchive => write!(f, "gitcode-repo"),
            Self::Json => write!(f, "json"),
            Self::SourceForgeRelease => write!(f, "sourceforge-release"),
            Self::WebPageScript => write!(f, "webpage-script"),
            Self::WebPageTag => write!(f, "webpage-tag"),
            Self::WebPageText => write!(f, "webpage-text"),
            Self::WinGet => write!(f, "winget"),
            Self::Custom(s) => write!(f, "{s}"),
        }
    }
}

/// Condition for injecting conditional parameters in a custom source definition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ParamCondition {
    /// `arg-exists` — inject the block when the argument is set.
    Exists,
    /// `arg-not-exist` — inject the block when the argument is not set.
    NotExist,
}

impl FromStr for ParamCondition {
    type Err = RuntimeError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "arg-exists" => Ok(Self::Exists),
            "arg-not-exist" => Ok(Self::NotExist),
            _ => Err(RuntimeError::UnknownCondition(s.to_string())),
        }
    }
}

impl ParamCondition {
    /// The spelling used in `repo.toml` (`arg-exists` / `arg-not-exist`).
    ///
    /// Frontends that accept shorter flags must convert before writing, or the
    /// file they produce will not parse.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Exists => "arg-exists",
            Self::NotExist => "arg-not-exist",
        }
    }
}

/// A raw TOML table used for source configuration.
pub type TOMLTable = HashMap<String, toml::Value>;

/// A map from source kind to its resolved configuration parameters.
pub type SourceConfig = HashMap<SourceKind, TOMLTable>;

/// A named channel within a software entry.
#[derive(Debug, Clone)]
pub struct Channel {
    /// The channel name as written in `[[softwares.channels]]`. Configuration
    /// keys are exact, so lookups by name are case-sensitive.
    pub name: String,
    /// The channel's own `description`, if it has one. Not inherited from the
    /// software (see `doc/config-file.md`).
    pub description: Option<String>,
    /// Sources declared on this channel. A kind that is not listed here is
    /// inherited from the software level when [`Software::source_configs`] has
    /// it.
    pub sources: SourceConfig,
}

/// Describes when a conditional parameter should be injected into a custom source.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ConditionalParam {
    /// The custom-source argument this block is conditioned on.
    pub arg: String,
    /// Whether the block applies when `arg` is set or when it is not.
    pub condition: ParamCondition,
}

/// A software entry parsed from `repo.toml`.
#[derive(Debug, Clone)]
pub struct Software {
    /// The identifier used by every frontend and by both databases; lookups are
    /// case-insensitive, the stored spelling is preserved.
    pub id: String,
    /// The display name.
    pub name: String,
    /// The software's own `description`; shown by `show` and `list`.
    pub description: Option<String>,
    /// Shared so that a handle can point at one element of the parsed
    /// configuration without copying it.
    pub channels: Vec<Arc<Channel>>,
    /// Sources declared at the software level. Every channel inherits them unless
    /// the channel declares the same kind itself.
    pub source_configs: SourceConfig,
}

/// An argument definition for a custom source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArgDef {
    /// Whether a usage site must set this argument for the custom source to be
    /// usable.
    pub required: bool,
    /// Help text shown by frontends that build a form for the argument.
    pub description: Option<String>,
}

/// A custom source template defined in `[[sources]]`.
#[derive(Debug, Clone)]
pub struct CustomSource {
    /// The name a software, channel or config entry uses to reference it.
    pub name: String,
    /// The definition's own `description`. Not inherited by the sources that use
    /// it.
    pub description: Option<String>,
    /// The built-in kind every parameter of this definition is handed to.
    pub base: SourceKind,
    /// Arguments the definition accepts, keyed by argument name.
    pub args: HashMap<String, ArgDef>,
    /// Parameter templates, with `{arg}` placeholders filled from the usage site.
    pub params: HashMap<String, toml::Value>,
    /// Parameter templates that only apply under a condition on one argument.
    pub conditional_params: HashMap<ConditionalParam, TOMLTable>,
}

/// The full repository configuration parsed from `repo.toml`.
#[derive(Debug, Clone)]
pub struct Repository {
    /// Shared so that a handle can point at one element of the parsed
    /// configuration without copying it.
    pub softwares: Vec<Arc<Software>>,
    /// The `[[sources]]` definitions, in file order.
    pub custom_sources: Vec<CustomSource>,
    /// The `[config]` defaults, applied beneath every software and channel:
    /// they fill the keys no more specific level sets, and never override one
    /// (see [`resolve_sources`]).
    pub default_config: SourceConfig,
}

/// Apply strfmt-style string templates using the given variable map, recursing into arrays and tables.
fn apply_strfmt_value(value: &toml::Value, vars: &HashMap<String, String>) -> toml::Value {
    match value {
        toml::Value::String(s) => strfmt(s, vars)
            .map(toml::Value::String)
            .unwrap_or_else(|_| toml::Value::String(s.clone())),
        toml::Value::Array(arr) => {
            toml::Value::Array(arr.iter().map(|v| apply_strfmt_value(v, vars)).collect())
        }
        toml::Value::Table(table) => toml::Value::Table(
            table
                .iter()
                .map(|(k, v)| (k.clone(), apply_strfmt_value(v, vars)))
                .collect(),
        ),
        other => other.clone(),
    }
}

/// Convert a `TOMLTable` into a flat string map for strfmt variable substitution.
fn toml_table_to_str_map(table: &TOMLTable) -> HashMap<String, String> {
    table
        .iter()
        .map(|(k, v)| {
            let s = match v {
                toml::Value::String(s) => s.clone(),
                other => other.to_string(),
            };
            (k.clone(), s)
        })
        .collect()
}

/// Merge repo-level, software-level and channel-level source configurations,
/// resolving custom sources. Priority (highest to lowest):
/// channel-level > software-level > custom-source-level > repo-level > default-value
pub fn resolve_sources(
    channel_sources: &SourceConfig,
    software_source_config: &SourceConfig,
    custom_sources: &[CustomSource],
    repo_config: &SourceConfig,
) -> Result<SourceConfig, RuntimeError> {
    let mut resolved = SourceConfig::new();
    // Accumulate Custom params across levels so template substitution
    // sees ALL variables at once (e.g. arch from software + edition from channel).
    let mut custom_acc: HashMap<String, TOMLTable> = HashMap::new();

    // Non-Custom sources are merged immediately.  Custom sources are
    // accumulated across levels and resolved once at the end.
    //
    // Repo-level parameters are *defaults*: they fill the keys that no more
    // specific level sets, so they are applied when an entry is first created.
    // Re-applying them while merging the channel would let `[config]` override a
    // software-level value, which contradicts the documented precedence
    // (channel > software > repo defaults, see doc/config-file.md).
    let extend_or_accum = |resolved: &mut SourceConfig,
                           acc: &mut HashMap<String, TOMLTable>,
                           kind: &SourceKind,
                           params: &TOMLTable|
     -> Result<(), RuntimeError> {
        match kind {
            SourceKind::Custom(name) => {
                acc.entry(name.clone())
                    .or_default()
                    .extend(params.iter().map(|(k, v)| (k.clone(), v.clone())));
            }
            other => {
                let entry = resolved
                    .entry(other.clone())
                    .or_insert_with(|| defaults_for(repo_config, other));
                entry.extend(params.iter().map(|(k, v)| (k.clone(), v.clone())));
            }
        }
        Ok(())
    };

    for (kind, params) in software_source_config {
        extend_or_accum(&mut resolved, &mut custom_acc, kind, params)?;
    }
    for (kind, params) in channel_sources {
        extend_or_accum(&mut resolved, &mut custom_acc, kind, params)?;
    }

    // Resolve each custom source once with all accumulated params available.
    for (name, accumulated) in &custom_acc {
        let custom = custom_sources
            .iter()
            .find(|s| s.name == *name)
            .ok_or_else(|| RuntimeError::UnknownSource(name.clone()))?;
        let (rk, rp) = resolve_custom_source(custom, accumulated)?;
        let entry = resolved
            .entry(rk.clone())
            .or_insert_with(|| defaults_for(repo_config, &rk));
        entry.extend(rp);
    }

    Ok(resolved)
}

/// The repo-level defaults for one kind, as a fresh table.
fn defaults_for(repo_config: &SourceConfig, kind: &SourceKind) -> TOMLTable {
    repo_config.get(kind).cloned().unwrap_or_default()
}

/// Resolve a custom source into a concrete source kind and its parameter map.
fn resolve_custom_source(
    custom_source: &CustomSource,
    resolved: &TOMLTable,
) -> Result<(SourceKind, TOMLTable), RuntimeError> {
    let base_kind = custom_source.base.clone();
    let base_params = TOMLTable::new();

    let vars = toml_table_to_str_map(resolved);

    let formatted_params: TOMLTable = custom_source
        .params
        .iter()
        .chain(
            custom_source
                .conditional_params
                .iter()
                .filter(|(cond, _)| {
                    let exists = resolved.contains_key(&cond.arg);
                    matches!(
                        (cond.condition, exists),
                        (ParamCondition::Exists, true) | (ParamCondition::NotExist, false)
                    )
                })
                .flat_map(|(_, cp)| cp.iter()),
        )
        .map(|(k, v)| (k.clone(), apply_strfmt_value(v, &vars)))
        .collect();

    let mut final_params = base_params;
    final_params.extend(formatted_params);
    // Pass through usage-site params with higher priority than the
    // custom-source template (channel > software > custom-source).
    final_params.extend(resolved.iter().map(|(k, v)| (k.clone(), v.clone())));

    Ok((base_kind, final_params))
}

/// Resolve a possibly-custom `SourceKind` to its concrete base type.
/// For built-in kinds, returns the kind itself.
pub fn resolve_kind(
    kind: &SourceKind,
    custom_sources: &[CustomSource],
) -> Result<SourceKind, RuntimeError> {
    match kind {
        SourceKind::Custom(name) => {
            let custom = custom_sources
                .iter()
                .find(|s| s.name == *name)
                .ok_or_else(|| RuntimeError::UnknownSource(name.clone()))?;
            Ok(custom.base.clone())
        }
        other => Ok(other.clone()),
    }
}

// ---------------------------------------------------------------------------
// Download URL support
// ---------------------------------------------------------------------------

/// A download entry before template resolution.
#[derive(Debug, Clone)]
pub struct DownloadEntryConfig {
    /// Where the URL comes from: a template, a literal URL, or an asset glob.
    pub source: DownloadEntrySource,
    /// A label for the entry, stored alongside the resolved URL.
    pub description: Option<String>,
    /// A keyword naming a pre-computed URL base the source provides
    /// (`release-download`, `tag-archive`, `commit-archive`, `repo-raw`, …),
    /// prepended to the templated path. See `doc/config-file.md`.
    pub prefix_type: Option<String>,
}

/// The kind of a download entry target.
#[derive(Debug, Clone)]
pub enum DownloadEntrySource {
    /// `url` — template URL with `{key}` placeholders.
    Template(String),
    /// `url-raw` — literal URL, no expansion.
    Raw(String),
    /// `glob` — glob pattern matched against github-release assets.
    Glob(String),
}

/// A resolved download entry ready for storage and display.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct DownloadEntry {
    /// The resolved URL, with every template variable expanded.
    pub url: String,
    /// The label carried over from [`DownloadEntryConfig::description`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// Parse download entries from a source's resolved params table.
///
/// Supports `[[...download]]` (array of tables) and the shorthand `download-url` (flat string).
pub fn parse_download_entries(
    params: &TOMLTable,
) -> Result<Vec<DownloadEntryConfig>, RuntimeError> {
    // Shorthand: download-url = "..."
    if let Some(toml::Value::String(s)) = params.get("download-url") {
        return Ok(vec![DownloadEntryConfig {
            source: DownloadEntrySource::Template(s.clone()),
            description: None,
            prefix_type: None,
        }]);
    }

    // Array of tables: [[...download]]
    if let Some(toml::Value::Array(arr)) = params.get("download") {
        let mut entries = Vec::new();
        for item in arr {
            let table = item.as_table().ok_or_else(|| {
                RuntimeError::RepoDirError("[[...download]] entry must be a table".to_string())
            })?;
            let has_url = table.contains_key("url");
            let has_url_raw = table.contains_key("url-raw");
            let has_glob = table.contains_key("glob");
            let count = [has_url, has_url_raw, has_glob]
                .iter()
                .filter(|&&x| x)
                .count();
            if count != 1 {
                return Err(RuntimeError::RepoDirError(
                    "each [[...download]] entry must have exactly one of url, url-raw, or glob"
                        .to_string(),
                ));
            }
            let source = if has_url {
                DownloadEntrySource::Template(table["url"].as_str().unwrap_or("").to_string())
            } else if has_url_raw {
                DownloadEntrySource::Raw(table["url-raw"].as_str().unwrap_or("").to_string())
            } else {
                DownloadEntrySource::Glob(table["glob"].as_str().unwrap_or("").to_string())
            };
            let description = table
                .get("description")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string());
            let prefix_type = table
                .get("prefix-type")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string());
            entries.push(DownloadEntryConfig {
                source,
                description,
                prefix_type,
            });
        }
        return Ok(entries);
    }

    Ok(Vec::new())
}

/// Resolve a single download entry config into a concrete `DownloadEntry`.
/// Skipped entries that fail for a reason (bad glob, missing prefix, unresolved
/// placeholder) push a warning into `warnings` and return `None`.
pub fn resolve_download_entry(
    config: &DownloadEntryConfig,
    version: &str,
    params: &TOMLTable,
    metadata: &HashMap<String, String>,
    warnings: &mut Vec<String>,
    index: usize,
) -> Option<DownloadEntry> {
    let label = format!("download url {}", index + 1);

    // Step 1: get the base URL
    let mut url = match &config.source {
        DownloadEntrySource::Raw(s) => s.clone(),
        DownloadEntrySource::Template(s) => s.clone(),
        DownloadEntrySource::Glob(pattern) => match metadata.get("_assets") {
            None => {
                warnings.push(format!(
                    "{label}: glob used but _assets metadata not available \
                         (only github-release provides _assets)"
                ));
                return None;
            }
            Some(assets_str) => match match_glob_asset(assets_str, pattern) {
                Some(url) => url,
                None => {
                    warnings.push(format!(
                        "{label}: glob \"{pattern}\" did not match any asset"
                    ));
                    return None;
                }
            },
        },
    };

    // Step 2: prepend prefix-type if set
    if let Some(ref prefix_key) = config.prefix_type {
        let meta_key = prefix_type_to_meta_key(prefix_key);
        match metadata.get(meta_key) {
            Some(prefix_val) => url = format!("{prefix_val}/{url}"),
            None => {
                warnings.push(format!(
                    "{label}: prefix-type \"{prefix_key}\" requires \
                     \"{meta_key}\" metadata which is not available for this source"
                ));
                return None;
            }
        }
    }

    // Step 3: template expansion (skip for url-raw)
    if matches!(config.source, DownloadEntrySource::Template(_)) {
        let unresolved_before = unresolved_count(&url);
        url = expand_template(&url, version, params, metadata);
        let unresolved_after: Vec<String> = find_unresolved(&url);
        if !unresolved_after.is_empty() {
            // Only warn if we didn't reduce the number of placeholders
            if unresolved_after.len() >= unresolved_before {
                warnings.push(format!(
                    "{label}: unresolved placeholder(s) — {}",
                    unresolved_after.join(", ")
                ));
            }
            return None;
        }
    }

    Some(DownloadEntry {
        url,
        description: config.description.clone(),
    })
}

/// Map a prefix-type keyword to its metadata key.
fn prefix_type_to_meta_key(keyword: &str) -> &str {
    match keyword {
        "release-download" => "release_download_prefix",
        "tag-archive" => "tag_archive_prefix",
        "commit-archive" => "commit_archive_prefix",
        "repo-raw" => "repo_raw_prefix",
        "repo-raw-branch" => "repo_raw_branch_prefix",
        "sf-download" => "sf_download_prefix",
        "url" => "url_prefix",
        _ => keyword, // pass through unknown keywords
    }
}

/// Match a glob pattern against the `_assets` JSON array, return the first matching URL.
fn match_glob_asset(assets_json: &str, pattern: &str) -> Option<String> {
    let assets: Vec<serde_json::Value> = serde_json::from_str(assets_json).ok()?;
    for asset in &assets {
        let name = asset["name"].as_str().unwrap_or("");
        if glob_match(pattern, name) {
            return asset["url"].as_str().map(|s| s.to_string());
        }
    }
    None
}

/// Simple glob matching: `*` matches any sequence, `?` matches any single char.
fn glob_match(pattern: &str, text: &str) -> bool {
    let mut pi = 0;
    let mut ti = 0;
    let mut star_p = None;
    let mut match_t = 0;

    while ti < text.len() || pi < pattern.len() {
        if pi < pattern.len() {
            match pattern.as_bytes()[pi] {
                b'*' => {
                    star_p = Some(pi);
                    match_t = ti;
                    pi += 1;
                    continue;
                }
                b'?' => {
                    if ti < text.len() {
                        pi += 1;
                        ti += 1;
                        continue;
                    }
                }
                c => {
                    if ti < text.len() && c == text.as_bytes()[ti] {
                        pi += 1;
                        ti += 1;
                        continue;
                    }
                }
            }
        }
        // Backtrack: let the last `*` consume one more character and retry.
        // Only possible when there are still unconsumed characters.
        if let Some(sp) = star_p
            && match_t < text.len()
        {
            pi = sp + 1;
            match_t += 1;
            ti = match_t;
        } else {
            return false;
        }
    }
    true
}

/// Expand `{key}` placeholders in a template string.
///
/// Resolution order: metadata > `version` > params.
/// Special prefixes:
/// - `json:<path>` — navigate `_json` metadata as a dot-separated JSON path
/// - `re:<pattern>` — apply regex to `_raw` metadata, extract named group `value`
///
/// Unresolved placeholders stay as-is.
fn expand_template(
    template: &str,
    version: &str,
    params: &TOMLTable,
    metadata: &HashMap<String, String>,
) -> String {
    let re = regex::Regex::new(r"\{([^}]+)\}").unwrap();
    re.replace_all(template, |caps: &regex::Captures| {
        let key = &caps[1];
        // {json:<path>}
        if let Some(json_path) = key.strip_prefix("json:") {
            if let Some(json_str) = metadata.get("_json")
                && let Ok(val) = serde_json::from_str::<serde_json::Value>(json_str)
                && let Some(result) = navigate_json_path(&val, json_path)
            {
                return result;
            }
            return caps[0].to_string();
        }
        // {re:<pattern>}
        if let Some(regex_pattern) = key.strip_prefix("re:") {
            if let Some(raw) = metadata.get("_raw")
                && let Ok(re) = regex::Regex::new(regex_pattern)
                && let Some(captures) = re.captures(raw)
                && let Some(m) = captures.name("value")
            {
                return m.as_str().to_string();
            }
            return caps[0].to_string();
        }
        // {sel:<css>} or {sel:<css>@<attr>}
        if let Some(sel_arg) = key.strip_prefix("sel:") {
            if let Some(html_str) = metadata.get("_html")
                && let Some(result) = select_from_html(html_str, sel_arg)
            {
                return result;
            }
            return caps[0].to_string();
        }
        // Simple lookup
        if key == "version" {
            return version.to_string();
        }
        if let Some(val) = metadata.get(key) {
            return val.clone();
        }
        if let Some(val) = params.get(key).and_then(|v| v.as_str()) {
            return val.to_string();
        }
        caps[0].to_string()
    })
    .to_string()
}

/// Run a CSS selector against HTML content.
/// `arg` is either `"css_selector"` (text content) or `"css_selector@attr"` (attribute value).
fn select_from_html(html_str: &str, arg: &str) -> Option<String> {
    let (css, attr) = match arg.rfind('@') {
        Some(pos) => {
            let attr_name = &arg[pos + 1..];
            // Validate attr name: must start with alpha or _, then alphanumeric/dash/underscore
            if attr_name.is_empty()
                || !attr_name
                    .chars()
                    .all(|c| c.is_alphanumeric() || c == '_' || c == '-')
                || !attr_name.starts_with(|c: char| c.is_alphabetic() || c == '_')
            {
                return None;
            }
            (&arg[..pos], Some(attr_name))
        }
        None => (arg, None),
    };
    let selector = Selector::parse(css).ok()?;
    let document = Html::parse_document(html_str);
    let element = document.select(&selector).next()?;
    match attr {
        Some(name) => element.value().attr(name).map(|s| s.to_string()),
        None => Some(element.text().collect::<String>()),
    }
}

/// Navigate a dot-separated path through a serde_json::Value.
fn navigate_json_path(value: &serde_json::Value, path: &str) -> Option<String> {
    let mut current = value;
    for segment in path.split('.') {
        match current {
            serde_json::Value::Object(map) => {
                current = map.get(segment)?;
            }
            serde_json::Value::Array(arr) => {
                let idx: usize = segment.parse().ok()?;
                current = arr.get(idx)?;
            }
            _ => return None,
        }
    }
    match current {
        serde_json::Value::String(s) => Some(s.clone()),
        other => Some(serde_json::to_string(other).unwrap_or_default()),
    }
}

/// Count the number of `{...}` placeholders in a string.
fn unresolved_count(s: &str) -> usize {
    let re = regex::Regex::new(r"\{([^}]+)\}").unwrap();
    re.find_iter(s).count()
}

/// Find all remaining `{...}` placeholders in a string.
fn find_unresolved(s: &str) -> Vec<String> {
    let re = regex::Regex::new(r"\{([^}]+)\}").unwrap();
    re.find_iter(s).map(|m| m.as_str().to_string()).collect()
}

/// Format all download entries for a source.
/// Returns the JSON array string and any warnings about skipped/bad entries.
pub fn format_download_urls(
    params: &TOMLTable,
    version: &str,
    metadata: &HashMap<String, String>,
) -> Result<(Option<String>, Vec<String>), RuntimeError> {
    let configs = parse_download_entries(params)?;
    if configs.is_empty() {
        return Ok((None, Vec::new()));
    }
    let mut warnings = Vec::new();
    let entries: Vec<DownloadEntry> = configs
        .iter()
        .enumerate()
        .filter_map(|(i, cfg)| {
            resolve_download_entry(cfg, version, params, metadata, &mut warnings, i)
        })
        .collect();
    if entries.is_empty() {
        return Ok((None, warnings));
    }
    Ok((
        Some(serde_json::to_string(&entries).unwrap_or_default()),
        warnings,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The documented precedence is channel > software > `[config]` defaults.
    /// Repo defaults used to be re-applied while merging the channel, which let
    /// them replace a software-level value whenever the channel mentioned the
    /// kind at all.
    #[test]
    fn repo_defaults_do_not_override_a_more_specific_level() {
        let mut repo_config = SourceConfig::new();
        let mut defaults = TOMLTable::new();
        defaults.insert("args".into(), toml::Value::String("from-repo".into()));
        defaults.insert("timeout".into(), toml::Value::Integer(10));
        repo_config.insert(SourceKind::ExternalCommand, defaults);

        let mut software_config = SourceConfig::new();
        let mut software_params = TOMLTable::new();
        software_params.insert("args".into(), toml::Value::String("from-software".into()));
        software_config.insert(SourceKind::ExternalCommand, software_params);

        let mut channel_sources = SourceConfig::new();
        let mut channel_params = TOMLTable::new();
        // The channel mentions the kind, which is enough for the old code to
        // re-apply (and thereby clobber with) the repo defaults.
        channel_params.insert("timeout".into(), toml::Value::Integer(20));
        channel_sources.insert(SourceKind::ExternalCommand, channel_params);

        let resolved =
            resolve_sources(&channel_sources, &software_config, &[], &repo_config).unwrap();
        let entry = resolved.get(&SourceKind::ExternalCommand).unwrap();

        assert_eq!(
            entry.get("args").and_then(|v| v.as_str()),
            Some("from-software"),
            "a repo-level default must not replace a software-level value"
        );
        assert_eq!(
            entry.get("timeout").and_then(|v| v.as_integer()),
            Some(20),
            "the channel still wins"
        );
    }

    /// A key nobody overrides still comes from the repo defaults.
    #[test]
    fn repo_defaults_fill_the_gaps() {
        let mut repo_config = SourceConfig::new();
        let mut defaults = TOMLTable::new();
        defaults.insert("timeout".into(), toml::Value::Integer(10));
        repo_config.insert(SourceKind::ExternalCommand, defaults);

        let mut channel_sources = SourceConfig::new();
        let mut channel_params = TOMLTable::new();
        channel_params.insert("args".into(), toml::Value::String("from-channel".into()));
        channel_sources.insert(SourceKind::ExternalCommand, channel_params);

        let resolved =
            resolve_sources(&channel_sources, &SourceConfig::new(), &[], &repo_config).unwrap();
        let entry = resolved.get(&SourceKind::ExternalCommand).unwrap();

        assert_eq!(
            entry.get("args").and_then(|v| v.as_str()),
            Some("from-channel")
        );
        assert_eq!(entry.get("timeout").and_then(|v| v.as_integer()), Some(10));
    }

    #[test]
    fn glob_match_simple() {
        assert!(glob_match("*.zip", "file.zip"));
        assert!(!glob_match("*.zip", "file.exe"));
        assert!(glob_match(
            "*-x86_64-*.tar.gz",
            "ripgrep-14.1.1-x86_64-unknown-linux-musl.tar.gz"
        ));
    }

    #[test]
    fn glob_star_no_match_no_hang() {
        // Pattern with * that matches nothing, followed by chars not in text.
        // The old code would infinite-loop here.
        assert!(!glob_match(
            "*-aarch64-apple-darwin.tar.gz",
            "bat-v0.26.1-x86_64-pc-windows-msvc.zip"
        ));
        // Pattern longer than text with a star early
        assert!(!glob_match("*-arm64.dmg", "file.exe"));
    }

    #[test]
    fn glob_at_end() {
        assert!(glob_match("ripgrep-*", "ripgrep-14.1.1"));
        assert!(glob_match("*", "anything"));
        assert!(glob_match("?", "x"));
        assert!(!glob_match("?", ""));
    }

    #[test]
    fn template_expand_simple() {
        let mut metadata = HashMap::new();
        metadata.insert("tag_name".into(), "v1.2.3".into());
        let params = TOMLTable::new();
        let result = expand_template("{tag_name}-{version}.zip", "1.2.3", &params, &metadata);
        assert_eq!(result, "v1.2.3-1.2.3.zip");
    }

    #[test]
    fn template_unresolved_stays() {
        let metadata = HashMap::new();
        let params = TOMLTable::new();
        let result = expand_template("{nonexistent}-{version}", "1.0", &params, &metadata);
        assert_eq!(result, "{nonexistent}-1.0");
    }
}
