use std::collections::HashMap;
use std::time::Duration;

use async_trait::async_trait;
use regex::Regex;
use reqwest::header::{HeaderMap, HeaderValue, USER_AGENT};

use crate::common::RuntimeError;
use crate::data::{SourceKind, TOMLTable};
use crate::params::Param;
use crate::repo_paths::RepoPaths;
use crate::sources::{CheckResult, Source, format_tried};

/// Upper bound on the number of list pages the release and tag sources walk.
///
/// A matching `version-regex` normally hits within the first page or two; the
/// cap only stops a regex that matches nothing from scanning a repository's
/// entire history.
const MAX_LIST_PAGES: usize = 10;

/// Number of items requested per list page.
const LIST_PER_PAGE: usize = 100;

/// Resolve the API key: check param first, fall back to the GITCODE_TOKEN environment variable.
fn resolve_api_key(api_key: Option<&str>) -> Option<String> {
    api_key
        .map(String::from)
        .or_else(|| std::env::var("GITCODE_TOKEN").ok())
}

/// Build HTTP headers for a GitCode API request, optionally including an Authorization header.
///
/// GitCode API v5 supports both `PRIVATE-TOKEN` and `Authorization: Bearer` header styles.
fn build_headers(api_key: &Option<String>) -> Result<HeaderMap, RuntimeError> {
    let mut headers = HeaderMap::new();
    headers.insert(USER_AGENT, HeaderValue::from_static(crate::sources::APP_UA));
    if let Some(key) = api_key {
        // Use PRIVATE-TOKEN header (GitCode's primary auth mechanism)
        headers.insert(
            "PRIVATE-TOKEN",
            HeaderValue::from_str(key).map_err(|e| {
                RuntimeError::SourceError(
                    SourceKind::GitCodeRelease,
                    format!("invalid api-key: {e}"),
                )
            })?,
        );
    }
    Ok(headers)
}

/// A parsed GitCode API response plus its advertised page count.
///
/// GitCode reports pagination through `total_page`/`total_count` headers
/// instead of a `Link` header.
struct GitCodePage {
    json: serde_json::Value,
    total_pages: Option<u64>,
}

/// Make a GET request to the GitCode API and return the parsed body plus the
/// advertised number of pages (when the API provides it).
async fn gitcode_get_page(
    client: &reqwest::Client,
    kind: &SourceKind,
    url: &str,
    headers: HeaderMap,
) -> Result<GitCodePage, RuntimeError> {
    let response = client.get(url).headers(headers).send().await.map_err(|e| {
        RuntimeError::TransientError(kind.clone(), format!("HTTP request failed: {e}"))
    })?;

    if !response.status().is_success() {
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        return Err(RuntimeError::SourceError(
            kind.clone(),
            format!("GitCode API returned {status}: {body}"),
        ));
    }

    let total_pages = response
        .headers()
        .get("total_page")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse().ok());
    let json = response.json().await.map_err(|e| {
        RuntimeError::TransientError(kind.clone(), format!("failed to parse response: {e}"))
    })?;
    Ok(GitCodePage { json, total_pages })
}

/// Make a GET request to the GitCode API and return the response as parsed JSON.
async fn gitcode_get(
    client: &reqwest::Client,
    kind: &SourceKind,
    url: &str,
    headers: HeaderMap,
) -> Result<serde_json::Value, RuntimeError> {
    Ok(gitcode_get_page(client, kind, url, headers).await?.json)
}

// ---------------------------------------------------------------------------
// Shared metadata builders
// ---------------------------------------------------------------------------

fn build_release_metadata(
    repo: &str,
    version: String,
    json: &serde_json::Value,
    tag_name: Option<String>,
    release_name: Option<String>,
) -> Result<CheckResult, RuntimeError> {
    /// GitCode API returns browser_download_url with the api.gitcode.com
    /// domain, but the correct download URL uses gitcode.com. Rewrite it.
    fn fix_url(url: &str) -> String {
        url.replacen("https://api.gitcode.com/", "https://gitcode.com/", 1)
    }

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
    // GitCode release does not expose html_url or tarball_url/zipball_url
    // on the release object directly; assets contain browser_download_url.
    if let Some(date) = json["created_at"].as_str() {
        metadata.insert("published_at".to_string(), date.to_string());
    }
    // First asset
    if let Some(assets) = json["assets"].as_array() {
        if let Some(first) = assets.first() {
            if let Some(name) = first["name"].as_str() {
                metadata.insert("asset_name".to_string(), name.to_string());
            }
            if let Some(url) = first["browser_download_url"].as_str() {
                metadata.insert("asset_url".to_string(), fix_url(url));
            }
        }
        // All assets for glob matching
        let asset_list: Vec<serde_json::Value> = assets
            .iter()
            .map(|a| {
                serde_json::json!({
                    "name": a["name"].as_str().unwrap_or(""),
                    "url": fix_url(a["browser_download_url"].as_str().unwrap_or("")),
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
        let release_prefix = format!("https://gitcode.com/{owner}/{name}/releases/download/{tag}");
        metadata.insert("release_download_prefix".to_string(), release_prefix);
        let raw_prefix = format!("https://gitcode.com/{owner}/{name}/raw/{tag}");
        metadata.insert("repo_raw_prefix".to_string(), raw_prefix);
    }
    Ok(CheckResult { version, metadata })
}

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
    // Pre-computed prefixes
    if let (Some(owner), Some(name), Some(tag)) = (
        repo.split_once('/').map(|(o, _)| o),
        repo.split_once('/').map(|(_, n)| n),
        json["name"].as_str(),
    ) {
        let archive_prefix = format!("https://gitcode.com/{owner}/{name}/releases/download/{tag}");
        metadata.insert("tag_archive_prefix".to_string(), archive_prefix);
        let raw_prefix = format!("https://gitcode.com/{owner}/{name}/raw/{tag}");
        metadata.insert("repo_raw_prefix".to_string(), raw_prefix);
    }
    Ok(CheckResult { version, metadata })
}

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
        let zipball_url = format!("https://gitcode.com/{repo}/-/archive/{full_sha}.zip");
        let tarball_url = format!("https://gitcode.com/{repo}/-/archive/{full_sha}.tar.gz");
        metadata.insert("zipball_url".to_string(), zipball_url);
        metadata.insert("tarball_url".to_string(), tarball_url);
        let archive_prefix = format!("https://gitcode.com/{owner}/{name}/-/archive/{full_sha}");
        metadata.insert("commit_archive_prefix".to_string(), archive_prefix);
        let raw_sha_prefix = format!("https://gitcode.com/{owner}/{name}/raw/{full_sha}");
        metadata.insert("repo_raw_prefix".to_string(), raw_sha_prefix);
        if let Some(b) = branch {
            let raw_branch_prefix = format!("https://gitcode.com/{owner}/{name}/raw/branch/{b}");
            metadata.insert("repo_raw_branch_prefix".to_string(), raw_branch_prefix);
        }
    }
    Ok(CheckResult { version, metadata })
}

// ---------------------------------------------------------------------------
// GitCodeRelease
// ---------------------------------------------------------------------------

/// Which field of a GitCode release to extract the version string from.
enum ReleaseType {
    Tag,
    Title,
}

/// Typed parameters for GitCodeRelease.
#[derive(Param, Clone)]
#[param_source(
    "gitcode-release",
    description = "Fetches version info from the latest GitCode Release."
)]
pub struct GitCodeReleaseParams {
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
    /// GitCode API token for private repository access.
    #[param(toml = "api-key", type = ParamType::String)]
    pub api_key: Option<String>,
    /// Custom base URL for self-hosted GitCode.
    #[param(toml = "base-url", type = ParamType::String)]
    pub base_url: Option<String>,
    /// Request timeout in seconds.
    #[param(toml = "timeout", parser = crate::sources::parse_timeout, hint_name = "timeout", hint_type = ParamType::Number)]
    pub timeout: u64,
}

/// Source that checks the latest GitCode release for a repository.
pub struct GitCodeRelease {
    params: GitCodeReleaseParams,
    release_type: ReleaseType,
    version_regex: Regex,
    _base_url: String,
    api_key: Option<String>,
    client: reqwest::Client,
}

#[async_trait]
impl Source for GitCodeRelease {
    fn new(config: &TOMLTable) -> Result<Self, RuntimeError> {
        let p = GitCodeReleaseParams::from_table(config)?;

        let release_type = match p.release_type.as_str() {
            "tag" => ReleaseType::Tag,
            "title" => ReleaseType::Title,
            _ => {
                return Err(RuntimeError::SourceError(
                    SourceKind::GitCodeRelease,
                    format!(
                        "invalid type '{}', expected 'tag' or 'title'",
                        p.release_type
                    ),
                ));
            }
        };

        let version_regex = Regex::new(&p.version_regex).map_err(|e| {
            RuntimeError::SourceError(
                SourceKind::GitCodeRelease,
                format!("invalid version-regex: {e}"),
            )
        })?;

        let _base_url = p
            .base_url
            .clone()
            .unwrap_or_else(|| "https://api.gitcode.com/api/v5".to_string());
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

    async fn check(&self, _runtime: &RepoPaths) -> Result<CheckResult, RuntimeError> {
        let kind = SourceKind::GitCodeRelease;
        let headers = build_headers(&self.api_key)?;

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

        // GitCode API v5 has a /releases/latest endpoint — try it first.
        let latest_url = format!(
            "{}/repos/{}/releases/latest",
            self._base_url, self.params.repo
        );
        if let Ok(json) = gitcode_get(&self.client, &kind, &latest_url, headers.clone()).await
            && let (Some(version), tag_name, release_name) = extract(&json)
        {
            return build_release_metadata(
                &self.params.repo,
                version,
                &json,
                tag_name,
                release_name,
            );
        }

        // Fallback: list releases newest-first and find the newest matching
        // one. The API defaults to oldest-first, so `direction=desc` is
        // required; pagination makes older channel lines reachable.
        let mut tried: Vec<String> = Vec::new();
        let mut page_number = 1usize;
        let mut saw_release = false;
        let mut stopped_at_limit = false;

        loop {
            if page_number > MAX_LIST_PAGES {
                stopped_at_limit = true;
                break;
            }

            let page_url = format!(
                "{}/repos/{}/releases?per_page={LIST_PER_PAGE}&direction=desc&page={page_number}",
                self._base_url, self.params.repo
            );
            let page = gitcode_get_page(&self.client, &kind, &page_url, headers.clone()).await?;
            let releases = page.json.as_array().ok_or_else(|| {
                RuntimeError::SourceError(
                    kind.clone(),
                    "GitCode API response is not an array".to_string(),
                )
            })?;
            if !releases.is_empty() {
                saw_release = true;
            }

            for release in releases {
                if !self.params.include_prerelease
                    && release["prerelease"].as_bool().unwrap_or(false)
                {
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

            let is_last_page = match page.total_pages {
                Some(total) => page_number as u64 >= total,
                None => releases.len() < LIST_PER_PAGE,
            };
            if is_last_page {
                break;
            }
            page_number += 1;
        }

        let detail = if tried.is_empty() && saw_release && !self.params.include_prerelease {
            "every release was a prerelease — set include-prerelease = true to accept them"
                .to_string()
        } else if stopped_at_limit {
            format!(
                "no release matched in the first {} releases, tried: {}",
                tried.len(),
                format_tried(&tried)
            )
        } else {
            format!("tried: {}", format_tried(&tried))
        };

        Err(RuntimeError::SourceError(
            kind.clone(),
            format!("version-regex did not match any release, {detail}"),
        ))
    }
}

// ---------------------------------------------------------------------------
// GitCodeTag
// ---------------------------------------------------------------------------

/// Typed parameters for GitCodeTag.
#[derive(Param, Clone)]
#[param_source(
    "gitcode-tag",
    description = "Fetches git tags from a GitCode repository and extracts the version from the tag name."
)]
pub struct GitCodeTagParams {
    /// Repository in "owner/repo" format.
    #[param(toml = "repo", type = ParamType::String, required, template)]
    pub repo: String,
    /// Regex to extract the version string from the tag name.
    #[param(toml = "version-regex", type = ParamType::String, required)]
    pub version_regex: String,
    /// How to parse the extracted version string.
    #[param(toml = "version-type", type = ParamType::String, choices = ["text", "dotted", "date", "datetime"])]
    pub version_type: Option<String>,
    /// GitCode API token for private repository access.
    #[param(toml = "api-key", type = ParamType::String)]
    pub api_key: Option<String>,
    /// Custom base URL for self-hosted GitCode.
    #[param(toml = "base-url", type = ParamType::String)]
    pub base_url: Option<String>,
    /// Request timeout in seconds.
    #[param(toml = "timeout", parser = crate::sources::parse_timeout, hint_name = "timeout", hint_type = ParamType::Number)]
    pub timeout: u64,
}

/// Source that checks the git tags of a GitCode repository for version info.
pub struct GitCodeTag {
    params: GitCodeTagParams,
    version_regex: Regex,
    _base_url: String,
    api_key: Option<String>,
    client: reqwest::Client,
}

#[async_trait]
impl Source for GitCodeTag {
    fn new(config: &TOMLTable) -> Result<Self, RuntimeError> {
        let p = GitCodeTagParams::from_table(config)?;

        let version_regex = Regex::new(&p.version_regex).map_err(|e| {
            RuntimeError::SourceError(
                SourceKind::GitCodeTag,
                format!("invalid version-regex: {e}"),
            )
        })?;

        let _base_url = p
            .base_url
            .clone()
            .unwrap_or_else(|| "https://api.gitcode.com/api/v5".to_string());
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

    async fn check(&self, _runtime: &RepoPaths) -> Result<CheckResult, RuntimeError> {
        let kind = SourceKind::GitCodeTag;
        let headers = build_headers(&self.api_key)?;

        // Tags are paginated newest-first; without an explicit page size the
        // API returns only the first dozen, so older release lines need
        // pagination to be reachable.
        let mut tried: Vec<String> = Vec::new();
        let mut page_number = 1usize;
        let mut stopped_at_limit = false;

        loop {
            if page_number > MAX_LIST_PAGES {
                stopped_at_limit = true;
                break;
            }

            let page_url = format!(
                "{}/repos/{}/tags?per_page={LIST_PER_PAGE}&page={page_number}",
                self._base_url, self.params.repo
            );
            let page = gitcode_get_page(&self.client, &kind, &page_url, headers.clone()).await?;
            let tags = page.json.as_array().ok_or_else(|| {
                RuntimeError::SourceError(
                    kind.clone(),
                    "GitCode API response is not an array".to_string(),
                )
            })?;

            for tag in tags {
                let name = tag["name"].as_str().ok_or_else(|| {
                    RuntimeError::SourceError(
                        kind.clone(),
                        "GitCode API tag missing 'name' field".to_string(),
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

            let is_last_page = match page.total_pages {
                Some(total) => page_number as u64 >= total,
                None => tags.len() < LIST_PER_PAGE,
            };
            if is_last_page {
                break;
            }
            page_number += 1;
        }

        let detail = if stopped_at_limit {
            format!(
                "version-regex did not match any tag in the first {} tags",
                tried.len()
            )
        } else {
            "version-regex did not match any tag".to_string()
        };

        Err(RuntimeError::SourceError(
            kind,
            format!("{detail}, tried: {}", format_tried(&tried)),
        ))
    }
}

// ---------------------------------------------------------------------------
// GitCodeRepoArchive
// ---------------------------------------------------------------------------

/// Parse `sha-length` as an optional integer from config.
fn parse_sha_length(config: &TOMLTable) -> Result<Option<i64>, RuntimeError> {
    Ok(config.get("sha-length").and_then(|v| v.as_integer()))
}

/// Typed parameters for GitCodeRepoArchive.
#[derive(Param, Clone)]
#[param_source(
    "gitcode-repo",
    description = "Retrieves the latest commit SHA from a GitCode repository."
)]
pub struct GitCodeRepoArchiveParams {
    /// Repository in "owner/repo" format.
    #[param(toml = "repo", type = ParamType::String, required, template)]
    pub repo: String,
    /// Git branch to check (defaults to the repository's default branch).
    #[param(toml = "branch", type = ParamType::String, template)]
    pub branch: Option<String>,
    /// Number of characters to truncate the commit SHA to (range 6–40, default 12).
    #[param(toml = "sha-length", parser = parse_sha_length)]
    pub sha_length: Option<i64>,
    /// GitCode API token for private repository access.
    #[param(toml = "api-key", type = ParamType::String)]
    pub api_key: Option<String>,
    /// Custom base URL for self-hosted GitCode.
    #[param(toml = "base-url", type = ParamType::String)]
    pub base_url: Option<String>,
    /// Request timeout in seconds.
    #[param(toml = "timeout", parser = crate::sources::parse_timeout, hint_name = "timeout", hint_type = ParamType::Number)]
    pub timeout: u64,
}

/// Source that checks the latest commit SHA of a GitCode repository branch.
/// The SHA is truncated to `sha-length` characters (default 12, range 6–40).
pub struct GitCodeRepoArchive {
    params: GitCodeRepoArchiveParams,
    _base_url: String,
    api_key: Option<String>,
    sha_length: usize,
    client: reqwest::Client,
}

#[async_trait]
impl Source for GitCodeRepoArchive {
    fn new(config: &TOMLTable) -> Result<Self, RuntimeError> {
        let p = GitCodeRepoArchiveParams::from_table(config)?;

        let _base_url = p
            .base_url
            .clone()
            .unwrap_or_else(|| "https://api.gitcode.com/api/v5".to_string());
        let api_key = resolve_api_key(p.api_key.as_deref());
        let timeout = p.timeout;

        let sha_length = p.sha_length.map(|n| n as usize).unwrap_or(12);
        if !(6..=40).contains(&sha_length) {
            return Err(RuntimeError::SourceError(
                SourceKind::GitCodeRepoArchive,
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

    async fn check(&self, _runtime: &RepoPaths) -> Result<CheckResult, RuntimeError> {
        let kind = SourceKind::GitCodeRepoArchive;
        let mut url = format!("{}/repos/{}/commits", self._base_url, self.params.repo);
        if let Some(ref branch) = self.params.branch {
            url.push_str(&format!("?sha={branch}"));
        }

        let headers = build_headers(&self.api_key)?;
        let json = gitcode_get(&self.client, &kind, &url, headers).await?;

        let sha = json[0]["sha"].as_str().ok_or_else(|| {
            RuntimeError::SourceError(kind, "GitCode API response missing commit sha".to_string())
        })?;

        let full_sha = sha.to_string();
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
