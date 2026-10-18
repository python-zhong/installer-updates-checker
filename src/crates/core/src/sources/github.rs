use std::collections::HashMap;
use std::time::Duration;

use async_trait::async_trait;
use regex::Regex;
use reqwest::header::{ACCEPT, AUTHORIZATION, HeaderMap, HeaderValue, LINK, USER_AGENT};

use crate::common::RuntimeError;
use crate::data::{SourceKind, TOMLTable};
use crate::params::Param;
use crate::repo_paths::RepoPaths;
use crate::sources::{CheckResult, Source, format_tried};

/// Default GitHub API base, used when `base-url` is not configured.
/// Override it to point at a GitHub Enterprise instance.
const DEFAULT_API_BASE: &str = "https://api.github.com";

/// Upper bound on the number of list pages the release and tag sources walk.
///
/// A matching `version-regex` normally hits within the first page or two; the
/// cap only stops a regex that matches nothing from scanning a repository's
/// entire history and exhausting the API rate limit.
const MAX_LIST_PAGES: usize = 10;

/// Number of items requested per list page (the GitHub API maximum).
const LIST_PER_PAGE: usize = 100;

/// Resolve the API key for a GitHub host.
///
/// Precedence mirrors the `gh` CLI (`cli/go-gh`, `pkg/auth.tokenForHost`), which
/// chooses variables by host rather than using a single global order:
///
/// | host                                      | order |
/// | ----------------------------------------- | ----- |
/// | github.com, `*.ghe.com`, github.localhost  | `GH_TOKEN`, then `GITHUB_TOKEN` |
/// | anything else (GitHub Enterprise Server)   | `GH_ENTERPRISE_TOKEN`, `GITHUB_ENTERPRISE_TOKEN`, then `GH_TOKEN`, `GITHUB_TOKEN` |
///
/// One deliberate difference from `gh`: on an Enterprise host `gh` stops after
/// the two `*_ENTERPRISE_TOKEN` variables, whereas this falls back to the public
/// ones. The enterprise variables keep `gh`'s precedence, so a config that works
/// with `gh` still works here; the fallback only exists so that pointing
/// `base-url` at an Enterprise instance while authenticating with `GH_TOKEN`
/// keeps working, which it did before this host-aware lookup existed. It is a
/// compatibility tail, not part of `gh`'s contract.
///
/// An explicit `api-key` in the config always wins over the environment.
///
/// The environment is injected instead of read directly so the precedence can be
/// unit tested without mutating the process environment, which would race with
/// every other test running in the same binary.
fn resolve_api_key_with(
    api_key: Option<&str>,
    base_url: &str,
    env: impl Fn(&str) -> Option<String>,
) -> Option<String> {
    if let Some(key) = api_key {
        return Some(key.to_string());
    }

    if is_enterprise_host(base_url) {
        env("GH_ENTERPRISE_TOKEN")
            .or_else(|| env("GITHUB_ENTERPRISE_TOKEN"))
            // Compatibility tail, see the doc comment above.
            .or_else(|| env("GH_TOKEN"))
            .or_else(|| env("GITHUB_TOKEN"))
    } else {
        env("GH_TOKEN").or_else(|| env("GITHUB_TOKEN"))
    }
}

/// Whether `base_url` points somewhere other than github.com.
///
/// Only the hostname matters: `https://api.github.com`, `https://github.com` and
/// a bare `github.com` are all the public API. This follows `gh`'s own
/// `NormalizeHostname`, under which `*.github.com` and `*.ghe.com` (tenancy)
/// count as public and `github.localhost` exists for local development.
fn is_enterprise_host(base_url: &str) -> bool {
    let with_scheme = if base_url.contains("://") {
        base_url.to_string()
    } else {
        format!("https://{base_url}")
    };
    let Ok(parsed) = url::Url::parse(&with_scheme) else {
        // Unparseable input: assume the public API rather than silently
        // demanding enterprise-only variables.
        return false;
    };
    let Some(host) = parsed.host_str().map(str::to_ascii_lowercase) else {
        return false;
    };

    if host == "github.com" || host.ends_with(".github.com") {
        return false;
    }
    if host == "localhost" || host.ends_with(".localhost") {
        return false;
    }
    if host == "ghe.com" || host.ends_with(".ghe.com") {
        return false;
    }
    true
}

/// Resolve the API key for this source's configured host.
///
/// An empty variable counts as unset, matching `gh`'s `os.Getenv(name) != ""`
/// check — otherwise an empty `GH_TOKEN` would shadow a valid `GITHUB_TOKEN`.
fn resolve_api_key(api_key: Option<&str>, base_url: &str) -> Option<String> {
    resolve_api_key_with(api_key, base_url, |name| {
        std::env::var(name).ok().filter(|v| !v.is_empty())
    })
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

/// A parsed GitHub API response together with its pagination cursor.
///
/// Only the tag source follows pagination; `github_get` keeps the other
/// callers on a single page by discarding `next_url`.
struct GitHubPage {
    json: serde_json::Value,
    next_url: Option<String>,
}

/// Return the `rel="next"` target of an RFC 8288 `Link` header, if present.
fn next_link(headers: &HeaderMap) -> Option<String> {
    let value = headers.get(LINK)?.to_str().ok()?;
    value.split(',').find_map(|part| {
        // A Link header may carry several relations; only the next one matters.
        if !part.contains(r#"rel="next""#) {
            return None;
        }
        let start = part.find('<')? + 1;
        let end = part[start..].find('>')? + start;
        Some(part[start..end].to_string())
    })
}

/// Make a GET request to the GitHub API and return the parsed body plus the
/// URL of the following page (when the API advertises one).
async fn github_get_page(
    client: &reqwest::Client,
    kind: &SourceKind,
    url: &str,
    headers: HeaderMap,
) -> Result<GitHubPage, RuntimeError> {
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

    let next_url = next_link(response.headers());
    let json = response.json().await.map_err(|e| {
        RuntimeError::TransientError(kind.clone(), format!("failed to parse response: {e}"))
    })?;
    Ok(GitHubPage { json, next_url })
}

/// Make a GET request to the GitHub API and return the response as parsed JSON.
async fn github_get(
    client: &reqwest::Client,
    kind: &SourceKind,
    url: &str,
    headers: HeaderMap,
) -> Result<serde_json::Value, RuntimeError> {
    Ok(github_get_page(client, kind, url, headers).await?.json)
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
        let api_key = resolve_api_key(p.api_key.as_deref(), &api_base);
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

    async fn check(&self, _runtime: &RepoPaths) -> Result<CheckResult, RuntimeError> {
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

        // Releases are paginated newest-first. Older channel lines (a v2 release
        // behind many v3 releases, for example) can sit past the first page, so
        // follow `rel="next"` until a release matches.
        let mut url = Some(format!(
            "{}/repos/{}/releases?per_page={LIST_PER_PAGE}",
            self.base_url, self.params.repo
        ));
        let mut tried: Vec<String> = Vec::new();
        let mut pages_fetched = 0usize;
        let mut saw_release = false;
        let mut stopped_at_limit = false;

        while let Some(page_url) = url {
            if pages_fetched == MAX_LIST_PAGES {
                stopped_at_limit = true;
                break;
            }

            let page = github_get_page(&self.client, &kind, &page_url, headers.clone()).await?;
            let releases = page.json.as_array().ok_or_else(|| {
                RuntimeError::SourceError(
                    kind.clone(),
                    "GitHub API response is not an array".to_string(),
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

            pages_fetched += 1;
            url = page.next_url;
        }

        // `tried` is empty when every release was filtered out as a prerelease.
        // Say so instead of printing an empty list, which reads like a bug.
        let detail = if tried.is_empty() && saw_release && !self.params.include_prerelease {
            "every release was a prerelease — set include-prerelease = true to accept them"
                .to_string()
        } else if let Some(latest) = &latest_no_match {
            format!(
                "latest release is \"{latest}\"; no release matched. tried: {}",
                format_tried(&tried)
            )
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
        let api_key = resolve_api_key(p.api_key.as_deref(), &api_base);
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

    async fn check(&self, _runtime: &RepoPaths) -> Result<CheckResult, RuntimeError> {
        let kind = SourceKind::GitHubTag;
        let headers = build_headers(&kind, &self.api_key)?;

        // Tags are paginated newest-first. A release line can sit far past the
        // first page (Python 3.11, for example, starts on page 2 once newer
        // alphas exist), so follow `rel="next"` until a tag matches.
        let mut url = Some(format!(
            "{}/repos/{}/tags?per_page={LIST_PER_PAGE}",
            self.base_url, self.params.repo
        ));
        let mut tried: Vec<String> = Vec::new();
        let mut pages_fetched = 0usize;
        let mut stopped_at_limit = false;

        while let Some(page_url) = url {
            if pages_fetched == MAX_LIST_PAGES {
                stopped_at_limit = true;
                break;
            }

            let page = github_get_page(&self.client, &kind, &page_url, headers.clone()).await?;
            let tags = page.json.as_array().ok_or_else(|| {
                RuntimeError::SourceError(
                    kind.clone(),
                    "GitHub API response is not an array".to_string(),
                )
            })?;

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

            pages_fetched += 1;
            url = page.next_url;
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
        let api_key = resolve_api_key(p.api_key.as_deref(), &api_base);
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

    async fn check(&self, _runtime: &RepoPaths) -> Result<CheckResult, RuntimeError> {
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

#[cfg(test)]
mod auth_tests {
    use super::{is_enterprise_host, resolve_api_key_with};

    /// Build a fake environment lookup. Mirrors the real reader, including its
    /// "an empty variable is unset" rule, so the two cannot drift apart.
    fn env<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        move |name| {
            pairs
                .iter()
                .find(|(k, _)| *k == name)
                .map(|(_, v)| (*v).to_string())
                .filter(|v| !v.is_empty())
        }
    }

    fn resolve(api_key: Option<&str>, base_url: &str, pairs: &[(&str, &str)]) -> Option<String> {
        resolve_api_key_with(api_key, base_url, env(pairs))
    }

    // ── precedence on the public API (mirrors `gh`) ────────────────────────

    #[test]
    fn gh_token_wins_over_github_token() {
        let got = resolve(
            None,
            "https://api.github.com",
            &[("GH_TOKEN", "from-gh"), ("GITHUB_TOKEN", "from-github")],
        );
        assert_eq!(got.as_deref(), Some("from-gh"));
    }

    /// The point of the change: `GITHUB_TOKEN` alone now works, which is the
    /// variable CI systems set by default.
    #[test]
    fn github_token_is_used_when_gh_token_is_absent() {
        let got = resolve(None, "https://api.github.com", &[("GITHUB_TOKEN", "ci")]);
        assert_eq!(got.as_deref(), Some("ci"));
    }

    /// An empty variable counts as unset, so an empty `GH_TOKEN` must not
    /// shadow a real `GITHUB_TOKEN`.
    #[test]
    fn empty_gh_token_does_not_shadow_github_token() {
        let got = resolve(
            None,
            "https://api.github.com",
            &[("GH_TOKEN", ""), ("GITHUB_TOKEN", "ci")],
        );
        assert_eq!(got.as_deref(), Some("ci"));
    }

    #[test]
    fn explicit_api_key_beats_every_variable() {
        let got = resolve(
            Some("from-config"),
            "https://api.github.com",
            &[("GH_TOKEN", "from-gh"), ("GITHUB_TOKEN", "from-github")],
        );
        assert_eq!(got.as_deref(), Some("from-config"));
    }

    #[test]
    fn no_token_anywhere_resolves_to_none() {
        assert_eq!(resolve(None, "https://api.github.com", &[]), None);
    }

    #[test]
    fn alternates_of_the_public_host_behave_the_same() {
        for base in [
            "https://api.github.com",
            "https://github.com",
            "github.com",
            "https://API.GITHUB.COM",
            "https://uploads.github.com",
            "https://acme.ghe.com", // tenancy instance
        ] {
            let got = resolve(None, base, &[("GITHUB_TOKEN", "ci"), ("GH_TOKEN", "gh")]);
            assert_eq!(got.as_deref(), Some("gh"), "base_url {base}");
        }
    }

    // ── enterprise hosts use their own variables ───────────────────────────

    #[test]
    fn enterprise_hosts_prefer_enterprise_variables() {
        let got = resolve(
            None,
            "https://ghe.example.com/api/v3",
            &[
                ("GH_ENTERPRISE_TOKEN", "ent-gh"),
                ("GITHUB_ENTERPRISE_TOKEN", "ent-github"),
            ],
        );
        assert_eq!(got.as_deref(), Some("ent-gh"));
    }

    #[test]
    fn enterprise_falls_back_to_github_enterprise_token() {
        let got = resolve(
            None,
            "https://ghe.example.com",
            &[("GITHUB_ENTERPRISE_TOKEN", "ent-github")],
        );
        assert_eq!(got.as_deref(), Some("ent-github"));
    }

    /// Enterprise variables are consulted before the public ones, so a config
    /// that works with `gh` resolves to the same token here.
    #[test]
    fn enterprise_variables_outrank_public_ones_on_enterprise_hosts() {
        let got = resolve(
            None,
            "https://ghe.example.com",
            &[("GITHUB_ENTERPRISE_TOKEN", "ent"), ("GH_TOKEN", "public")],
        );
        assert_eq!(got.as_deref(), Some("ent"));
    }

    /// Documented difference from `gh`: rather than failing outright when only a
    /// public token is set, fall back to it. This keeps setups that authenticate
    /// to an Enterprise host with `GH_TOKEN` working, which they did before the
    /// lookup became host-aware.
    #[test]
    fn enterprise_host_falls_back_to_public_tokens_as_a_compatibility_tail() {
        let got = resolve(
            None,
            "https://ghe.example.com",
            &[("GH_TOKEN", "public"), ("GITHUB_TOKEN", "ci")],
        );
        assert_eq!(got.as_deref(), Some("public"));
    }

    #[test]
    fn localhost_counts_as_public() {
        assert!(!is_enterprise_host("https://github.localhost"));
        assert!(!is_enterprise_host("http://localhost:3000"));
    }

    #[test]
    fn unparseable_base_url_falls_back_to_the_public_rules() {
        // Better to try the public variables than to demand enterprise-only ones.
        let got = resolve(None, "not a url", &[("GITHUB_TOKEN", "ci")]);
        assert_eq!(got.as_deref(), Some("ci"));
        assert!(!is_enterprise_host("not a url"));
    }
}

#[cfg(test)]
mod pagination_tests {
    use super::{format_tried, next_link};
    use reqwest::header::{HeaderMap, HeaderValue, LINK};

    fn link_header(value: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(LINK, HeaderValue::from_str(value).unwrap());
        headers
    }

    #[test]
    fn next_link_returns_the_next_relation() {
        let headers = link_header(
            r#"<https://api.github.com/repositories/1/tags?per_page=100&page=2>; rel="next", <https://api.github.com/repositories/1/tags?per_page=100&page=7>; rel="last""#,
        );
        assert_eq!(
            next_link(&headers).as_deref(),
            Some("https://api.github.com/repositories/1/tags?per_page=100&page=2")
        );
    }

    #[test]
    fn next_link_is_none_on_the_last_page() {
        let headers = link_header(r#"<https://api.github.com/x?page=1>; rel="prev""#);
        assert_eq!(next_link(&headers), None);
    }

    #[test]
    fn next_link_is_none_without_the_header() {
        assert_eq!(next_link(&HeaderMap::new()), None);
    }

    #[test]
    fn format_tried_keeps_short_lists_intact() {
        let tried = vec!["v1.0.0".to_string(), "v1.0.1".to_string()];
        assert_eq!(format_tried(&tried), "[v1.0.0, v1.0.1]");
    }

    #[test]
    fn format_tried_summarizes_long_lists() {
        let tried: Vec<String> = (0..150).map(|n| format!("v{n}")).collect();
        let rendered = format_tried(&tried);
        assert!(rendered.starts_with("[v0, v1,"), "{rendered}");
        assert!(rendered.ends_with("... (50 more)]"), "{rendered}");
    }
}
