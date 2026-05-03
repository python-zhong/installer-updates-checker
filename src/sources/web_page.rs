use async_trait::async_trait;
use regex::Regex;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use scraper::{Html, Selector};

use crate::common::RuntimeError;
use crate::repo::{SourceKind, TOMLTable};
use crate::runtime::Runtime;
use crate::sources::Source;

/// Parse the `headers` table from a source configuration into a vector of (name, value) pairs.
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

/// Build a `HeaderMap` from a list of custom header name-value pairs.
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

/// Source that extracts a version string from a CSS-selector-matched element on a webpage.
pub struct WebPageTag {
    url: String,
    selector_str: String,
    selector: Selector,
    version_regex: Regex,
    custom_headers: Option<Vec<(String, String)>>,
    entire_tag: bool,
}

#[async_trait]
impl Source for WebPageTag {
    fn new(config: &TOMLTable) -> Result<Self, RuntimeError> {
        let get_str = |key: &str| -> Result<String, RuntimeError> {
            config
                .get(key)
                .and_then(|v| v.as_str())
                .map(String::from)
                .ok_or_else(|| {
                    RuntimeError::SourceError(
                        SourceKind::WebPageTag,
                        format!("missing required field: {key}"),
                    )
                })
        };

        let url = get_str("url")?;
        let selector_str = get_str("selector")?;

        let selector = Selector::parse(&selector_str).map_err(|e| {
            RuntimeError::SourceError(
                SourceKind::WebPageTag,
                format!("invalid css selector '{selector_str}': {e}"),
            )
        })?;

        let version_regex_str = get_str("version-regex")?;
        let version_regex = Regex::new(&version_regex_str).map_err(|e| {
            RuntimeError::SourceError(
                SourceKind::WebPageTag,
                format!("invalid version-regex: {e}"),
            )
        })?;

        let custom_headers = parse_headers(config);

        let entire_tag = config
            .get("entire-tag")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);

        Ok(Self {
            url,
            selector_str,
            selector,
            version_regex,
            custom_headers,
            entire_tag,
        })
    }

    async fn check(&self, _runtime: &Runtime) -> Result<String, RuntimeError> {
        let kind = SourceKind::WebPageTag;

        let mut request = reqwest::Client::new().get(&self.url);
        if let Some(ref hdrs) = self.custom_headers {
            let map = build_header_map(hdrs, &kind)?;
            request = request.headers(map);
        }

        let html_str = request
            .send()
            .await
            .map_err(|e| {
                RuntimeError::TransientError(kind.clone(), format!("HTTP request failed: {e}"))
            })?
            .text()
            .await
            .map_err(|e| {
                RuntimeError::TransientError(kind.clone(), format!("failed to read response: {e}"))
            })?;

        let document = Html::parse_document(&html_str);

        let element = document.select(&self.selector).next().ok_or_else(|| {
            RuntimeError::SourceError(
                kind.clone(),
                format!("selector '{}' did not match any element", self.selector_str),
            )
        })?;

        let source_text = if self.entire_tag {
            element.html()
        } else {
            element.text().collect()
        };

        let version = self
            .version_regex
            .captures(&source_text)
            .and_then(|caps| caps.name("version"))
            .map(|m| m.as_str().to_string())
            .ok_or_else(|| {
                RuntimeError::SourceError(
                    kind,
                    format!(
                        "version-regex did not match {}",
                        if self.entire_tag {
                            "element html"
                        } else {
                            "inner text"
                        }
                    ),
                )
            })?;

        Ok(version)
    }
}

/// Source that extracts a version string from the full text content of a webpage.
pub struct WebPageText {
    url: String,
    version_regex: Regex,
    custom_headers: Option<Vec<(String, String)>>,
}

#[async_trait]
impl Source for WebPageText {
    fn new(config: &TOMLTable) -> Result<Self, RuntimeError> {
        let get_str = |key: &str| -> Result<String, RuntimeError> {
            config
                .get(key)
                .and_then(|v| v.as_str())
                .map(String::from)
                .ok_or_else(|| {
                    RuntimeError::SourceError(
                        SourceKind::WebPageText,
                        format!("missing required field: {key}"),
                    )
                })
        };

        let url = get_str("url")?;

        let version_regex_str = get_str("version-regex")?;
        let version_regex = Regex::new(&version_regex_str).map_err(|e| {
            RuntimeError::SourceError(
                SourceKind::WebPageText,
                format!("invalid version-regex: {e}"),
            )
        })?;

        let custom_headers = parse_headers(config);

        Ok(Self {
            url,
            version_regex,
            custom_headers,
        })
    }

    async fn check(&self, _runtime: &Runtime) -> Result<String, RuntimeError> {
        let kind = SourceKind::WebPageText;

        let mut request = reqwest::Client::new().get(&self.url);
        if let Some(ref hdrs) = self.custom_headers {
            let map = build_header_map(hdrs, &kind)?;
            request = request.headers(map);
        }

        let body = request
            .send()
            .await
            .map_err(|e| {
                RuntimeError::TransientError(kind.clone(), format!("HTTP request failed: {e}"))
            })?
            .text()
            .await
            .map_err(|e| {
                RuntimeError::TransientError(kind.clone(), format!("failed to read response: {e}"))
            })?;

        let version = self
            .version_regex
            .captures(&body)
            .and_then(|caps| caps.name("version"))
            .map(|m| m.as_str().to_string())
            .ok_or_else(|| {
                RuntimeError::SourceError(
                    kind,
                    format!("version-regex did not match page content at '{}'", self.url),
                )
            })?;

        Ok(version)
    }
}
