use async_trait::async_trait;
use regex::Regex;
use reqwest::header::{ACCEPT, AUTHORIZATION, HeaderMap, HeaderValue, USER_AGENT};

use crate::common::RuntimeError;
use crate::repo::{SourceKind, TOMLTable};
use crate::runtime::Runtime;
use crate::sources::Source;

/// Resolve the API key: check config first, fall back to the GH_TOKEN environment variable.
fn resolve_api_key(config: &TOMLTable) -> Option<String> {
    config
        .get("api-key")
        .and_then(|v| v.as_str())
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

/// Source that checks the latest GitHub release for a repository.
pub struct GitHubRelease {
    repo: String,
    release_type: ReleaseType,
    version_regex: Regex,
    _base_url: String,
    api_key: Option<String>,
    include_prerelease: bool,
    client: reqwest::Client,
}

#[async_trait]
impl Source for GitHubRelease {
    fn new(config: &TOMLTable) -> Result<Self, RuntimeError> {
        let get_str = |key: &str| -> Result<String, RuntimeError> {
            config
                .get(key)
                .and_then(|v| v.as_str())
                .map(String::from)
                .ok_or_else(|| {
                    RuntimeError::SourceError(
                        SourceKind::GitHubRelease,
                        format!("missing required field: {key}"),
                    )
                })
        };

        let repo = get_str("repo")?;

        let type_str = get_str("type")?;
        let release_type = match type_str.as_str() {
            "tag" => ReleaseType::Tag,
            "title" => ReleaseType::Title,
            _ => {
                return Err(RuntimeError::SourceError(
                    SourceKind::GitHubRelease,
                    format!("invalid type '{type_str}', expected 'tag' or 'title'"),
                ));
            }
        };

        let version_regex_str = get_str("version-regex")?;
        let version_regex = Regex::new(&version_regex_str).map_err(|e| {
            RuntimeError::SourceError(
                SourceKind::GitHubRelease,
                format!("invalid version-regex: {e}"),
            )
        })?;

        let _base_url = config
            .get("base-url")
            .and_then(|v| v.as_str())
            .unwrap_or("https://api.github.com")
            .to_string();

        let api_key = resolve_api_key(config);

        let include_prerelease = config
            .get("include-prerelease")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);

        Ok(Self {
            repo,
            release_type,
            version_regex,
            _base_url,
            api_key,
            include_prerelease,
            client: reqwest::Client::new(),
        })
    }

    async fn check(&self, _runtime: &Runtime) -> Result<String, RuntimeError> {
        let kind = SourceKind::GitHubRelease;
        let headers = build_headers(&kind, &self.api_key)?;

        // Extract version from a release JSON object using version_regex.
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

        // Fast path: try the latest release first.
        let latest_url = format!("{}/repos/{}/releases/latest", self._base_url, self.repo);
        if let Ok(json) = github_get(&self.client, &kind, &latest_url, headers.clone()).await
            && let Some(version) = extract(&json)
        {
            return Ok(version);
        }

        // Fallback: list all releases and pick the newest one matching the regex.
        let all_url = format!(
            "{}/repos/{}/releases?per_page=100",
            self._base_url, self.repo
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
            if !self.include_prerelease && release["prerelease"].as_bool().unwrap_or(false) {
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

/// Source that checks the git tags of a GitHub repository for version info.
/// Useful when a project tags their repo but doesn't use GitHub Releases.
pub struct GitHubTag {
    repo: String,
    version_regex: Regex,
    _base_url: String,
    api_key: Option<String>,
    client: reqwest::Client,
}

#[async_trait]
impl Source for GitHubTag {
    fn new(config: &TOMLTable) -> Result<Self, RuntimeError> {
        let get_str = |key: &str| -> Result<String, RuntimeError> {
            config
                .get(key)
                .and_then(|v| v.as_str())
                .map(String::from)
                .ok_or_else(|| {
                    RuntimeError::SourceError(
                        SourceKind::GitHubTag,
                        format!("missing required field: {key}"),
                    )
                })
        };

        let repo = get_str("repo")?;

        let version_regex_str = get_str("version-regex")?;
        let version_regex = Regex::new(&version_regex_str).map_err(|e| {
            RuntimeError::SourceError(SourceKind::GitHubTag, format!("invalid version-regex: {e}"))
        })?;

        let _base_url = config
            .get("base-url")
            .and_then(|v| v.as_str())
            .unwrap_or("https://api.github.com")
            .to_string();

        let api_key = resolve_api_key(config);

        Ok(Self {
            repo,
            version_regex,
            _base_url,
            api_key,
            client: reqwest::Client::new(),
        })
    }

    async fn check(&self, _runtime: &Runtime) -> Result<String, RuntimeError> {
        let kind = SourceKind::GitHubTag;
        let headers = build_headers(&kind, &self.api_key)?;

        // GitHub tags API returns tags sorted by creation time (most recent first).
        let url = format!("{}/repos/{}/tags?per_page=100", self._base_url, self.repo);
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

/// Source that checks the latest commit SHA of a GitHub repository branch.
/// The SHA is truncated to `sha-length` characters (default 12, range 6–40).
pub struct GitHubRepoArchive {
    repo: String,
    branch: Option<String>,
    _base_url: String,
    api_key: Option<String>,
    sha_length: usize,
    client: reqwest::Client,
}

#[async_trait]
impl Source for GitHubRepoArchive {
    fn new(config: &TOMLTable) -> Result<Self, RuntimeError> {
        let repo = config
            .get("repo")
            .and_then(|v| v.as_str())
            .map(String::from)
            .ok_or_else(|| {
                RuntimeError::SourceError(
                    SourceKind::GitHubRepoArchive,
                    "missing required field: repo".to_string(),
                )
            })?;

        let branch = config
            .get("branch")
            .and_then(|v| v.as_str())
            .map(String::from);

        let _base_url = config
            .get("base-url")
            .and_then(|v| v.as_str())
            .unwrap_or("https://api.github.com")
            .to_string();

        let api_key = resolve_api_key(config);

        let sha_length = config
            .get("sha-length")
            .and_then(|v| v.as_integer())
            .map(|n| n as usize)
            .unwrap_or(12);

        if !(6..=40).contains(&sha_length) {
            return Err(RuntimeError::SourceError(
                SourceKind::GitHubRepoArchive,
                format!("sha-length must be between 6 and 40, got {sha_length}"),
            ));
        }

        Ok(Self {
            repo,
            branch,
            _base_url,
            api_key,
            sha_length,
            client: reqwest::Client::new(),
        })
    }

    async fn check(&self, _runtime: &Runtime) -> Result<String, RuntimeError> {
        let kind = SourceKind::GitHubRepoArchive;
        let mut url = format!("{}/repos/{}/commits?per_page=1", self._base_url, self.repo);
        if let Some(ref branch) = self.branch {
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
