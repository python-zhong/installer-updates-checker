use std::collections::HashMap;
use std::time::Duration;

use async_trait::async_trait;
use regex::Regex;
use reqwest::header::{ACCEPT, HeaderMap, HeaderName, HeaderValue};
use scraper::{Html, Selector};

use crate::common::RuntimeError;
use crate::params::Param;
use crate::repo::{SourceKind, TOMLTable};
use crate::runtime::Runtime;
use crate::sources::{CheckResult, Source};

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
                "no match".to_string()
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

// ---------------------------------------------------------------------------
// WebPageTag
// ---------------------------------------------------------------------------

/// Typed parameters for WebPageTag.
#[derive(Param, Clone)]
#[param_source(
    "webpage-tag",
    description = "Scrapes the text content of an element matched by a CSS selector from a web page."
)]
pub struct WebPageTagParams {
    /// URL of the webpage to fetch.
    #[param(toml = "url", type = ParamType::String, required)]
    pub url: String,
    /// CSS selector to locate the element containing the version string.
    #[param(toml = "selector", type = ParamType::String, required)]
    pub selector: String,
    /// Regex to extract the version string from the matched element's text or HTML.
    #[param(toml = "version-regex", type = ParamType::String, required)]
    pub version_regex: String,
    /// How to parse the extracted version string.
    #[param(toml = "version-type", type = ParamType::String, choices = ["text", "dotted", "date", "datetime"])]
    pub version_type: Option<String>,
    /// Whether to use the full inner HTML of the matched element instead of its text.
    #[param(toml = "entire-tag", type = ParamType::Bool, default = false)]
    pub entire_tag: bool,
    /// Custom HTTP headers to send with the request.
    #[param(toml = "headers", type = ParamType::Json)]
    pub headers: Option<Vec<(String, String)>>,
    /// Request timeout in seconds.
    #[param(toml = "timeout", parser = crate::sources::parse_timeout, hint_name = "timeout", hint_type = ParamType::Number)]
    pub timeout: u64,
}

/// Source that extracts a version string from a CSS-selector-matched element on a webpage.
pub struct WebPageTag {
    params: WebPageTagParams,
    selector: Selector,
    version_regex: Regex,
    custom_headers: Option<Vec<(String, String)>>,
}

#[async_trait]
impl Source for WebPageTag {
    fn new(config: &TOMLTable) -> Result<Self, RuntimeError> {
        let p = WebPageTagParams::from_table(config)?;

        let selector = Selector::parse(&p.selector).map_err(|e| {
            RuntimeError::SourceError(
                SourceKind::WebPageTag,
                format!("invalid css selector '{}': {e}", p.selector),
            )
        })?;

        let version_regex = Regex::new(&p.version_regex).map_err(|e| {
            RuntimeError::SourceError(
                SourceKind::WebPageTag,
                format!("invalid version-regex: {e}"),
            )
        })?;

        let custom_headers = p.headers.clone();
        Ok(Self {
            params: p,
            selector,
            version_regex,
            custom_headers,
        })
    }

    async fn check(&self, _runtime: &Runtime) -> Result<CheckResult, RuntimeError> {
        let kind = SourceKind::WebPageTag;

        let mut client_builder =
            reqwest::Client::builder().timeout(Duration::from_secs(self.params.timeout));
        client_builder = client_builder.user_agent(crate::sources::BROWSER_UA);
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
        let client = client_builder.build().map_err(|e| {
            RuntimeError::SourceError(kind.clone(), format!("failed to create HTTP client: {e}"))
        })?;
        let mut request = client.get(&self.params.url);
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
                format!(
                    "server returned {} for `{}`",
                    response.status(),
                    self.params.url
                ),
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
                diagnose_selector(&document, &self.params.selector),
            ));
        }

        let mut version = None;
        for element in &candidates {
            let source_text = if self.params.entire_tag {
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

        let mut metadata = HashMap::new();
        metadata.insert("page_url".to_string(), self.params.url.clone());
        if let Some(first_el) = candidates.first() {
            let matched_text: String = first_el.text().collect();
            metadata.insert("matched_text".to_string(), matched_text.clone());
            metadata.insert("matched_html".to_string(), first_el.html());
            metadata.insert("_raw".to_string(), matched_text);
            metadata.insert("_html".to_string(), html_str);
            // Collect all attributes of the first matched element
            for (name, value) in first_el.value().attrs() {
                metadata.insert(name.to_string(), value.to_string());
            }
        }
        Ok(CheckResult { version, metadata })
    }
}

// ---------------------------------------------------------------------------
// WebPageText
// ---------------------------------------------------------------------------

/// Typed parameters for WebPageText.
#[derive(Param, Clone)]
#[param_source(
    "webpage-text",
    description = "Fetches the full text content of a web page and searches for a version pattern using regex."
)]
pub struct WebPageTextParams {
    /// URL of the webpage to fetch.
    #[param(toml = "url", type = ParamType::String, required)]
    pub url: String,
    /// Regex to extract the version string from the full page text content.
    #[param(toml = "version-regex", type = ParamType::String, required)]
    pub version_regex: String,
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

/// Source that extracts a version string from the full text content of a webpage.
pub struct WebPageText {
    params: WebPageTextParams,
    version_regex: Regex,
    custom_headers: Option<Vec<(String, String)>>,
}

#[async_trait]
impl Source for WebPageText {
    fn new(config: &TOMLTable) -> Result<Self, RuntimeError> {
        let p = WebPageTextParams::from_table(config)?;

        let version_regex = Regex::new(&p.version_regex).map_err(|e| {
            RuntimeError::SourceError(
                SourceKind::WebPageText,
                format!("invalid version-regex: {e}"),
            )
        })?;

        let custom_headers = p.headers.clone();
        Ok(Self {
            params: p,
            version_regex,
            custom_headers,
        })
    }

    async fn check(&self, _runtime: &Runtime) -> Result<CheckResult, RuntimeError> {
        let kind = SourceKind::WebPageText;

        let mut client_builder =
            reqwest::Client::builder().timeout(Duration::from_secs(self.params.timeout));
        client_builder = client_builder.user_agent(crate::sources::BROWSER_UA);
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
        let client = client_builder.build().map_err(|e| {
            RuntimeError::SourceError(kind.clone(), format!("failed to create HTTP client: {e}"))
        })?;
        let mut request = client.get(&self.params.url);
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
                format!(
                    "server returned {} for `{}`",
                    response.status(),
                    self.params.url
                ),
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
                    format!(
                        "version-regex did not match page content at '{}'",
                        self.params.url
                    ),
                )
            })?;

        let mut metadata = HashMap::new();
        metadata.insert("page_url".to_string(), self.params.url.clone());
        metadata.insert("_raw".to_string(), body);
        Ok(CheckResult { version, metadata })
    }
}
