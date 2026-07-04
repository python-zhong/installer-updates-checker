use std::collections::HashMap;
use std::time::Duration;

use async_trait::async_trait;
use chrono::DateTime;
use regex::Regex;
use reqwest::header::{ACCEPT, HeaderMap, HeaderName, HeaderValue};

use crate::common::RuntimeError;
use crate::params::Param;
use crate::repo::{SourceKind, TOMLTable};
use crate::runtime::Runtime;
use crate::sources::{CheckResult, Source};

fn build_header_map(
    custom: &[(String, String)],
    kind: &SourceKind,
) -> Result<HeaderMap, RuntimeError> {
    let mut map = HeaderMap::new();
    for (name, value) in custom {
        let n = HeaderName::from_bytes(name.as_bytes()).map_err(|e| {
            RuntimeError::SourceError(kind.clone(), format!("invalid header name '{name}': {e}"))
        })?;
        let v = HeaderValue::from_str(value).map_err(|e| {
            RuntimeError::SourceError(
                kind.clone(),
                format!("invalid header value for '{name}': {e}"),
            )
        })?;
        map.insert(n, v);
    }
    Ok(map)
}

/// Typed parameters for FixedLink.
#[derive(Param, Clone)]
#[param_source(
    "fixed-link",
    description = "Sends a HEAD request to a fixed URL and determines the version by URL, filename, or timestamp strategy."
)]
pub struct FixedLinkParams {
    /// URL of the fixed download link.
    #[param(toml = "url", type = ParamType::String, required)]
    pub url: String,
    /// Regex to extract the version from the filename returned by the server.
    #[param(toml = "version-in-filename", type = ParamType::String)]
    pub version_in_filename: Option<String>,
    /// Regex to extract the version from the final (redirected) download URL.
    #[param(toml = "version-in-url", type = ParamType::String)]
    pub version_in_url: Option<String>,
    /// How to parse the extracted version string.
    #[param(toml = "version-type", type = ParamType::String, choices = ["text", "dotted", "date", "datetime"])]
    pub version_type: Option<String>,
    /// Custom HTTP headers to send with the request.
    #[param(toml = "headers", type = ParamType::Json)]
    pub headers: Option<Vec<(String, String)>>,
    /// Request timeout in seconds.
    #[param(toml = "timeout", parser = crate::sources::parse_timeout, hint_name = "timeout", hint_type = ParamType::Number)]
    pub timeout: u64,
}

pub struct FixedLink {
    params: FixedLinkParams,
    version_in_filename: Option<Regex>,
    version_in_url: Option<Regex>,
    custom_headers: Option<Vec<(String, String)>>,
}

fn extract_filename_from_url(url: &url::Url) -> String {
    url.path_segments()
        .and_then(|mut segments| segments.next_back())
        .filter(|s| !s.is_empty())
        .unwrap_or("unknown")
        .to_string()
}

fn parse_content_disposition_filename(cd: &str) -> Option<String> {
    // Iterate over individual parameters (split by ';') so we don't accidentally
    // match a substring of another parameter name (e.g. "x-filename=").
    let mut filename_value: Option<String> = None;
    let mut filename_ext_value: Option<String> = None;

    for param in cd.split(';') {
        let param = param.trim();

        // RFC 5987 encoded: filename*=charset'lang'value
        if let Some(rest) = param.strip_prefix("filename*=") {
            let rest = rest.trim();
            let mut parts = rest.splitn(3, '\'');
            let _charset = parts.next();
            let _lang = parts.next();
            if let Some(name) = parts.next() {
                let name = name.split(';').next().unwrap_or(name).trim();
                if !name.is_empty() {
                    filename_ext_value = Some(name.to_string());
                }
            }
        }
        // Standard parameter: filename="value" or filename=value
        else if let Some(rest) = param.strip_prefix("filename=") {
            let rest = rest.trim();
            if let Some(quoted) = rest.strip_prefix('"') {
                let end = quoted.find('"').unwrap_or(quoted.len());
                let name = quoted[..end].trim();
                if !name.is_empty() {
                    filename_value = Some(name.to_string());
                }
            } else {
                let end = rest
                    .find(|c: char| c == ';' || c.is_whitespace())
                    .unwrap_or(rest.len());
                let name = rest[..end].trim();
                if !name.is_empty() {
                    filename_value = Some(name.to_string());
                }
            }
        }
    }

    // filename*= takes priority over filename= per RFC 6266
    filename_ext_value.or(filename_value)
}

#[async_trait]
impl Source for FixedLink {
    fn new(config: &TOMLTable) -> Result<Self, RuntimeError> {
        let p = FixedLinkParams::from_table(config)?;

        let version_in_filename = p
            .version_in_filename
            .as_ref()
            .map(|s| {
                Regex::new(s).map_err(|e| {
                    RuntimeError::SourceError(
                        SourceKind::FixedLink,
                        format!("invalid version-in-filename: {e}"),
                    )
                })
            })
            .transpose()?;

        let version_in_url = p
            .version_in_url
            .as_ref()
            .map(|s| {
                Regex::new(s).map_err(|e| {
                    RuntimeError::SourceError(
                        SourceKind::FixedLink,
                        format!("invalid version-in-url: {e}"),
                    )
                })
            })
            .transpose()?;

        if version_in_filename.is_some() && version_in_url.is_some() {
            return Err(RuntimeError::SourceError(
                SourceKind::FixedLink,
                "\"version-in-filename\" and \"version-in-url\" are mutually exclusive".to_string(),
            ));
        }

        let custom_headers = p.headers.clone();
        Ok(Self {
            params: p,
            version_in_filename,
            version_in_url,
            custom_headers,
        })
    }

    async fn check(&self, _runtime: &Runtime) -> Result<CheckResult, RuntimeError> {
        let kind = SourceKind::FixedLink;

        let mut client_builder = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::limited(10))
            .timeout(Duration::from_secs(self.params.timeout));
        client_builder = client_builder.user_agent(crate::sources::BROWSER_UA);
        client_builder = client_builder.default_headers({
            let mut h = HeaderMap::new();
            h.insert(ACCEPT, HeaderValue::from_static("*/*"));
            h
        });

        if let Some(ref hdrs) = self.custom_headers {
            let map = build_header_map(hdrs, &kind)?;
            client_builder = client_builder.default_headers(map);
        }

        let client = client_builder.build().map_err(|e| {
            RuntimeError::SourceError(kind.clone(), format!("failed to create HTTP client: {e}"))
        })?;

        let response = client.head(&self.params.url).send().await.map_err(|e| {
            RuntimeError::TransientError(kind.clone(), format!("HTTP request failed: {e}"))
        })?;

        if !response.status().is_success() {
            return Err(RuntimeError::SourceError(
                kind.clone(),
                format!(
                    "server returned {} for {}",
                    response.status(),
                    self.params.url
                ),
            ));
        }

        let final_url = response.url();

        let final_url_str = final_url.as_str().to_string();
        let filename = response
            .headers()
            .get("Content-Disposition")
            .and_then(|v| v.to_str().ok())
            .and_then(parse_content_disposition_filename)
            .unwrap_or_else(|| extract_filename_from_url(final_url));
        let content_type = response
            .headers()
            .get("Content-Type")
            .and_then(|v| v.to_str().ok())
            .map(|s| s.to_string());
        let last_modified = response
            .headers()
            .get("Last-Modified")
            .and_then(|v| v.to_str().ok())
            .map(|s| s.to_string());
        let etag = response
            .headers()
            .get("ETag")
            .and_then(|v| v.to_str().ok())
            .map(|s| s.to_string());
        let content_length = response
            .headers()
            .get("Content-Length")
            .and_then(|v| v.to_str().ok())
            .map(|s| s.to_string());

        if let Some(ref regex) = self.version_in_url {
            let version = regex
                .captures(&final_url_str)
                .and_then(|caps| caps.name("version"))
                .map(|m| m.as_str().to_string())
                .ok_or_else(|| {
                    RuntimeError::SourceError(
                        kind,
                        format!("version-in-url did not match url '{final_url_str}'"),
                    )
                })?;

            let url_prefix = final_url_str
                .rfind('/')
                .map(|pos| final_url_str[..pos].to_string());
            let mut metadata = HashMap::new();
            metadata.insert("final_url".to_string(), final_url_str);
            metadata.insert("filename".to_string(), filename);
            if let Some(ref ct) = content_type {
                metadata.insert("content_type".to_string(), ct.clone());
            }
            if let Some(ref lm) = last_modified {
                metadata.insert("last_modified".to_string(), lm.clone());
            }
            if let Some(ref e) = etag {
                metadata.insert("etag".to_string(), e.clone());
            }
            if let Some(ref cl) = content_length {
                metadata.insert("content_length".to_string(), cl.clone());
            }
            if let Some(p) = url_prefix {
                metadata.insert("url_prefix".to_string(), p);
            }
            Ok(CheckResult { version, metadata })
        } else if let Some(ref regex) = self.version_in_filename {
            let version = regex
                .captures(&filename)
                .and_then(|caps| caps.name("version"))
                .map(|m| m.as_str().to_string())
                .ok_or_else(|| {
                    RuntimeError::SourceError(
                        kind,
                        format!("version-in-filename did not match filename '{filename}'"),
                    )
                })?;

            let url_prefix = final_url_str
                .rfind('/')
                .map(|pos| final_url_str[..pos].to_string());
            let mut metadata = HashMap::new();
            metadata.insert("final_url".to_string(), final_url_str);
            metadata.insert("filename".to_string(), filename);
            if let Some(ref ct) = content_type {
                metadata.insert("content_type".to_string(), ct.clone());
            }
            if let Some(ref lm) = last_modified {
                metadata.insert("last_modified".to_string(), lm.clone());
            }
            if let Some(ref e) = etag {
                metadata.insert("etag".to_string(), e.clone());
            }
            if let Some(ref cl) = content_length {
                metadata.insert("content_length".to_string(), cl.clone());
            }
            if let Some(p) = url_prefix {
                metadata.insert("url_prefix".to_string(), p);
            }
            Ok(CheckResult { version, metadata })
        } else {
            let date_str = response
                .headers()
                .get("Last-Modified")
                .or_else(|| response.headers().get("Date"))
                .and_then(|v| v.to_str().ok())
                .ok_or_else(|| {
                    RuntimeError::SourceError(
                        kind.clone(),
                        "neither Last-Modified nor Date header found".to_string(),
                    )
                })?;

            let dt = DateTime::parse_from_rfc2822(date_str).map_err(|e| {
                RuntimeError::SourceError(kind, format!("failed to parse date '{date_str}': {e}"))
            })?;

            let version = dt
                .with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M:%S")
                .to_string();

            let url_prefix = final_url_str
                .rfind('/')
                .map(|pos| final_url_str[..pos].to_string());
            let mut metadata = HashMap::new();
            metadata.insert("final_url".to_string(), final_url_str);
            metadata.insert("filename".to_string(), filename);
            if let Some(ref ct) = content_type {
                metadata.insert("content_type".to_string(), ct.clone());
            }
            if let Some(ref lm) = last_modified {
                metadata.insert("last_modified".to_string(), lm.clone());
            }
            if let Some(ref e) = etag {
                metadata.insert("etag".to_string(), e.clone());
            }
            if let Some(ref cl) = content_length {
                metadata.insert("content_length".to_string(), cl.clone());
            }
            if let Some(p) = url_prefix {
                metadata.insert("url_prefix".to_string(), p);
            }
            Ok(CheckResult { version, metadata })
        }
    }
}
