use std::{collections::HashMap, env, path::PathBuf};

use serde::Deserialize;

use crate::{common::RuntimeError, repo::*};

#[derive(Deserialize)]
struct RawConfig {
    #[serde(default)]
    sources: Vec<RawSourceDefinition>,
    #[serde(default)]
    softwares: Vec<RawSoftware>,
    #[serde(default)]
    config: Vec<RawSource>,
}

#[derive(Deserialize)]
struct RawSourceDefinition {
    #[serde(rename = "name")]
    source_name: String,
    #[serde(rename = "base")]
    source_base: String,
    #[serde(default)]
    args: Vec<RawSourceDefinitionArgs>,
    params: RawSourceDefinitionParams,
}

#[derive(Deserialize)]
struct RawSourceDefinitionArgs {
    name: String,
    required: bool,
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
    sources: Vec<RawSource>,
    channels: Vec<RawChannel>,
}

#[derive(Deserialize)]
struct RawChannel {
    name: String,
    #[serde(default)]
    sources: Vec<RawSource>,
}

#[derive(Deserialize)]
struct RawSource {
    #[serde(rename = "source")]
    name: String,
    #[serde(default)]
    params: TOMLTable,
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
        softwares: parse_softwares(raw.softwares),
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
        if let SourceKind::Costom(_) = costom_source.source_name.parse().unwrap() {
            if costom_source_names.contains(&costom_source.source_name) {
                return Err(RuntimeError::SourceExists(costom_source.source_name));
            } else {
                costom_source_names.push(costom_source.source_name.clone());
            }
        } else {
            return Err(RuntimeError::SourceExists(costom_source.source_name));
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
        sources.push(CostomSource {
            name: costom_source.source_name,
            base: costom_source.source_base.parse().unwrap(),
            args: costom_source
                .args
                .drain(..)
                .map(|i| (i.name, i.required))
                .collect(),
            params: costom_source.params.params,
            conditional_params,
        });
    }
    Ok(sources)
}

fn parse_raw_sources(mut raw: Vec<RawSource>) -> Result<SourceConfig, RuntimeError> {
    let mut config = SourceConfig::new();
    for i in raw.drain(..) {
        let kind: SourceKind = i.name.parse().unwrap();
        if matches!(kind, SourceKind::Costom(_)) {
            return Err(RuntimeError::SourceError(
                kind,
                "custom sources are not supported in [[config]], only built-in source types (e.g. github-release, webpage-tag).".to_string(),
            ));
        }
        config.entry(kind).or_default().extend(i.params);
    }
    Ok(config)
}

fn parse_softwares(mut raw: Vec<RawSoftware>) -> Vec<Software> {
    raw.drain(..)
        .map(|mut software| Software {
            id: software.id,
            name: software.name,
            channels: software
                .channels
                .drain(..)
                .map(|mut i| Channel {
                    name: i.name,
                    sources: i
                        .sources
                        .drain(..)
                        .map(|i| (i.name.parse().unwrap(), i.params))
                        .collect(),
                })
                .collect(),
            source_configs: software
                .sources
                .drain(..)
                .map(|i| (i.name.parse().unwrap(), i.params))
                .collect(),
        })
        .collect()
}
