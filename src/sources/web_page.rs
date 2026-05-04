use async_trait::async_trait;
use regex::Regex;
use reqwest::header::{ACCEPT, HeaderMap, HeaderName, HeaderValue};
use scraper::{Html, Selector};

use crate::common::RuntimeError;
use crate::repo::{SourceKind, TOMLTable};
use crate::runtime::Runtime;
use crate::sources::Source;

/// When a compound selector (split by ` > `) fails to match, try to identify which
/// sub-part caused the failure by testing cumulative prefixes against the document.
fn diagnose_selector(document: &Html, selector_str: &str) -> String {
    let parts: Vec<&str> = selector_str.split(" > ").collect();
    if parts.len() <= 1 {
        return format!("selector '{}' did not match any element", selector_str);
    }

    let mut acc = String::new();
    let mut lines: Vec<String> = Vec::new();

    for (i, part) in parts.iter().enumerate() {
        if i > 0 {
            acc.push_str(" > ");
        }
        acc.push_str(part);

        let sel = match Selector::parse(&acc) {
            Ok(s) => s,
            Err(_) => {
                lines.push(format!("  part {}  '{}'  — invalid syntax", i + 1, part));
                break;
            }
        };

        let count = document.select(&sel).count();
        lines.push(format!(
            "  part {}  '{}'  — {}",
            i + 1,
            part,
            if count == 0 {
                "no match ✗".to_string()
            } else {
                format!("matched ({})", count)
            }
        ));

        if count == 0 {
            break;
        }
    }

    lines.insert(0, format!("selector '{}'  did not match:", selector_str));
    lines.join("\n")
}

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
    no_browser_ua: bool,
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

        let no_browser_ua = config
            .get("no-browser-ua")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);

        Ok(Self {
            url,
            selector_str,
            selector,
            version_regex,
            custom_headers,
            entire_tag,
            no_browser_ua,
        })
    }

    async fn check(&self, _runtime: &Runtime) -> Result<String, RuntimeError> {
        let kind = SourceKind::WebPageTag;

        let mut client_builder = reqwest::Client::builder();
        if !self.no_browser_ua {
            client_builder = client_builder.user_agent(crate::sources::BROWSER_UA);
        } else {
            client_builder = client_builder.user_agent(crate::sources::APP_UA);
        }
        client_builder = client_builder.default_headers({
            let mut h = HeaderMap::new();
            h.insert(
                ACCEPT,
                HeaderValue::from_static(
                    "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
                ),
            );
            h
        });
        let client = client_builder.build().unwrap();
        let mut request = client.get(&self.url);
        if let Some(ref hdrs) = self.custom_headers {
            let map = build_header_map(hdrs, &kind)?;
            request = request.headers(map);
        }

        let response = request.send().await.map_err(|e| {
            RuntimeError::TransientError(kind.clone(), format!("HTTP request failed: {e}"))
        })?;
        if !response.status().is_success() {
            return Err(RuntimeError::TransientError(
                kind.clone(),
                format!("server returned {} for `{}`", response.status(), self.url),
            ));
        }
        let html_str = response.text().await.map_err(|e| {
            RuntimeError::TransientError(kind.clone(), format!("failed to read response: {e}"))
        })?;

        let document = Html::parse_document(&html_str);

        let candidates: Vec<_> = document.select(&self.selector).collect();
        if candidates.is_empty() {
            return Err(RuntimeError::SourceError(
                kind,
                diagnose_selector(&document, &self.selector_str),
            ));
        }

        let mut version = None;
        for element in &candidates {
            let source_text = if self.entire_tag {
                element.html()
            } else {
                element.text().collect()
            };
            if let Some(v) = self
                .version_regex
                .captures(&source_text)
                .and_then(|caps| caps.name("version"))
            {
                version = Some(v.as_str().to_string());
                break;
            }
        }

        let version = version.ok_or_else(|| {
            RuntimeError::SourceError(
                kind,
                format!(
                    "version-regex did not match any of the {} matched elements",
                    candidates.len()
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
    no_browser_ua: bool,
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

        let no_browser_ua = config
            .get("no-browser-ua")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);

        Ok(Self {
            url,
            version_regex,
            custom_headers,
            no_browser_ua,
        })
    }

    async fn check(&self, _runtime: &Runtime) -> Result<String, RuntimeError> {
        let kind = SourceKind::WebPageText;

        let mut client_builder = reqwest::Client::builder();
        if !self.no_browser_ua {
            client_builder = client_builder.user_agent(crate::sources::BROWSER_UA);
        } else {
            client_builder = client_builder.user_agent(crate::sources::APP_UA);
        }
        client_builder = client_builder.default_headers({
            let mut h = HeaderMap::new();
            h.insert(
                ACCEPT,
                HeaderValue::from_static(
                    "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
                ),
            );
            h
        });
        let client = client_builder.build().unwrap();
        let mut request = client.get(&self.url);
        if let Some(ref hdrs) = self.custom_headers {
            let map = build_header_map(hdrs, &kind)?;
            request = request.headers(map);
        }

        let response = request.send().await.map_err(|e| {
            RuntimeError::TransientError(kind.clone(), format!("HTTP request failed: {e}"))
        })?;
        if !response.status().is_success() {
            return Err(RuntimeError::TransientError(
                kind.clone(),
                format!("server returned {} for `{}`", response.status(), self.url),
            ));
        }
        let body = response.text().await.map_err(|e| {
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
