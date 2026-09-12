use std::collections::HashMap;
use std::time::Duration;

use async_trait::async_trait;
use regex::Regex;
use reqwest::header::{ACCEPT, AUTHORIZATION, HeaderMap, HeaderValue, USER_AGENT};

use crate::common::RuntimeError;
use crate::params::Param;
use crate::repo::{SourceKind, TOMLTable};
use crate::runtime::Runtime;
use crate::sources::{CheckResult, Source};

/// Default GitHub API base, used when `base-url` is not configured.
/// Override it to point at a GitHub Enterprise instance.
const DEFAULT_API_BASE: &str = "https://api.github.com";

/// Resolve the API key: check param first, fall back to the GH_TOKEN environment variable.
fn resolve_api_key(api_key: Option<&str>) -> Option<String> {
    api_key
        .map(String::from)
        .or_else(|| std::env::var("GH_TOKEN").ok())
}

/// Build HTTP headers for a GitHub API request, optionally including an Authorization header.
fn build_headers(kind: &SourceKind, api_key: &Option<String>) -> Result<HeaderMap, RuntimeError> {
    let mut headers = HeaderMap::new();
    headers.insert(USER_AGENT, HeaderValue::from_static(crate::sources::APP_UA));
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

    let status = response.status();
    if !status.is_success() {
        // Drain the body so the connection can be reused, and so the message can
        // carry GitHub's own explanation (rate limit hints, bad credentials, …).
        let body = response.text().await.unwrap_or_default();
        if matches!(status.as_u16(), 401 | 403 | 429) || status.is_server_error() {
            // Retryable: credentials/rate-limit/upstream failures may be transient.
            return Err(RuntimeError::TransientError(
                kind.clone(),
                format!("GitHub API returned {status}: {body}"),
            ));
        }
        return Err(RuntimeError::SourceError(
            kind.clone(),
            format!("GitHub API returned {status}: {body}"),
        ));
    }

    response.json().await.map_err(|e| {
        RuntimeError::TransientError(kind.clone(), format!("failed to parse response: {e}"))
    })
}

/// Build CheckResult metadata for a GitHub release API response.
fn build_release_metadata(
    repo: &str,
    version: String,
    json: &serde_json::Value,
    tag_name: Option<String>,
    release_name: Option<String>,
) -> Result<CheckResult, RuntimeError> {
    let mut metadata = HashMap::new();
    metadata.insert("repo".to_string(), repo.to_string());
    if let Some((owner, name)) = repo.split_once('/') {
        metadata.insert("owner".to_string(), owner.to_string());
        metadata.insert("repo_name".to_string(), name.to_string());
    }
    if let Some(ref t) = tag_name {
        metadata.insert("tag_name".to_string(), t.clone());
    }
    if let Some(ref r) = release_name {
        metadata.insert("release_name".to_string(), r.clone());
    }
    if let Some(url) = json["html_url"].as_str() {
        metadata.insert("html_url".to_string(), url.to_string());
    }
    if let Some(url) = json["tarball_url"].as_str() {
        metadata.insert("tarball_url".to_string(), url.to_string());
    }
    if let Some(url) = json["zipball_url"].as_str() {
        metadata.insert("zipball_url".to_string(), url.to_string());
    }
    if let Some(date) = json["published_at"].as_str() {
        metadata.insert("published_at".to_string(), date.to_string());
    }
    // First asset
    if let Some(assets) = json["assets"].as_array() {
        if let Some(first) = assets.first() {
            if let Some(name) = first["name"].as_str() {
                metadata.insert("asset_name".to_string(), name.to_string());
            }
            if let Some(url) = first["browser_download_url"].as_str() {
                metadata.insert("asset_url".to_string(), url.to_string());
            }
        }
        // All assets for glob matching
        let asset_list: Vec<serde_json::Value> = assets
            .iter()
            .map(|a| {
                serde_json::json!({
                    "name": a["name"].as_str().unwrap_or(""),
                    "url": a["browser_download_url"].as_str().unwrap_or(""),
                })
            })
            .collect();
        metadata.insert(
            "_assets".to_string(),
            serde_json::to_string(&asset_list).unwrap_or_default(),
        );
    }
    // Pre-computed prefixes
    if let (Some(owner), Some(name), Some(tag)) = (
        repo.split_once('/').map(|(o, _)| o),
        repo.split_once('/').map(|(_, n)| n),
        tag_name,
    ) {
        let release_prefix = format!("https://github.com/{owner}/{name}/releases/download/{tag}");
        metadata.insert("release_download_prefix".to_string(), release_prefix);
        let raw_prefix = format!("https://github.com/{owner}/{name}/raw/refs/tags/{tag}");
        metadata.insert("repo_raw_prefix".to_string(), raw_prefix);
    }
    Ok(CheckResult { version, metadata })
}

/// Build CheckResult metadata for a GitHub tag API response.
fn build_tag_metadata(
    repo: &str,
    version: String,
    json: &serde_json::Value,
) -> Result<CheckResult, RuntimeError> {
    let mut metadata = HashMap::new();
    metadata.insert("repo".to_string(), repo.to_string());
    if let Some((owner, name)) = repo.split_once('/') {
        metadata.insert("owner".to_string(), owner.to_string());
        metadata.insert("repo_name".to_string(), name.to_string());
    }
    if let Some(tag) = json["name"].as_str() {
        metadata.insert("tag_name".to_string(), tag.to_string());
    }
    if let Some(sha) = json["commit"]["sha"].as_str() {
        metadata.insert("commit_sha".to_string(), sha.to_string());
    }
    if let Some(url) = json["zipball_url"].as_str() {
        metadata.insert("zipball_url".to_string(), url.to_string());
    }
    if let Some(url) = json["tarball_url"].as_str() {
        metadata.insert("tarball_url".to_string(), url.to_string());
    }
    // Pre-computed prefixes
    if let (Some(owner), Some(name), Some(tag)) = (
        repo.split_once('/').map(|(o, _)| o),
        repo.split_once('/').map(|(_, n)| n),
        json["name"].as_str(),
    ) {
        let archive_prefix = format!("https://github.com/{owner}/{name}/archive/refs/tags/{tag}");
        metadata.insert("tag_archive_prefix".to_string(), archive_prefix);
        let raw_prefix = format!("https://github.com/{owner}/{name}/raw/refs/tags/{tag}");
        metadata.insert("repo_raw_prefix".to_string(), raw_prefix);
    }
    Ok(CheckResult { version, metadata })
}

/// Build CheckResult metadata for a GitHub repo commit API response.
fn build_repo_metadata(
    repo: &str,
    branch: Option<&str>,
    full_sha: &str,
    version: String,
    json: &serde_json::Value,
) -> Result<CheckResult, RuntimeError> {
    let mut metadata = HashMap::new();
    metadata.insert("repo".to_string(), repo.to_string());
    if let Some((owner, name)) = repo.split_once('/') {
        metadata.insert("owner".to_string(), owner.to_string());
        metadata.insert("repo_name".to_string(), name.to_string());
    }
    metadata.insert("full_sha".to_string(), full_sha.to_string());
    if let Some(b) = branch {
        metadata.insert("branch".to_string(), b.to_string());
    }
    if let Some(url) = json[0]["html_url"].as_str() {
        metadata.insert("html_url".to_string(), url.to_string());
    }
    if let Some(msg) = json[0]["commit"]["message"].as_str() {
        metadata.insert("commit_message".to_string(), msg.to_string());
    }
    if let Some(date) = json[0]["commit"]["committer"]["date"].as_str() {
        metadata.insert("commit_date".to_string(), date.to_string());
    }
    // Computed archive URLs
    if let (Some(owner), Some(name)) = (
        repo.split_once('/').map(|(o, _)| o),
        repo.split_once('/').map(|(_, n)| n),
    ) {
        let zipball_url = format!("https://github.com/{repo}/archive/{full_sha}.zip");
        let tarball_url = format!("https://github.com/{repo}/archive/{full_sha}.tar.gz");
        metadata.insert("zipball_url".to_string(), zipball_url);
        metadata.insert("tarball_url".to_string(), tarball_url);
        let archive_prefix = format!("https://github.com/{owner}/{name}/archive/{full_sha}");
        metadata.insert("commit_archive_prefix".to_string(), archive_prefix);
        let raw_sha_prefix = format!("https://github.com/{owner}/{name}/raw/{full_sha}");
        metadata.insert("repo_raw_prefix".to_string(), raw_sha_prefix);
        if let Some(b) = branch {
            let raw_branch_prefix = format!("https://github.com/{owner}/{name}/raw/refs/heads/{b}");
            metadata.insert("repo_raw_branch_prefix".to_string(), raw_branch_prefix);
        }
    }
    Ok(CheckResult { version, metadata })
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
    #[param(toml = "repo", type = ParamType::String, required, template)]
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
    base_url: String,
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

        let api_base = p
            .base_url
            .as_deref()
            .unwrap_or(DEFAULT_API_BASE)
            .trim_end_matches('/')
            .to_string();
        let api_key = resolve_api_key(p.api_key.as_deref());
        let timeout = p.timeout;

        Ok(Self {
            params: p,
            release_type,
            version_regex,
            base_url: api_base,
            api_key,
            client: reqwest::Client::builder()
                .timeout(Duration::from_secs(timeout))
                .build()
                .map_err(|e| {
                    RuntimeError::RepoDirError(format!("failed to create HTTP client: {e}"))
                })?,
        })
    }

    async fn check(&self, _runtime: &Runtime) -> Result<CheckResult, RuntimeError> {
        let kind = SourceKind::GitHubRelease;
        let headers = build_headers(&kind, &self.api_key)?;

        let extract =
            |json: &serde_json::Value| -> (Option<String>, Option<String>, Option<String>) {
                let tag_name = json["tag_name"].as_str().map(|s| s.to_string());
                let name = json["name"].as_str().map(|s| s.to_string());
                let raw = match self.release_type {
                    ReleaseType::Tag => tag_name.as_deref(),
                    ReleaseType::Title => name.as_deref(),
                };
                let version = raw.and_then(|r| {
                    self.version_regex
                        .captures(r)
                        .and_then(|caps| caps.name("version"))
                        .map(|m| m.as_str().to_string())
                });
                (version, tag_name, name)
            };

        // Try the dedicated "latest release" endpoint first. Only fall back to
        // listing releases when it *succeeds* but carries no version the regex
        // accepts — an API error (401/403/404/rate limit) must surface as-is
        // instead of being silently retried against a different endpoint.
        let latest_url = format!(
            "{}/repos/{}/releases/latest",
            self.base_url, self.params.repo
        );
        let mut latest_no_match: Option<String> = None;
        match github_get(&self.client, &kind, &latest_url, headers.clone()).await {
            Ok(json) => {
                let (version, tag_name, release_name) = extract(&json);
                if let Some(version) = version {
                    return build_release_metadata(
                        &self.params.repo,
                        version,
                        &json,
                        tag_name,
                        release_name,
                    );
                }
                latest_no_match = release_name.or(tag_name);
            }
            Err(e) if e.is_retryable() => return Err(e),
            Err(_) => {
                // e.g. 404 for a repository that has no releases at all — the
                // list endpoint may still be able to answer.
            }
        }

        let all_url = format!(
            "{}/repos/{}/releases?per_page=100",
            self.base_url, self.params.repo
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
            let (version_opt, tag_name, release_name) = extract(release);
            if let Some(version) = version_opt {
                return build_release_metadata(
                    &self.params.repo,
                    version,
                    release,
                    tag_name,
                    release_name,
                );
            }
        }

        // `tried` is empty when every release was filtered out as a prerelease.
        // Say so instead of printing an empty list, which reads like a bug.
        let detail = if tried.is_empty() && !releases.is_empty() && !self.params.include_prerelease
        {
            "every release was a prerelease — set include-prerelease = true to accept them"
                .to_string()
        } else if let Some(latest) = &latest_no_match {
            format!(
                "latest release is \"{latest}\"; no release matched. tried: [{}]",
                tried.join(", ")
            )
        } else {
            format!("tried: [{}]", tried.join(", "))
        };

        Err(RuntimeError::SourceError(
            kind.clone(),
            format!("version-regex did not match any release, {detail}"),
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
    #[param(toml = "repo", type = ParamType::String, required, template)]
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
    base_url: String,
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

        let api_base = p
            .base_url
            .as_deref()
            .unwrap_or(DEFAULT_API_BASE)
            .trim_end_matches('/')
            .to_string();
        let api_key = resolve_api_key(p.api_key.as_deref());
        let timeout = p.timeout;

        Ok(Self {
            params: p,
            version_regex,
            base_url: api_base,
            api_key,
            client: reqwest::Client::builder()
                .timeout(Duration::from_secs(timeout))
                .build()
                .map_err(|e| {
                    RuntimeError::RepoDirError(format!("failed to create HTTP client: {e}"))
                })?,
        })
    }

    async fn check(&self, _runtime: &Runtime) -> Result<CheckResult, RuntimeError> {
        let kind = SourceKind::GitHubTag;
        let headers = build_headers(&kind, &self.api_key)?;

        let url = format!(
            "{}/repos/{}/tags?per_page=100",
            self.base_url, self.params.repo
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
                return build_tag_metadata(&self.params.repo, version, tag);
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
    #[param(toml = "repo", type = ParamType::String, required, template)]
    pub repo: String,
    /// Git branch to check (defaults to the repository's default branch).
    #[param(toml = "branch", type = ParamType::String, template)]
    pub branch: Option<String>,
    /// Number of characters to truncate the commit SHA to (range 6–40, default 12).
    /// `hint_type` makes the GUI render a numeric field: without it the
    /// parameter has no declared type and a value typed there is written as a
    /// quoted string, which `parse_sha_length` then rejects.
    #[param(toml = "sha-length", parser = parse_sha_length, hint_name = "sha-length", hint_type = ParamType::Number)]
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
    base_url: String,
    api_key: Option<String>,
    sha_length: usize,
    client: reqwest::Client,
}

#[async_trait]
impl Source for GitHubRepoArchive {
    fn new(config: &TOMLTable) -> Result<Self, RuntimeError> {
        let p = GitHubRepoArchiveParams::from_table(config)?;

        let api_base = p
            .base_url
            .as_deref()
            .unwrap_or(DEFAULT_API_BASE)
            .trim_end_matches('/')
            .to_string();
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
            base_url: api_base,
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

    async fn check(&self, _runtime: &Runtime) -> Result<CheckResult, RuntimeError> {
        let kind = SourceKind::GitHubRepoArchive;
        let mut url = format!(
            "{}/repos/{}/commits?per_page=1",
            self.base_url, self.params.repo
        );
        if let Some(ref branch) = self.params.branch {
            url.push_str(&format!("&sha={branch}"));
        }

        let headers = build_headers(&kind, &self.api_key)?;
        let json = github_get(&self.client, &kind, &url, headers).await?;

        // Guard against an empty array: indexing `json[0]` blindly would panic
        // (or produce a misleading "missing commit sha" error) instead of
        // reporting that the branch simply does not exist.
        let first = json.as_array().and_then(|arr| arr.first()).ok_or_else(|| {
            RuntimeError::SourceError(
                kind.clone(),
                format!(
                    "no commits found for '{}' (branch {:?}) — the repository or branch may not exist",
                    self.params.repo,
                    self.params.branch.as_deref().unwrap_or("default")
                ),
            )
        })?;

        let sha = first["sha"].as_str().ok_or_else(|| {
            RuntimeError::SourceError(kind, "GitHub API response missing commit sha".to_string())
        })?;

        let full_sha = sha.to_string();
        // SHAs are ASCII hex, so byte slicing cannot split a UTF-8 char.
        let len = self.sha_length.min(sha.len());
        let version = sha[..len].to_string();
        build_repo_metadata(
            &self.params.repo,
            self.params.branch.as_deref(),
            &full_sha,
            version,
            &json,
        )
    }
}
