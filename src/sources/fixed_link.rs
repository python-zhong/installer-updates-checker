use async_trait::async_trait;
use chrono::DateTime;
use regex::Regex;
use reqwest::header::{ACCEPT, HeaderMap, HeaderName, HeaderValue};

use crate::common::RuntimeError;
use crate::repo::{SourceKind, TOMLTable};
use crate::runtime::Runtime;
use crate::sources::Source;

fn parse_headers(config: &TOMLTable) -> Option<Vec<(String, String)>> {
    let table = config.get("headers")?.as_table()?;
    let mut headers = Vec::with_capacity(table.len());
    for (key, value) in table {
        let val = match value {
            toml::Value::String(s) => s.clone(),
            other => other.to_string(),
        };
        headers.push((key.clone(), val));
    }
    Some(headers)
}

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

pub struct FixedLink {
    url: String,
    version_in_filename: Option<Regex>,
    version_in_url: Option<Regex>,
    custom_headers: Option<Vec<(String, String)>>,
    no_browser_ua: bool,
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
        let url = config
            .get("url")
            .and_then(|v| v.as_str())
            .map(String::from)
            .ok_or_else(|| {
                RuntimeError::SourceError(
                    SourceKind::FixedLink,
                    "missing required field: url".to_string(),
                )
            })?;

        let version_in_filename = config
            .get("version-in-filename")
            .and_then(|v| v.as_str())
            .map(|s| {
                Regex::new(s).map_err(|e| {
                    RuntimeError::SourceError(
                        SourceKind::FixedLink,
                        format!("invalid version-in-filename: {e}"),
                    )
                })
            })
            .transpose()?;

        let version_in_url = config
            .get("version-in-url")
            .and_then(|v| v.as_str())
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

        let custom_headers = parse_headers(config);

        let no_browser_ua = config
            .get("no-browser-ua")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);

        Ok(Self {
            url,
            version_in_filename,
            version_in_url,
            custom_headers,
            no_browser_ua,
        })
    }

    async fn check(&self, _runtime: &Runtime) -> Result<String, RuntimeError> {
        let kind = SourceKind::FixedLink;

        let mut client_builder =
            reqwest::Client::builder().redirect(reqwest::redirect::Policy::limited(10));
        if !self.no_browser_ua {
            client_builder = client_builder.user_agent(crate::sources::BROWSER_UA);
        } else {
            client_builder = client_builder.user_agent(crate::sources::APP_UA);
        }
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

        let response = client.head(&self.url).send().await.map_err(|e| {
            RuntimeError::TransientError(kind.clone(), format!("HTTP request failed: {e}"))
        })?;

        if !response.status().is_success() {
            return Err(RuntimeError::SourceError(
                kind.clone(),
                format!("server returned {} for {}", response.status(), self.url),
            ));
        }

        let final_url = response.url();

        if let Some(ref regex) = self.version_in_url {
            let url_str = final_url.as_str();
            let version = regex
                .captures(url_str)
                .and_then(|caps| caps.name("version"))
                .map(|m| m.as_str().to_string())
                .ok_or_else(|| {
                    RuntimeError::SourceError(
                        kind,
                        format!("version-in-url did not match url '{url_str}'"),
                    )
                })?;

            Ok(version)
        } else if let Some(ref regex) = self.version_in_filename {
            let cd_header = response
                .headers()
                .get("Content-Disposition")
                .and_then(|v| v.to_str().ok());

            let filename = cd_header
                .and_then(parse_content_disposition_filename)
                .unwrap_or_else(|| extract_filename_from_url(final_url));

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

            Ok(version)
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

            Ok(dt
                .with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M:%S")
                .to_string())
        }
    }
}
