use std::time::Duration;

use async_trait::async_trait;
use regex::Regex;

use crate::common::RuntimeError;
use crate::params::Param;
use crate::repo::{SourceKind, TOMLTable};
use crate::runtime::Runtime;
use crate::sources::{APP_UA, Source};

/// Typed parameters for SourceForgeRelease.
#[derive(Param)]
#[param_source(
    "sourceforge-release",
    description = "Fetches the latest release from a SourceForge project via the best_release.json API."
)]
pub struct SourceForgeReleaseParams {
    /// SourceForge project name (the path segment after `/projects/`).
    #[param(toml = "project", type = ParamType::String, required)]
    pub project: String,
    /// Regex to extract the version string from the release filename.
    #[param(toml = "version-regex", type = ParamType::String, required)]
    pub version_regex: String,
    /// How to parse the extracted version string.
    #[param(toml = "version-type", type = ParamType::String, choices = ["text", "dotted", "date", "datetime"])]
    pub version_type: Option<String>,
    /// Target platform to filter releases by.
    #[param(toml = "platform", type = ParamType::String, choices = ["windows", "mac", "linux", "android", "bsd", "solaris"])]
    pub platform: Option<String>,
    /// Request timeout in seconds.
    #[param(toml = "timeout", parser = crate::sources::parse_timeout, hint_name = "timeout", hint_type = ParamType::Number)]
    pub timeout: u64,
}

pub struct SourceForgeRelease {
    params: SourceForgeReleaseParams,
    version_regex: Regex,
}

#[async_trait]
impl Source for SourceForgeRelease {
    fn new(config: &TOMLTable) -> Result<Self, RuntimeError> {
        let p = SourceForgeReleaseParams::from_table(config)?;
        let version_regex = Regex::new(&p.version_regex).map_err(|e| {
            RuntimeError::SourceError(
                SourceKind::SourceForgeRelease,
                format!("invalid version-regex: {e}"),
            )
        })?;

        Ok(Self {
            params: p,
            version_regex,
        })
    }

    async fn check(&self, _runtime: &Runtime) -> Result<String, RuntimeError> {
        let kind = SourceKind::SourceForgeRelease;
        let url = format!(
            "https://sourceforge.net/projects/{}/best_release.json",
            self.params.project
        );
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(self.params.timeout))
            .build()
            .map_err(|e| {
                RuntimeError::RepoDirError(format!("failed to create HTTP client: {e}"))
            })?;

        let response = client
            .get(&url)
            .header("User-Agent", APP_UA)
            .send()
            .await
            .map_err(|e| {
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

        let filename = match &self.params.platform {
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
                    self.params.project,
                    self.params
                        .platform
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
