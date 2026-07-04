use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::io::Read;
use std::path::PathBuf;
use std::time::Duration;

use async_trait::async_trait;
use regex::Regex;

use crate::common::RuntimeError;
use crate::params::Param;
use crate::repo::{SourceKind, TOMLTable};
use crate::runtime::Runtime;
use crate::sources::{CheckResult, Source};

/// Typed parameters for WinGet.
#[derive(Param)]
#[param_source(
    "winget",
    description = "Queries the Windows Package Manager (WinGet) Source V2 cache for package versions."
)]
pub struct WinGetParams {
    /// WinGet package identifier (e.g. "Microsoft.VisualStudioCode").
    #[param(toml = "winget-id", type = ParamType::String, required)]
    pub winget_id: String,
    /// Base URL of the WinGet cache index.
    #[param(toml = "source-url", type = ParamType::String, default = "https://cdn.winget.microsoft.com/cache")]
    pub source_url: String,
    /// Regex to extract the version string from the raw WinGet version (optional).
    #[param(toml = "version-regex", type = ParamType::String)]
    pub version_regex: Option<String>,
    /// How to parse the extracted version string.
    #[param(toml = "version-type", type = ParamType::String, choices = ["text", "dotted", "date", "datetime"])]
    pub version_type: Option<String>,
    /// Request timeout in seconds.
    #[param(toml = "timeout", parser = crate::sources::parse_timeout, hint_name = "timeout", hint_type = ParamType::Number)]
    pub timeout: u64,
}

/// Source that queries the WinGet package index (via a local cached copy) for the latest version.
///
/// Uses WinGet Source V2 (`source2.msix`).
///
/// When `version-regex` is specified, the raw version from the WinGet cache is
/// matched against the regex and the `version` capture group is returned.
/// Otherwise the raw version string is returned as-is.
pub struct WinGet {
    params: WinGetParams,
    cache_dir: String,
    version_regex: Option<Regex>,
    client: reqwest::Client,
}

impl WinGet {
    /// Compute a hash of the source URL for use as a cache directory name.
    fn hash_source_url(url: &str) -> String {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        url.hash(&mut hasher);
        format!("{:x}", hasher.finish())
    }

    /// Build the URL for the source2.msix file (WinGet Source V2) from the cache base URL.
    fn msix_url_from(cache_url: &str) -> String {
        let base = cache_url.trim_end_matches('/');
        format!("{base}/source2.msix")
    }

    /// Get the per-source cache data directory.
    fn data_dir(&self, runtime: &Runtime) -> PathBuf {
        runtime
            .source_data_dir()
            .join("winget")
            .join(&self.cache_dir)
    }

    /// Path to the file that stores the cached source version.
    fn cache_info_path(&self, runtime: &Runtime) -> PathBuf {
        self.data_dir(runtime).join("cache.info")
    }

    /// Path to the downloaded source2.msix file.
    fn msix_path(&self, runtime: &Runtime) -> PathBuf {
        self.data_dir(runtime).join("source2.msix")
    }

    /// Path to the extracted index.db file.
    fn index_path(&self, runtime: &Runtime) -> PathBuf {
        self.data_dir(runtime).join("index.db")
    }

    /// Read the cached source version string from disk, if it exists.
    fn read_cache_version(&self, runtime: &Runtime) -> Option<String> {
        std::fs::read_to_string(self.cache_info_path(runtime))
            .ok()
            .map(|s| s.trim().to_string())
    }

    /// Send a HEAD request to get the remote source version (via x-ms-meta-sourceversion or ETag).
    async fn head_source_version(
        &self,
        client: &reqwest::Client,
        msix_url: &str,
    ) -> Result<String, RuntimeError> {
        let kind = SourceKind::WinGet;
        let response = client.head(msix_url).send().await.map_err(|e| {
            RuntimeError::TransientError(kind.clone(), format!("WinGet HEAD request failed: {e}"))
        })?;

        if !response.status().is_success() {
            return Err(RuntimeError::SourceError(
                kind,
                format!("WinGet cache HEAD returned {}", response.status()),
            ));
        }

        let version = response
            .headers()
            .get("x-ms-meta-sourceversion")
            .or_else(|| response.headers().get("etag"))
            .and_then(|v| v.to_str().ok())
            .map(String::from)
            .ok_or_else(|| {
                RuntimeError::SourceError(
                    kind,
                    "neither x-ms-meta-sourceversion nor ETag header found".to_string(),
                )
            })?;

        Ok(version)
    }

    /// Download the source2.msix file from the remote cache.
    async fn download_source(
        &self,
        client: &reqwest::Client,
        msix_url: &str,
        runtime: &Runtime,
    ) -> Result<(), RuntimeError> {
        let kind = SourceKind::WinGet;
        let response = client.get(msix_url).send().await.map_err(|e| {
            RuntimeError::TransientError(kind.clone(), format!("WinGet cache download failed: {e}"))
        })?;

        if !response.status().is_success() {
            return Err(RuntimeError::SourceError(
                kind.clone(),
                format!("WinGet cache download returned {}", response.status()),
            ));
        }

        let bytes = response.bytes().await.map_err(|e| {
            RuntimeError::SourceError(
                kind.clone(),
                format!("failed to read WinGet source bytes: {e}"),
            )
        })?;

        tokio::fs::write(self.msix_path(runtime), &bytes)
            .await
            .map_err(|e| {
                RuntimeError::SourceError(kind, format!("failed to write source2.msix: {e}"))
            })?;

        Ok(())
    }

    /// Extract Public/index.db from the downloaded source2.msix (ZIP) archive.
    fn extract_index_db(&self, runtime: &Runtime) -> Result<(), RuntimeError> {
        let kind = SourceKind::WinGet;
        let file = std::fs::File::open(self.msix_path(runtime)).map_err(|e| {
            RuntimeError::SourceError(kind.clone(), format!("failed to open source2.msix: {e}"))
        })?;
        let mut archive = zip::ZipArchive::new(file).map_err(|e| {
            RuntimeError::SourceError(
                kind.clone(),
                format!("failed to read source2.msix as ZIP: {e}"),
            )
        })?;

        let mut buf = Vec::new();
        archive
            .by_name("Public/index.db")
            .map_err(|_| {
                RuntimeError::SourceError(
                    kind.clone(),
                    "Public/index.db not found in source2.msix".to_string(),
                )
            })?
            .read_to_end(&mut buf)
            .map_err(|e| {
                RuntimeError::SourceError(
                    kind.clone(),
                    format!("failed to read Public/index.db from archive: {e}"),
                )
            })?;

        std::fs::write(self.index_path(runtime), buf).map_err(|e| {
            RuntimeError::SourceError(kind, format!("failed to write index.db: {e}"))
        })?;

        Ok(())
    }

    /// Query the extracted index.db for the latest version of the configured winget-id.
    fn query_latest_version(
        &self,
        runtime: &Runtime,
    ) -> Result<(String, HashMap<String, String>), RuntimeError> {
        let kind = SourceKind::WinGet;
        let conn = rusqlite::Connection::open(self.index_path(runtime)).map_err(|e| {
            RuntimeError::SourceError(kind.clone(), format!("failed to open index.db: {e}"))
        })?;

        conn.query_row(
            "SELECT latest_version FROM packages WHERE id = ?1 COLLATE NOCASE",
            [&self.params.winget_id],
            |row| {
                let version: String = row.get(0)?;
                Ok((version, HashMap::new()))
            },
        )
        .map_err(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => RuntimeError::SourceError(
                kind,
                format!(
                    "package '{}' not found in WinGet index",
                    self.params.winget_id
                ),
            ),
            other => RuntimeError::SourceError(kind, format!("index.db query failed: {other}")),
        })
    }

    /// Persist the current source version to the local cache.info file.
    fn write_cache_version(&self, version: &str, runtime: &Runtime) -> Result<(), RuntimeError> {
        std::fs::write(self.cache_info_path(runtime), version).map_err(|e| {
            RuntimeError::SourceError(
                SourceKind::WinGet,
                format!("failed to write cache.info: {e}"),
            )
        })
    }

    /// Refresh the local WinGet cache: download source2.msix and extract index.db
    /// if the remote source version has changed (or no local cache exists).
    pub async fn refresh_cache(&self, runtime: &Runtime) -> Result<(), RuntimeError> {
        let kind = SourceKind::WinGet;

        let data_dir = self.data_dir(runtime);
        tokio::fs::create_dir_all(&data_dir).await.map_err(|e| {
            RuntimeError::SourceError(kind, format!("failed to create winget data dir: {e}"))
        })?;

        let msix_url = Self::msix_url_from(&self.params.source_url);

        let cached = self.read_cache_version(runtime);
        let remote = self.head_source_version(&self.client, &msix_url).await?;

        if cached.as_deref() != Some(&remote) {
            self.download_source(&self.client, &msix_url, runtime)
                .await?;
            self.extract_index_db(runtime)?;
            self.write_cache_version(&remote, runtime)?;
        } else if !self.index_path(runtime).exists() {
            self.extract_index_db(runtime)?;
        }

        Ok(())
    }
}

#[async_trait]
impl Source for WinGet {
    fn new(config: &TOMLTable) -> Result<Self, RuntimeError> {
        let p = WinGetParams::from_table(config)?;

        let version_regex = p
            .version_regex
            .as_ref()
            .map(|s| {
                Regex::new(s).map_err(|e| {
                    RuntimeError::SourceError(
                        SourceKind::WinGet,
                        format!("invalid version-regex: {e}"),
                    )
                })
            })
            .transpose()?;

        let timeout = p.timeout;
        Ok(Self {
            cache_dir: Self::hash_source_url(&p.source_url),
            params: p,
            version_regex,
            client: reqwest::Client::builder()
                .timeout(Duration::from_secs(timeout))
                .build()
                .map_err(|e| {
                    RuntimeError::RepoDirError(format!("failed to create HTTP client: {e}"))
                })?,
        })
    }

    async fn check(&self, runtime: &Runtime) -> Result<CheckResult, RuntimeError> {
        if !self.index_path(runtime).exists() {
            return Err(RuntimeError::SourceError(
                SourceKind::WinGet,
                "WinGet cache not found, run cache refresh first".to_string(),
            ));
        }

        let (raw, mut metadata) = self.query_latest_version(runtime)?;
        metadata.insert("winget_id".to_string(), self.params.winget_id.clone());
        metadata.insert("raw_version".to_string(), raw.clone());

        if let Some(ref re) = self.version_regex {
            let version = re
                .captures(&raw)
                .and_then(|caps| caps.name("version"))
                .map(|m| m.as_str().to_string())
                .ok_or_else(|| {
                    RuntimeError::SourceError(
                        SourceKind::WinGet,
                        format!("version-regex did not match raw version '{raw}'"),
                    )
                })?;
            Ok(CheckResult { version, metadata })
        } else {
            Ok(CheckResult {
                version: raw,
                metadata,
            })
        }
    }
}

/// Refresh the WinGet cache for a given source URL globally.
/// Used by the check action to pre-fetch all unique WinGet caches before running concurrent checks.
pub async fn refresh_cache(runtime: &Runtime, source_url: &str) -> Result<(), RuntimeError> {
    let mut params = TOMLTable::new();
    params.insert(
        "winget-id".to_string(),
        toml::Value::String("_".to_string()),
    );
    params.insert(
        "source-url".to_string(),
        toml::Value::String(source_url.to_string()),
    );

    WinGet::new(&params)?.refresh_cache(runtime).await
}
