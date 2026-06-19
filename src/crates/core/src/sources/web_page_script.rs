use std::time::Duration;

use async_trait::async_trait;
use regex::Regex;
use reqwest::header::{ACCEPT, HeaderMap, HeaderName, HeaderValue};
use scraper::{Html, Selector};

use crate::common::RuntimeError;
use crate::params::Param;
use crate::repo::{SourceKind, TOMLTable};
use crate::runtime::Runtime;
use crate::sources::Source;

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

/// Resolve a potentially-relative script `src` against a base page URL.
fn resolve_script_url(src: &str, base_url: &url::Url) -> Result<String, RuntimeError> {
    // Absolute URL
    if src.starts_with("http://") || src.starts_with("https://") {
        return Ok(src.to_string());
    }
    // Protocol-relative URL — prepend the page's scheme
    if src.starts_with("//") {
        return Ok(format!("{}:{}", base_url.scheme(), src));
    }
    // Relative URL (root-relative or path-relative) — use url::Url::join
    base_url.join(src).map(|u| u.to_string()).map_err(|e| {
        RuntimeError::SourceError(
            SourceKind::WebPageScript,
            format!(
                "failed to resolve script URL '{src}' against '{}': {e}",
                base_url
            ),
        )
    })
}

/// Typed parameters for WebPageScript.
#[derive(Param, Clone)]
#[param_source(
    "webpage-script",
    description = "Fetches a web page, discovers external script tags, and extracts the version from combined JS content."
)]
pub struct WebPageScriptParams {
    /// URL of the webpage to fetch.
    #[param(toml = "url", type = ParamType::String, required)]
    pub url: String,
    /// Optional regex to filter which script src attributes to follow.
    /// If omitted, all external scripts on the page are fetched.
    #[param(toml = "script-src-regex", type = ParamType::String)]
    pub script_src_regex: Option<String>,
    /// Regex to extract the version from the combined script content.
    #[param(toml = "version-regex", type = ParamType::String, required)]
    pub version_regex: String,
    /// How to parse the extracted version string.
    #[param(toml = "version-type", type = ParamType::String, choices = ["text", "dotted", "date", "datetime"])]
    pub version_type: Option<String>,
    /// Custom HTTP headers to send with the request.
    #[param(toml = "headers", type = ParamType::Json)]
    pub headers: Option<Vec<(String, String)>>,
    /// Disable the browser-style User-Agent header.
    #[param(toml = "no-browser-ua", type = ParamType::Bool, default = false)]
    pub no_browser_ua: bool,
    /// Request timeout in seconds.
    #[param(toml = "timeout", parser = crate::sources::parse_timeout, hint_name = "timeout", hint_type = ParamType::Number)]
    pub timeout: u64,
}

/// Source that fetches a web page, discovers external `<script src="...">`
/// tags, fetches their content, and extracts a version string via regex.
pub struct WebPageScript {
    params: WebPageScriptParams,
    script_src_regex: Option<Regex>,
    version_regex: Regex,
    custom_headers: Option<Vec<(String, String)>>,
}

#[async_trait]
impl Source for WebPageScript {
    fn new(config: &TOMLTable) -> Result<Self, RuntimeError> {
        let p = WebPageScriptParams::from_table(config)?;

        let script_src_regex = p
            .script_src_regex
            .as_ref()
            .map(|s| {
                Regex::new(s).map_err(|e| {
                    RuntimeError::SourceError(
                        SourceKind::WebPageScript,
                        format!("invalid script-src-regex: {e}"),
                    )
                })
            })
            .transpose()?;

        let version_regex = Regex::new(&p.version_regex).map_err(|e| {
            RuntimeError::SourceError(
                SourceKind::WebPageScript,
                format!("invalid version-regex: {e}"),
            )
        })?;

        let custom_headers = p.headers.clone();
        Ok(Self {
            params: p,
            script_src_regex,
            version_regex,
            custom_headers,
        })
    }

    async fn check(&self, _runtime: &Runtime) -> Result<String, RuntimeError> {
        let kind = SourceKind::WebPageScript;

        // ── 1. Build HTTP client ────────────────────────────────────────────
        let mut client_builder = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::limited(10))
            .timeout(Duration::from_secs(self.params.timeout));
        if !self.params.no_browser_ua {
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

        if let Some(ref hdrs) = self.custom_headers {
            let map = build_header_map(hdrs, &kind)?;
            client_builder = client_builder.default_headers(map);
        }

        let client = client_builder.build().map_err(|e| {
            RuntimeError::SourceError(kind.clone(), format!("failed to create HTTP client: {e}"))
        })?;

        // ── 2. Fetch the HTML page ──────────────────────────────────────────
        let page_url = url::Url::parse(&self.params.url).map_err(|e| {
            RuntimeError::SourceError(
                kind.clone(),
                format!("invalid URL '{}': {e}", self.params.url),
            )
        })?;

        let response = client.get(page_url.as_str()).send().await.map_err(|e| {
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

        // ── 3. Parse HTML and find script[src] elements ─────────────────────
        // Collect script URLs in an inner scope so the non-Send ElementRef borrows
        // (from `document`) are dropped before the concurrent `.await` calls below.
        let script_urls: Vec<String> = {
            let document = Html::parse_document(&html_str);
            let script_selector =
                Selector::parse("script[src]").expect("script[src] is a valid CSS selector");
            let script_elements: Vec<_> = document.select(&script_selector).collect();

            if script_elements.is_empty() {
                return Err(RuntimeError::SourceError(
                    kind,
                    format!(
                        "no <script src=\"...\"> elements found at '{}'",
                        self.params.url
                    ),
                ));
            }

            let mut urls = Vec::new();
            for element in &script_elements {
                if let Some(src) = element.value().attr("src") {
                    let src = src.trim();
                    if src.is_empty() {
                        continue;
                    }
                    // Apply optional filter regex
                    if let Some(ref regex) = self.script_src_regex
                        && !regex.is_match(src)
                    {
                        continue;
                    }
                    let resolved = resolve_script_url(src, &page_url)?;
                    urls.push(resolved);
                }
            }
            urls
        };

        if script_urls.is_empty() {
            return Err(RuntimeError::SourceError(
                kind,
                format!(
                    "no <script src=\"...\"> elements matched{} at '{}'",
                    if self.script_src_regex.is_some() {
                        " the script-src-regex filter"
                    } else {
                        ""
                    },
                    self.params.url
                ),
            ));
        }

        // ── 5. Fetch all matched scripts concurrently ───────────────────────
        let mut handles = Vec::with_capacity(script_urls.len());
        for url in &script_urls {
            let client = client.clone();
            let url = url.clone();
            handles.push(tokio::spawn(async move { client.get(&url).send().await }));
        }

        let mut js_contents: Vec<String> = Vec::with_capacity(script_urls.len());
        for (i, handle) in handles.into_iter().enumerate() {
            let result = handle.await.map_err(|e| {
                RuntimeError::TaskPanicked(format!("script fetch task panicked: {e}"))
            })?;
            let response = result.map_err(|e| {
                RuntimeError::TransientError(
                    kind.clone(),
                    format!("failed to fetch script '{}': {e}", script_urls[i]),
                )
            })?;
            if !response.status().is_success() {
                // Skip non-200 responses rather than failing entirely
                continue;
            }
            let text = response.text().await.map_err(|e| {
                RuntimeError::TransientError(
                    kind.clone(),
                    format!(
                        "failed to read script content from '{}': {e}",
                        script_urls[i]
                    ),
                )
            })?;
            if !text.is_empty() {
                js_contents.push(text);
            }
        }

        if js_contents.is_empty() {
            return Err(RuntimeError::SourceError(
                kind,
                "all fetched scripts returned empty content".to_string(),
            ));
        }

        // ── 6. Combine and search for version ───────────────────────────────
        let combined = js_contents.join("\n");

        let version = self
            .version_regex
            .captures(&combined)
            .and_then(|caps| caps.name("version"))
            .map(|m| m.as_str().to_string())
            .ok_or_else(|| {
                RuntimeError::SourceError(
                    kind,
                    format!(
                        "version-regex did not match script content (fetched {} scripts from '{}')",
                        script_urls.len(),
                        self.params.url
                    ),
                )
            })?;

        Ok(version)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use url::Url;

    #[test]
    fn test_resolve_absolute_url() {
        let base = Url::parse("https://example.com/page").unwrap();
        let result = resolve_script_url("https://cdn.example.com/js/app.js", &base).unwrap();
        assert_eq!(result, "https://cdn.example.com/js/app.js");
    }

    #[test]
    fn test_resolve_protocol_relative_url() {
        let base = Url::parse("https://example.com/page").unwrap();
        let result = resolve_script_url("//cdn.example.com/js/app.js", &base).unwrap();
        assert_eq!(result, "https://cdn.example.com/js/app.js");

        let base_http = Url::parse("http://example.com/page").unwrap();
        let result = resolve_script_url("//cdn.example.com/js/app.js", &base_http).unwrap();
        assert_eq!(result, "http://cdn.example.com/js/app.js");
    }

    #[test]
    fn test_resolve_root_relative_url() {
        let base = Url::parse("https://example.com/page").unwrap();
        let result = resolve_script_url("/js/app.js", &base).unwrap();
        assert_eq!(result, "https://example.com/js/app.js");
    }

    #[test]
    fn test_resolve_relative_url() {
        let base = Url::parse("https://example.com/app/page").unwrap();
        let result = resolve_script_url("js/app.js", &base).unwrap();
        assert_eq!(result, "https://example.com/app/js/app.js");

        let base_no_path = Url::parse("https://example.com/").unwrap();
        let result = resolve_script_url("js/app.js", &base_no_path).unwrap();
        assert_eq!(result, "https://example.com/js/app.js");
    }

    #[test]
    fn test_script_src_regex_filter() {
        let regex = Regex::new("chunk|version").unwrap();
        assert!(regex.is_match("/js/version.abc123.js"));
        assert!(regex.is_match("/js/chunk.def456.js"));
        assert!(!regex.is_match("/js/vendor.xyz789.js"));
        assert!(!regex.is_match("https://cdn.example.com/lib.js"));
    }

    #[test]
    fn test_version_regex_in_js_content() {
        let regex = Regex::new(r#"version\s*[=:]\s*"(?P<version>[\d.]+)""#).unwrap();
        let js = r#"
            var APP = {
                name: "MyApp",
                version: "2.5.1"
            };
        "#;
        let caps = regex.captures(js).unwrap();
        assert_eq!(caps.name("version").unwrap().as_str(), "2.5.1");
    }

    #[test]
    fn test_version_regex_across_multiple_scripts() {
        let regex = Regex::new(r#"myAppVersion\s*=\s*"(?P<version>[\d.]+)""#).unwrap();
        let combined = [
            r#"var vendor = { name: "dep" };"#,
            r#"var myAppVersion = "1.2.3";"#,
            r#"var init = function() {};"#,
        ]
        .join("\n");
        let caps = regex.captures(&combined).unwrap();
        assert_eq!(caps.name("version").unwrap().as_str(), "1.2.3");
    }
}
