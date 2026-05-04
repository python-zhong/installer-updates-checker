use async_trait::async_trait;
use regex::Regex;

use crate::common::RuntimeError;
use crate::repo::{SourceKind, TOMLTable};
use crate::runtime::Runtime;
use crate::sources::Source;

pub struct SourceForgeRelease {
    project: String,
    version_regex: Regex,
    platform: Option<String>,
}

#[async_trait]
impl Source for SourceForgeRelease {
    fn new(config: &TOMLTable) -> Result<Self, RuntimeError> {
        let get_str = |key: &str| -> Result<String, RuntimeError> {
            config
                .get(key)
                .and_then(|v| v.as_str())
                .map(String::from)
                .ok_or_else(|| {
                    RuntimeError::SourceError(
                        SourceKind::SourceForgeRelease,
                        format!("missing required field: {key}"),
                    )
                })
        };

        let project = get_str("project")?;

        let version_regex_str = get_str("version-regex")?;
        let version_regex = Regex::new(&version_regex_str).map_err(|e| {
            RuntimeError::SourceError(
                SourceKind::SourceForgeRelease,
                format!("invalid version-regex: {e}"),
            )
        })?;

        let platform = config
            .get("platform")
            .and_then(|v| v.as_str())
            .map(String::from);

        Ok(Self {
            project,
            version_regex,
            platform,
        })
    }

    async fn check(&self, _runtime: &Runtime) -> Result<String, RuntimeError> {
        let kind = SourceKind::SourceForgeRelease;
        let url = format!(
            "https://sourceforge.net/projects/{}/best_release.json",
            self.project
        );

        let client = reqwest::Client::new();

        let response = client.get(&url).send().await.map_err(|e| {
            RuntimeError::TransientError(kind.clone(), format!("HTTP request failed: {e}"))
        })?;
        if !response.status().is_success() {
            return Err(RuntimeError::TransientError(
                kind.clone(),
                format!("server returned {} for `{}`", response.status(), url),
            ));
        }

        let json: serde_json::Value = response.json().await.map_err(|e| {
            RuntimeError::TransientError(
                kind.clone(),
                format!("failed to parse best_release.json: {e}"),
            )
        })?;

        let filename = match &self.platform {
            Some(p) => json
                .pointer(&format!("/platform_releases/{p}/filename"))
                .or_else(|| json.pointer("/release/filename")),
            None => json.pointer("/release/filename"),
        }
        .and_then(|v| v.as_str())
        .ok_or_else(|| {
            RuntimeError::SourceError(
                kind.clone(),
                format!(
                    "no release found for project '{}'{}",
                    self.project,
                    self.platform
                        .as_ref()
                        .map_or(String::new(), |p| format!(" on platform '{p}'"))
                ),
            )
        })?;

        let version = self
            .version_regex
            .captures(filename)
            .and_then(|caps| caps.name("version"))
            .map(|m| m.as_str().to_string())
            .ok_or_else(|| {
                RuntimeError::SourceError(
                    kind,
                    format!("version-regex did not match filename '{}'", filename),
                )
            })?;

        Ok(version)
    }
}
