use std::{collections::HashMap, str::FromStr};

use strfmt::strfmt;

use crate::common::{RuntimeError, Void};

/// The type of a version source.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SourceKind {
    GitHubRelease,
    GitHubTag,
    GitHubRepoArchive,
    WinGet,
    WebPageTag,
    WebPageText,
    FixedLink,
    ExternalCommand,
    Json,
    SourceForgeRelease,
    Costom(String),
}

impl FromStr for SourceKind {
    type Err = Void;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "github-release" => Ok(Self::GitHubRelease),
            "github-tag" => Ok(Self::GitHubTag),
            "github-repo" => Ok(Self::GitHubRepoArchive),
            "winget" => Ok(Self::WinGet),
            "webpage-tag" => Ok(Self::WebPageTag),
            "webpage-text" => Ok(Self::WebPageText),
            "fixed-link" => Ok(Self::FixedLink),
            "external-command" => Ok(Self::ExternalCommand),
            "json" => Ok(Self::Json),
            "sourceforge-release" => Ok(Self::SourceForgeRelease),
            _ => Ok(Self::Costom(s.to_string())),
        }
    }
}

impl std::fmt::Display for SourceKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::GitHubRelease => write!(f, "github-release"),
            Self::GitHubTag => write!(f, "github-tag"),
            Self::GitHubRepoArchive => write!(f, "github-repo"),
            Self::WinGet => write!(f, "winget"),
            Self::WebPageTag => write!(f, "webpage-tag"),
            Self::WebPageText => write!(f, "webpage-text"),
            Self::FixedLink => write!(f, "fixed-link"),
            Self::ExternalCommand => write!(f, "external-command"),
            Self::Json => write!(f, "json"),
            Self::SourceForgeRelease => write!(f, "sourceforge-release"),
            Self::Costom(s) => write!(f, "{s}"),
        }
    }
}

/// Condition for injecting conditional parameters in a custom source definition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ParamCondition {
    Exists,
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

/// A raw TOML table used for source configuration.
pub type TOMLTable = HashMap<String, toml::Value>;

/// A map from source kind to its resolved configuration parameters.
pub type SourceConfig = HashMap<SourceKind, TOMLTable>;

/// A named channel within a software entry.
#[derive(Debug, Clone)]
pub struct Channel {
    pub name: String,
    pub sources: SourceConfig,
}

/// Describes when a conditional parameter should be injected into a custom source.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ConditionalParam {
    pub arg: String,
    pub condition: ParamCondition,
}

/// A software entry parsed from `repo.toml`.
#[derive(Debug, Clone)]
pub struct Software {
    pub id: String,
    pub name: String,
    pub channels: Vec<Channel>,
    pub source_configs: SourceConfig,
}

/// A custom source template defined in `[[sources]]`.
#[derive(Debug, Clone)]
pub struct CostomSource {
    pub name: String,
    pub base: SourceKind,
    pub args: HashMap<String, bool>,
    pub params: HashMap<String, toml::Value>,
    pub conditional_params: HashMap<ConditionalParam, TOMLTable>,
}

/// The full repository configuration parsed from `repo.toml`.
#[derive(Debug, Clone)]
pub struct Repository {
    pub softwares: Vec<Software>,
    pub costom_sources: Vec<CostomSource>,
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
    costom_sources: &[CostomSource],
    repo_config: &SourceConfig,
) -> Result<SourceConfig, RuntimeError> {
    let mut resolved = SourceConfig::new();
    // Accumulate Costom params across levels so template substitution
    // sees ALL variables at once (e.g. arch from software + edition from channel).
    let mut costom_acc: HashMap<String, TOMLTable> = HashMap::new();

    let apply_defaults = |entry: &mut TOMLTable, concrete_kind: &SourceKind| {
        if let Some(repo_params) = repo_config.get(concrete_kind) {
            entry.extend(repo_params.iter().map(|(k, v)| (k.clone(), v.clone())));
        }
    };

    // Non-Costom sources are merged immediately.  Costom sources are
    // accumulated across levels and resolved once at the end.
    let extend_or_accum = |resolved: &mut SourceConfig,
                           acc: &mut HashMap<String, TOMLTable>,
                           kind: &SourceKind,
                           params: &TOMLTable|
     -> Result<(), RuntimeError> {
        match kind {
            SourceKind::Costom(name) => {
                acc.entry(name.clone())
                    .or_default()
                    .extend(params.iter().map(|(k, v)| (k.clone(), v.clone())));
            }
            other => {
                let entry = resolved.entry(other.clone()).or_default();
                apply_defaults(entry, other);
                entry.extend(params.iter().map(|(k, v)| (k.clone(), v.clone())));
            }
        }
        Ok(())
    };

    for (kind, params) in software_source_config {
        extend_or_accum(&mut resolved, &mut costom_acc, kind, params)?;
    }
    for (kind, params) in channel_sources {
        extend_or_accum(&mut resolved, &mut costom_acc, kind, params)?;
    }

    // Resolve each custom source once with all accumulated params available.
    for (name, accumulated) in &costom_acc {
        let costom = costom_sources
            .iter()
            .find(|s| s.name == *name)
            .ok_or_else(|| RuntimeError::UnknownSource(name.clone()))?;
        let mut visited = Vec::new();
        let (rk, rp) = resolve_costom_source(costom, costom_sources, accumulated, &mut visited)?;
        let entry = resolved.entry(rk.clone()).or_default();
        apply_defaults(entry, &rk);
        entry.extend(rp);
    }

    Ok(resolved)
}

/// Recursively resolve a custom source into a concrete source kind and its parameter map.
fn resolve_costom_source(
    costom_source: &CostomSource,
    costom_sources: &[CostomSource],
    resolved: &TOMLTable,
    visited: &mut Vec<String>,
) -> Result<(SourceKind, TOMLTable), RuntimeError> {
    if visited.contains(&costom_source.name) {
        return Err(RuntimeError::RecursiveBase(costom_source.name.clone()));
    }
    visited.push(costom_source.name.clone());

    let (base_kind, base_params) = match &costom_source.base {
        SourceKind::Costom(name) => {
            let base_source = costom_sources
                .iter()
                .find(|s| s.name == *name)
                .ok_or_else(|| RuntimeError::UnknownSource(name.clone()))?;
            resolve_costom_source(base_source, costom_sources, resolved, visited)?
        }
        base => (base.clone(), TOMLTable::new()),
    };

    let vars = toml_table_to_str_map(resolved);

    let formatted_params: TOMLTable = costom_source
        .params
        .iter()
        .chain(
            costom_source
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
    costom_sources: &[CostomSource],
) -> Result<SourceKind, RuntimeError> {
    match kind {
        SourceKind::Costom(name) => {
            let costom = costom_sources
                .iter()
                .find(|s| s.name == *name)
                .ok_or_else(|| RuntimeError::UnknownSource(name.clone()))?;
            let mut visited = Vec::new();
            resolve_costom_source(costom, costom_sources, &TOMLTable::new(), &mut visited)
                .map(|(k, _)| k)
        }
        other => Ok(other.clone()),
    }
}
