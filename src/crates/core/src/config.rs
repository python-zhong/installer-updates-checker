use std::collections::{HashMap, HashSet};
use std::{env, path::PathBuf};

use serde::Deserialize;

use crate::{common::RuntimeError, repo::*};

#[derive(Deserialize)]
struct RawConfig {
    #[serde(default)]
    sources: Vec<RawSourceDefinition>,
    #[serde(default)]
    softwares: Vec<RawSoftware>,
    #[serde(default)]
    config: HashMap<String, TOMLTable>,
}

#[derive(Deserialize)]
struct RawSourceDefinition {
    #[serde(rename = "name")]
    source_name: String,
    #[serde(rename = "base")]
    source_base: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    args: Vec<RawSourceDefinitionArgs>,
    params: RawSourceDefinitionParams,
}

#[derive(Deserialize)]
struct RawSourceDefinitionArgs {
    name: String,
    required: bool,
    #[serde(default)]
    description: Option<String>,
}

#[derive(Deserialize)]
struct RawSourceDefinitionParams {
    #[serde(default, rename = "if")]
    conditions: Vec<RawSourceDefitionConditionalParams>,
    #[serde(flatten)]
    params: TOMLTable,
}

#[derive(Deserialize)]
struct RawSourceDefitionConditionalParams {
    condition: String,
    #[serde(rename = "arg")]
    arg_name: String,
    params: TOMLTable,
}

#[derive(Deserialize)]
struct RawSoftware {
    name: String,
    id: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    sources: HashMap<String, TOMLTable>,
    #[serde(default)]
    channels: Vec<RawChannel>,
}

#[derive(Deserialize)]
struct RawChannel {
    name: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    sources: HashMap<String, TOMLTable>,
}

/// Determine the data directory from CLI arg, env var `INSTUPD_DATA_DIR`, or default to CWD.
pub fn determine_data_dir(cli_data_dir: Option<&str>) -> PathBuf {
    if let Some(path) = cli_data_dir {
        PathBuf::from(path)
    } else {
        if let Ok(env_path) = env::var("INSTUPD_DATA_DIR") {
            PathBuf::from(env_path)
        } else {
            PathBuf::from(".")
        }
    }
}

/// Parse the content of `repo.toml` into a `Repository`.
pub fn parse_config(content: &str) -> Result<Repository, RuntimeError> {
    let raw: RawConfig = toml::from_str(content)?;
    Ok(Repository {
        softwares: parse_softwares(raw.softwares)?,
        costom_sources: parse_costom_sources(raw.sources)?,
        default_config: parse_raw_sources(raw.config)?,
    })
}

fn parse_costom_sources(
    mut raw: Vec<RawSourceDefinition>,
) -> Result<Vec<CostomSource>, RuntimeError> {
    let mut sources = Vec::new();
    let mut costom_source_names = Vec::new();
    for mut costom_source in raw.drain(..) {
        if let SourceKind::Costom(_) = costom_source.source_name.parse()? {
            if costom_source_names.contains(&costom_source.source_name) {
                return Err(RuntimeError::SourceExists(costom_source.source_name));
            } else {
                costom_source_names.push(costom_source.source_name.clone());
            }
        } else {
            return Err(RuntimeError::SourceExists(costom_source.source_name));
        }
        validate_version_type(
            &SourceKind::Costom(costom_source.source_name.clone()),
            &costom_source.params.params,
            &format!("custom source '{}'", costom_source.source_name),
        )?;
        for cond in &costom_source.params.conditions {
            validate_version_type(
                &SourceKind::Costom(costom_source.source_name.clone()),
                &cond.params,
                &format!(
                    "custom source '{}', conditional ({} {})",
                    costom_source.source_name, cond.condition, cond.arg_name
                ),
            )?;
        }
        let mut conditional_params = HashMap::new();
        for conditional_arg in costom_source.params.conditions {
            conditional_params.insert(
                ConditionalParam {
                    arg: conditional_arg.arg_name,
                    condition: conditional_arg.condition.parse()?,
                },
                conditional_arg.params,
            );
        }
        let base: SourceKind = costom_source.source_base.parse()?;
        if matches!(base, SourceKind::Costom(_)) {
            return Err(RuntimeError::InvalidConfig(format!(
                "custom source '{}' base '{}' must be a built-in source type",
                costom_source.source_name, costom_source.source_base,
            )));
        }
        sources.push(CostomSource {
            name: costom_source.source_name,
            description: costom_source.description,
            base,
            args: costom_source
                .args
                .drain(..)
                .map(|i| {
                    (
                        i.name,
                        ArgDef {
                            required: i.required,
                            description: i.description,
                        },
                    )
                })
                .collect(),
            params: costom_source.params.params,
            conditional_params,
        });
    }
    Ok(sources)
}

fn parse_raw_sources(raw: HashMap<String, TOMLTable>) -> Result<SourceConfig, RuntimeError> {
    let mut config = SourceConfig::new();
    for (kind_str, params) in raw {
        let kind: SourceKind = kind_str.parse()?;
        if matches!(kind, SourceKind::Costom(_)) {
            return Err(RuntimeError::SourceError(
                kind,
                "custom sources are not supported in [config], only built-in source types (e.g. github-release, webpage-tag).".to_string(),
            ));
        }
        config.entry(kind).or_default().extend(params);
    }
    Ok(config)
}

fn parse_softwares(raw: Vec<RawSoftware>) -> Result<Vec<Software>, RuntimeError> {
    let mut softwares = Vec::with_capacity(raw.len());
    for sw in raw {
        let mut seen: HashSet<&str> = HashSet::new();
        for ch in &sw.channels {
            if !seen.insert(ch.name.as_str()) {
                return Err(RuntimeError::RepoDirError(format!(
                    "duplicate channel '{}' in software '{}'",
                    ch.name, sw.id
                )));
            }
            for (kind_str, params) in &ch.sources {
                let kind: SourceKind = kind_str.parse()?;
                if !matches!(kind, SourceKind::Costom(_)) {
                    validate_version_type(
                        &kind,
                        params,
                        &format!(
                            "software '{}', channel '{}', source '{}'",
                            sw.id, ch.name, kind_str
                        ),
                    )?;
                }
            }
        }
        for (kind_str, params) in &sw.sources {
            let kind: SourceKind = kind_str.parse()?;
            if !matches!(kind, SourceKind::Costom(_)) {
                validate_version_type(
                    &kind,
                    params,
                    &format!("software '{}', source '{}'", sw.id, kind_str),
                )?;
            }
        }
        softwares.push(Software {
            id: sw.id,
            name: sw.name,
            description: sw.description,
            channels: sw
                .channels
                .into_iter()
                .map(|i| -> Result<Channel, RuntimeError> {
                    Ok(Channel {
                        name: i.name,
                        description: i.description,
                        sources: i
                            .sources
                            .into_iter()
                            .map(|(kind_str, params)| -> Result<_, RuntimeError> {
                                let kind: SourceKind = kind_str.parse()?;
                                Ok((kind, params))
                            })
                            .collect::<Result<SourceConfig, _>>()?,
                    })
                })
                .collect::<Result<Vec<Channel>, _>>()?,
            source_configs: sw
                .sources
                .into_iter()
                .map(|(kind_str, params)| -> Result<_, RuntimeError> {
                    let kind: SourceKind = kind_str.parse()?;
                    Ok((kind, params))
                })
                .collect::<Result<SourceConfig, _>>()?,
        });
    }
    Ok(softwares)
}

fn validate_version_type(
    kind: &SourceKind,
    params: &TOMLTable,
    location: &str,
) -> Result<(), RuntimeError> {
    // FixedLink: when version-in-* is absent, falls back to header timestamps
    // and version-type is not user-settable.
    if matches!(kind, SourceKind::FixedLink)
        && params.contains_key("version-type")
        && !params.contains_key("version-in-url")
        && !params.contains_key("version-in-filename")
    {
        return Err(RuntimeError::InvalidConfig(format!(
            "version-type set in {} without version-in-url or version-in-filename",
            location
        )));
    }
    Ok(())
}
