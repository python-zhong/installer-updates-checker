use std::time::Duration;

use async_trait::async_trait;
use regex::Regex;
use reqwest::header::{ACCEPT, AUTHORIZATION, HeaderMap, HeaderValue, USER_AGENT};

use crate::common::RuntimeError;
use crate::params::Param;
use crate::repo::{SourceKind, TOMLTable};
use crate::runtime::Runtime;
use crate::sources::Source;

/// Resolve the API key: check param first, fall back to the GH_TOKEN environment variable.
fn resolve_api_key(api_key: Option<&str>) -> Option<String> {
    api_key
        .map(String::from)
        .or_else(|| std::env::var("GH_TOKEN").ok())
}

/// Build HTTP headers for a GitHub API request, optionally including an Authorization header.
fn build_headers(kind: &SourceKind, api_key: &Option<String>) -> Result<HeaderMap, RuntimeError> {
    let mut headers = HeaderMap::new();
    headers.insert(USER_AGENT, HeaderValue::from_static("instckr/0.0.1"));
    headers.insert(
        ACCEPT,
        HeaderValue::from_static("application/vnd.github+json"),
    );
    if let Some(key) = api_key {
        let auth_value = format!("Bearer {key}");
        headers.insert(
            AUTHORIZATION,
            HeaderValue::from_str(&auth_value).map_err(|e| {
                RuntimeError::SourceError(kind.clone(), format!("invalid api-key: {e}"))
            })?,
        );
    }
    Ok(headers)
}

/// Make a GET request to the GitHub API and return the response as parsed JSON.
async fn github_get(
    client: &reqwest::Client,
    kind: &SourceKind,
    url: &str,
    headers: HeaderMap,
) -> Result<serde_json::Value, RuntimeError> {
    let response = client.get(url).headers(headers).send().await.map_err(|e| {
        RuntimeError::TransientError(kind.clone(), format!("HTTP request failed: {e}"))
    })?;

    if !response.status().is_success() {
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        return Err(RuntimeError::SourceError(
            kind.clone(),
            format!("GitHub API returned {status}: {body}"),
        ));
    }

    response.json().await.map_err(|e| {
        RuntimeError::TransientError(kind.clone(), format!("failed to parse response: {e}"))
    })
}

/// Which field of a GitHub release to extract the version string from.
enum ReleaseType {
    Tag,
    Title,
}

// ---------------------------------------------------------------------------
// GitHubRelease
// ---------------------------------------------------------------------------

/// Typed parameters for GitHubRelease.
#[derive(Param, Clone)]
#[param_source(
    "github-release",
    description = "Fetches version info from the latest GitHub Release."
)]
pub struct GitHubReleaseParams {
    /// Repository in "owner/repo" format.
    #[param(toml = "repo", type = ParamType::String, required)]
    pub repo: String,
    /// Type of release data to fetch — either the release tag or the release title.
    #[param(toml = "type", type = ParamType::String, required, choices = ["tag", "title"])]
    pub release_type: String,
    /// Regex to extract the version string from the release tag or title.
    #[param(toml = "version-regex", type = ParamType::String, required)]
    pub version_regex: String,
    /// How to parse the extracted version string.
    #[param(toml = "version-type", type = ParamType::String, choices = ["text", "dotted", "date", "datetime"])]
    pub version_type: Option<String>,
    /// Whether to include prerelease versions in the search.
    #[param(toml = "include-prerelease", type = ParamType::Bool, default = false)]
    pub include_prerelease: bool,
    /// GitHub API token for private repository access.
    #[param(toml = "api-key", type = ParamType::String)]
    pub api_key: Option<String>,
    /// Custom base URL for GitHub Enterprise.
    #[param(toml = "base-url", type = ParamType::String)]
    pub base_url: Option<String>,
    /// Request timeout in seconds.
    #[param(toml = "timeout", parser = crate::sources::parse_timeout, hint_name = "timeout", hint_type = ParamType::Number)]
    pub timeout: u64,
}

/// Source that checks the latest GitHub release for a repository.
pub struct GitHubRelease {
    params: GitHubReleaseParams,
    release_type: ReleaseType,
    version_regex: Regex,
    _base_url: String,
    api_key: Option<String>,
    client: reqwest::Client,
}

#[async_trait]
impl Source for GitHubRelease {
    fn new(config: &TOMLTable) -> Result<Self, RuntimeError> {
        let p = GitHubReleaseParams::from_table(config)?;

        let release_type = match p.release_type.as_str() {
            "tag" => ReleaseType::Tag,
            "title" => ReleaseType::Title,
            _ => {
                return Err(RuntimeError::SourceError(
                    SourceKind::GitHubRelease,
                    format!(
                        "invalid type '{}', expected 'tag' or 'title'",
                        p.release_type
                    ),
                ));
            }
        };

        let version_regex = Regex::new(&p.version_regex).map_err(|e| {
            RuntimeError::SourceError(
                SourceKind::GitHubRelease,
                format!("invalid version-regex: {e}"),
            )
        })?;

        let _base_url = p
            .base_url
            .clone()
            .unwrap_or_else(|| "https://api.github.com".to_string());
        let api_key = resolve_api_key(p.api_key.as_deref());
        let timeout = p.timeout;

        Ok(Self {
            params: p,
            release_type,
            version_regex,
            _base_url,
            api_key,
            client: reqwest::Client::builder()
                .timeout(Duration::from_secs(timeout))
                .build()
                .map_err(|e| {
                    RuntimeError::RepoDirError(format!("failed to create HTTP client: {e}"))
                })?,
        })
    }

    async fn check(&self, _runtime: &Runtime) -> Result<String, RuntimeError> {
        let kind = SourceKind::GitHubRelease;
        let headers = build_headers(&kind, &self.api_key)?;

        let extract = |json: &serde_json::Value| -> Option<String> {
            let raw = match self.release_type {
                ReleaseType::Tag => json["tag_name"].as_str()?,
                ReleaseType::Title => json["name"].as_str()?,
            };
            self.version_regex
                .captures(raw)
                .and_then(|caps| caps.name("version"))
                .map(|m| m.as_str().to_string())
        };

        let latest_url = format!(
            "{}/repos/{}/releases/latest",
            self._base_url, self.params.repo
        );
        if let Ok(json) = github_get(&self.client, &kind, &latest_url, headers.clone()).await
            && let Some(version) = extract(&json)
        {
            return Ok(version);
        }

        let all_url = format!(
            "{}/repos/{}/releases?per_page=100",
            self._base_url, self.params.repo
        );
        let json = github_get(&self.client, &kind, &all_url, headers).await?;

        let releases = json.as_array().ok_or_else(|| {
            RuntimeError::SourceError(
                kind.clone(),
                "GitHub API response is not an array".to_string(),
            )
        })?;

        let mut tried: Vec<String> = Vec::new();
        for release in releases {
            if !self.params.include_prerelease && release["prerelease"].as_bool().unwrap_or(false) {
                continue;
            }
            let raw = match self.release_type {
                ReleaseType::Tag => release["tag_name"].as_str(),
                ReleaseType::Title => release["name"].as_str(),
            };
            if let Some(raw) = raw {
                tried.push(raw.to_string());
            }
            if let Some(version) = extract(release) {
                return Ok(version);
            }
        }

        let tried_display = format!("[{}]", tried.join(", "));

        Err(RuntimeError::SourceError(
            kind.clone(),
            format!("version-regex did not match any release, tried: {tried_display}"),
        ))
    }
}

// ---------------------------------------------------------------------------
// GitHubTag
// ---------------------------------------------------------------------------

/// Typed parameters for GitHubTag.
#[derive(Param, Clone)]
#[param_source(
    "github-tag",
    description = "Fetches git tags from a GitHub repository and extracts the version from the tag name."
)]
pub struct GitHubTagParams {
    /// Repository in "owner/repo" format.
    #[param(toml = "repo", type = ParamType::String, required)]
    pub repo: String,
    /// Regex to extract the version string from the tag name.
    #[param(toml = "version-regex", type = ParamType::String, required)]
    pub version_regex: String,
    /// How to parse the extracted version string.
    #[param(toml = "version-type", type = ParamType::String, choices = ["text", "dotted", "date", "datetime"])]
    pub version_type: Option<String>,
    /// GitHub API token for private repository access.
    #[param(toml = "api-key", type = ParamType::String)]
    pub api_key: Option<String>,
    /// Custom base URL for GitHub Enterprise.
    #[param(toml = "base-url", type = ParamType::String)]
    pub base_url: Option<String>,
    /// Request timeout in seconds.
    #[param(toml = "timeout", parser = crate::sources::parse_timeout, hint_name = "timeout", hint_type = ParamType::Number)]
    pub timeout: u64,
}

/// Source that checks the git tags of a GitHub repository for version info.
pub struct GitHubTag {
    params: GitHubTagParams,
    version_regex: Regex,
    _base_url: String,
    api_key: Option<String>,
    client: reqwest::Client,
}

#[async_trait]
impl Source for GitHubTag {
    fn new(config: &TOMLTable) -> Result<Self, RuntimeError> {
        let p = GitHubTagParams::from_table(config)?;

        let version_regex = Regex::new(&p.version_regex).map_err(|e| {
            RuntimeError::SourceError(SourceKind::GitHubTag, format!("invalid version-regex: {e}"))
        })?;

        let _base_url = p
            .base_url
            .clone()
            .unwrap_or_else(|| "https://api.github.com".to_string());
        let api_key = resolve_api_key(p.api_key.as_deref());
        let timeout = p.timeout;

        Ok(Self {
            params: p,
            version_regex,
            _base_url,
            api_key,
            client: reqwest::Client::builder()
                .timeout(Duration::from_secs(timeout))
                .build()
                .map_err(|e| {
                    RuntimeError::RepoDirError(format!("failed to create HTTP client: {e}"))
                })?,
        })
    }

    async fn check(&self, _runtime: &Runtime) -> Result<String, RuntimeError> {
        let kind = SourceKind::GitHubTag;
        let headers = build_headers(&kind, &self.api_key)?;

        let url = format!(
            "{}/repos/{}/tags?per_page=100",
            self._base_url, self.params.repo
        );
        let json = github_get(&self.client, &kind, &url, headers).await?;

        let tags = json.as_array().ok_or_else(|| {
            RuntimeError::SourceError(
                kind.clone(),
                "GitHub API response is not an array".to_string(),
            )
        })?;

        let mut tried: Vec<String> = Vec::new();
        for tag in tags {
            let name = tag["name"].as_str().ok_or_else(|| {
                RuntimeError::SourceError(
                    kind.clone(),
                    "GitHub API tag missing 'name' field".to_string(),
                )
            })?;
            tried.push(name.to_string());
            if let Some(version) = self
                .version_regex
                .captures(name)
                .and_then(|caps| caps.name("version"))
                .map(|m| m.as_str().to_string())
            {
                return Ok(version);
            }
        }

        let tried_display = format!("[{}]", tried.join(", "));

        Err(RuntimeError::SourceError(
            kind,
            format!("version-regex did not match any tag, tried: {tried_display}"),
        ))
    }
}

// ---------------------------------------------------------------------------
// GitHubRepoArchive
// ---------------------------------------------------------------------------

/// Parse `sha-length` as an optional integer from config.
fn parse_sha_length(config: &TOMLTable) -> Result<Option<i64>, RuntimeError> {
    Ok(config.get("sha-length").and_then(|v| v.as_integer()))
}

/// Typed parameters for GitHubRepoArchive.
#[derive(Param, Clone)]
#[param_source(
    "github-repo",
    description = "Retrieves the latest commit SHA from a GitHub repository."
)]
pub struct GitHubRepoArchiveParams {
    /// Repository in "owner/repo" format.
    #[param(toml = "repo", type = ParamType::String, required)]
    pub repo: String,
    /// Git branch to check (defaults to the repository's default branch).
    #[param(toml = "branch", type = ParamType::String)]
    pub branch: Option<String>,
    /// Number of characters to truncate the commit SHA to (range 6–40, default 12).
    #[param(toml = "sha-length", parser = parse_sha_length)]
    pub sha_length: Option<i64>,
    /// GitHub API token for private repository access.
    #[param(toml = "api-key", type = ParamType::String)]
    pub api_key: Option<String>,
    /// Custom base URL for GitHub Enterprise.
    #[param(toml = "base-url", type = ParamType::String)]
    pub base_url: Option<String>,
    /// Request timeout in seconds.
    #[param(toml = "timeout", parser = crate::sources::parse_timeout, hint_name = "timeout", hint_type = ParamType::Number)]
    pub timeout: u64,
}

/// Source that checks the latest commit SHA of a GitHub repository branch.
/// The SHA is truncated to `sha-length` characters (default 12, range 6–40).
pub struct GitHubRepoArchive {
    params: GitHubRepoArchiveParams,
    _base_url: String,
    api_key: Option<String>,
    sha_length: usize,
    client: reqwest::Client,
}

#[async_trait]
impl Source for GitHubRepoArchive {
    fn new(config: &TOMLTable) -> Result<Self, RuntimeError> {
        let p = GitHubRepoArchiveParams::from_table(config)?;

        let _base_url = p
            .base_url
            .clone()
            .unwrap_or_else(|| "https://api.github.com".to_string());
        let api_key = resolve_api_key(p.api_key.as_deref());
        let timeout = p.timeout;

        let sha_length = p.sha_length.map(|n| n as usize).unwrap_or(12);
        if !(6..=40).contains(&sha_length) {
            return Err(RuntimeError::SourceError(
                SourceKind::GitHubRepoArchive,
                format!("sha-length must be between 6 and 40, got {sha_length}"),
            ));
        }

        Ok(Self {
            params: p,
            _base_url,
            api_key,
            sha_length,
            client: reqwest::Client::builder()
                .timeout(Duration::from_secs(timeout))
                .build()
                .map_err(|e| {
                    RuntimeError::RepoDirError(format!("failed to create HTTP client: {e}"))
                })?,
        })
    }

    async fn check(&self, _runtime: &Runtime) -> Result<String, RuntimeError> {
        let kind = SourceKind::GitHubRepoArchive;
        let mut url = format!(
            "{}/repos/{}/commits?per_page=1",
            self._base_url, self.params.repo
        );
        if let Some(ref branch) = self.params.branch {
            url.push_str(&format!("&sha={branch}"));
        }

        let headers = build_headers(&kind, &self.api_key)?;
        let json = github_get(&self.client, &kind, &url, headers).await?;

        let sha = json[0]["sha"].as_str().ok_or_else(|| {
            RuntimeError::SourceError(kind, "GitHub API response missing commit sha".to_string())
        })?;

        let len = self.sha_length.min(sha.len());
        Ok(sha[..len].to_string())
    }
}
