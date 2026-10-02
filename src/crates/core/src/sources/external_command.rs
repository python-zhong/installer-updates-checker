use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use async_trait::async_trait;
use regex::Regex;
use tokio::process::Command;

use crate::common::RuntimeError;
use crate::data::{SourceKind, TOMLTable};
use crate::params::Param;
use crate::repo_paths::RepoPaths;
use crate::sources::{CheckResult, Source};

/// Collect `arg0`, `arg1`, … numbered fields, or a single `args` array,
/// from config into an ordered `Vec<String>`. The two forms are mutually exclusive.
fn parse_args(config: &TOMLTable) -> Result<Vec<String>, RuntimeError> {
    // Check for the `args` array shorthand first
    if let Some(toml::Value::Array(arr)) = config.get("args") {
        if config
            .keys()
            .any(|k| k.starts_with("arg") && k[3..].parse::<usize>().is_ok())
        {
            return Err(RuntimeError::SourceError(
                SourceKind::ExternalCommand,
                "cannot use both `args` array and `arg<n>` numbered keys at the same time"
                    .to_string(),
            ));
        }
        let args: Vec<String> = arr
            .iter()
            .map(|v| match v {
                toml::Value::String(s) => s.clone(),
                other => other.to_string(),
            })
            .collect();
        if args.is_empty() {
            return Err(RuntimeError::SourceError(
                SourceKind::ExternalCommand,
                "`args` array must not be empty".to_string(),
            ));
        }
        return Ok(args);
    }

    // Fallback: collect `arg0`, `arg1`, … numbered fields
    let mut arg_entries: Vec<(usize, String)> = Vec::new();
    for (key, value) in config {
        if let Some(n) = key.strip_prefix("arg")
            && let Ok(n) = n.parse::<usize>()
        {
            let val = match value {
                toml::Value::String(s) => s.clone(),
                other => other.to_string(),
            };
            arg_entries.push((n, val));
        }
    }
    arg_entries.sort_by_key(|(n, _)| *n);
    let args: Vec<String> = arg_entries.into_iter().map(|(_, v)| v).collect();

    if args.is_empty() {
        return Err(RuntimeError::SourceError(
            SourceKind::ExternalCommand,
            "no arg<n> fields found, need at least arg0 (or use `args` array)".to_string(),
        ));
    }
    Ok(args)
}

/// Parse the `env` table from config.
fn parse_env(config: &TOMLTable) -> Result<Option<Vec<(String, String)>>, RuntimeError> {
    Ok(config.get("env").and_then(|v| v.as_table()).map(|table| {
        let mut map = Vec::with_capacity(table.len());
        for (k, v) in table {
            let val = match v {
                toml::Value::String(s) => s.clone(),
                other => other.to_string(),
            };
            map.push((k.clone(), val));
        }
        map
    }))
}

/// Typed parameters for ExternalCommand.
#[derive(Param, Clone)]
#[param_source(
    "external-command",
    description = "Executes an external command and extracts the version from its stdout."
)]
pub struct ExternalCommandParams {
    /// Command and arguments to execute (specified as `args` array, or arg0, arg1, ... in config).
    #[param(toml = "arg", parser = parse_args, hint_name = "args", hint_type = ParamType::Array, hint_required)]
    pub args: Vec<String>,
    /// Regex to extract the version string from the command's stdout.
    #[param(toml = "version-regex", type = ParamType::String, required)]
    pub version_regex: String,
    /// How to parse the extracted version string.
    #[param(toml = "version-type", type = ParamType::String, choices = ["text", "dotted", "date", "datetime"])]
    pub version_type: Option<String>,
    /// Environment variables to set for the command.
    #[param(toml = "env", parser = parse_env, hint_name = "env", hint_type = ParamType::Json)]
    pub env: Option<Vec<(String, String)>>,
    /// Working directory for the command (defaults to the script directory).
    #[param(toml = "cwd", type = ParamType::String)]
    pub cwd: Option<String>,
    /// Command timeout in seconds.
    #[param(toml = "timeout", parser = crate::sources::parse_timeout, hint_name = "timeout", hint_type = ParamType::Number)]
    pub timeout: u64,
}

/// Source that executes an external command and extracts the version from its stdout.
pub struct ExternalCommand {
    params: ExternalCommandParams,
    env: Option<HashMap<String, String>>,
    cwd: Option<PathBuf>,
    version_regex: Regex,
}

#[async_trait]
impl Source for ExternalCommand {
    fn new(config: &TOMLTable) -> Result<Self, RuntimeError> {
        let p = ExternalCommandParams::from_table(config)?;

        let env = p.env.as_ref().map(|vec| {
            vec.iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect::<HashMap<_, _>>()
        });

        let cwd = p.cwd.as_ref().map(PathBuf::from);

        let version_regex = Regex::new(&p.version_regex).map_err(|e| {
            RuntimeError::SourceError(
                SourceKind::ExternalCommand,
                format!("invalid version-regex: {e}"),
            )
        })?;

        Ok(Self {
            params: p,
            env,
            cwd,
            version_regex,
        })
    }

    async fn check(&self, paths: &RepoPaths) -> Result<CheckResult, RuntimeError> {
        let kind = SourceKind::ExternalCommand;

        let mut cmd = Command::new(&self.params.args[0]);
        cmd.args(&self.params.args[1..]);

        let dir = self.cwd.clone().unwrap_or_else(|| paths.script_dir());
        cmd.current_dir(&dir);

        if let Some(ref env_map) = self.env {
            for (key, value) in env_map {
                cmd.env(key, value);
            }
        }

        let output = tokio::time::timeout(Duration::from_secs(self.params.timeout), cmd.output())
            .await
            .map_err(|_| {
                RuntimeError::SourceError(
                    kind.clone(),
                    format!(
                        "command '{}' timed out after {}s",
                        self.params.args[0], self.params.timeout
                    ),
                )
            })?
            .map_err(|e| {
                RuntimeError::SourceError(
                    kind.clone(),
                    format!("failed to execute '{}': {e}", self.params.args[0]),
                )
            })?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(RuntimeError::SourceError(
                kind.clone(),
                format!(
                    "command '{}' exited with {}: {}",
                    self.params.args[0],
                    output.status,
                    stderr.trim(),
                ),
            ));
        }

        let stdout = String::from_utf8_lossy(&output.stdout);

        let version = self
            .version_regex
            .captures(&stdout)
            .and_then(|caps| caps.name("version"))
            .map(|m| m.as_str().to_string())
            .ok_or_else(|| {
                RuntimeError::SourceError(
                    kind,
                    format!(
                        "version-regex did not match stdout of '{}': '{}'",
                        self.params.args[0], stdout
                    ),
                )
            })?;

        let mut metadata = HashMap::new();
        metadata.insert("_raw".to_string(), stdout.to_string());
        Ok(CheckResult { version, metadata })
    }
}
