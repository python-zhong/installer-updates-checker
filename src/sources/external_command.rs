use std::collections::HashMap;
use std::path::PathBuf;

use async_trait::async_trait;
use regex::Regex;
use tokio::process::Command;

use crate::common::RuntimeError;
use crate::repo::{SourceKind, TOMLTable};
use crate::runtime::Runtime;
use crate::sources::Source;

/// Source that executes an external command and extracts the version from its stdout.
pub struct ExternalCommand {
    args: Vec<String>,
    env: Option<HashMap<String, String>>,
    cwd: Option<PathBuf>,
    version_regex: Regex,
}

#[async_trait]
impl Source for ExternalCommand {
    fn new(config: &TOMLTable) -> Result<Self, RuntimeError> {
        let kind = SourceKind::ExternalCommand;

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
                kind,
                "no arg<n> fields found, need at least arg0".to_string(),
            ));
        }

        let env = config.get("env").and_then(|v| v.as_table()).map(|table| {
            let mut map = HashMap::new();
            for (k, v) in table {
                let val = match v {
                    toml::Value::String(s) => s.clone(),
                    other => other.to_string(),
                };
                map.insert(k.clone(), val);
            }
            map
        });

        let cwd = config
            .get("cwd")
            .and_then(|v| v.as_str())
            .map(PathBuf::from);

        let version_regex_str = config
            .get("version-regex")
            .and_then(|v| v.as_str())
            .map(String::from)
            .ok_or_else(|| {
                RuntimeError::SourceError(
                    kind.clone(),
                    "missing required field: version-regex".to_string(),
                )
            })?;

        let version_regex = Regex::new(&version_regex_str)
            .map_err(|e| RuntimeError::SourceError(kind, format!("invalid version-regex: {e}")))?;

        Ok(Self {
            args,
            env,
            cwd,
            version_regex,
        })
    }

    async fn check(&self, runtime: &Runtime) -> Result<String, RuntimeError> {
        let kind = SourceKind::ExternalCommand;

        let mut cmd = Command::new(&self.args[0]);
        cmd.args(&self.args[1..]);

        let dir = self.cwd.clone().unwrap_or_else(|| runtime.script_dir());
        cmd.current_dir(&dir);

        if let Some(ref env_map) = self.env {
            for (key, value) in env_map {
                cmd.env(key, value);
            }
        }

        let output = cmd.output().await.map_err(|e| {
            RuntimeError::SourceError(
                kind.clone(),
                format!("failed to execute '{}': {e}", self.args[0]),
            )
        })?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(RuntimeError::SourceError(
                kind.clone(),
                format!(
                    "command '{}' exited with {}: {}",
                    self.args[0],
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
                        self.args[0], stdout
                    ),
                )
            })?;

        Ok(version)
    }
}
