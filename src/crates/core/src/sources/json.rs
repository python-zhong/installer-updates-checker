use std::time::Duration;

use async_trait::async_trait;
use regex::Regex;
use reqwest::header::{ACCEPT, HeaderMap, HeaderName, HeaderValue};
use serde_json::Value;

use crate::common::RuntimeError;
use crate::params::Param;
use crate::repo::{SourceKind, TOMLTable};
use crate::runtime::Runtime;
use crate::sources::Source;

/// Typed parameters for Json.
#[derive(Param, Clone)]
#[param_source(
    "json",
    description = "Fetches JSON from a URL and extracts a value using a dot-separated path."
)]
pub struct JsonParams {
    /// URL of the JSON endpoint to query.
    #[param(toml = "url", type = ParamType::String, required)]
    pub url: String,
    /// Dot-separated JSON path to the field containing the version string.
    #[param(toml = "json-path", type = ParamType::String, required)]
    pub json_path: String,
    /// Regex to extract the version string from the resolved JSON value.
    #[param(toml = "version-regex", type = ParamType::String, required)]
    pub version_regex: String,
    /// How to parse the extracted version string.
    #[param(toml = "version-type", type = ParamType::String, choices = ["text", "dotted", "date", "datetime"])]
    pub version_type: Option<String>,
    /// HTTP method to use for the request.
    #[param(toml = "method", type = ParamType::String, choices = ["GET", "POST"])]
    pub method: Option<String>,
    /// Request body data (used with POST method).
    #[param(toml = "data", type = ParamType::String)]
    pub data: Option<String>,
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

pub struct Json {
    params: JsonParams,
    json_path: Vec<String>,
    version_regex: Regex,
    method: reqwest::Method,
    data: Option<String>,
    custom_headers: Option<Vec<(String, String)>>,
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

fn resolve_json_path<'a>(
    value: &'a Value,
    path: &[String],
    kind: &SourceKind,
) -> Result<&'a Value, RuntimeError> {
    let mut current = value;
    for segment in path {
        match current {
            Value::Object(map) => {
                current = map.get(segment).ok_or_else(|| {
                    RuntimeError::SourceError(kind.clone(), format!("key not found: '{segment}'"))
                })?;
            }
            Value::Array(arr) => {
                let idx = segment.parse::<usize>().map_err(|_| {
                    RuntimeError::SourceError(
                        kind.clone(),
                        format!("cannot index array with non-integer: '{segment}'"),
                    )
                })?;
                current = arr.get(idx).ok_or_else(|| {
                    RuntimeError::SourceError(
                        kind.clone(),
                        format!(
                            "index out of range: '{segment}' (array length {})",
                            arr.len()
                        ),
                    )
                })?;
            }
            other => {
                return Err(RuntimeError::SourceError(
                    kind.clone(),
                    format!("cannot descend into {}", json_type_name(other)),
                ));
            }
        }
    }
    Ok(current)
}

fn json_type_name(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "bool",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

#[async_trait]
impl Source for Json {
    fn new(config: &TOMLTable) -> Result<Self, RuntimeError> {
        let kind = SourceKind::Json;
        let p = JsonParams::from_table(config)?;

        let json_path: Vec<String> = p.json_path.split('.').map(|s| s.to_string()).collect();
        if json_path.is_empty() {
            return Err(RuntimeError::SourceError(
                kind,
                "json-path must not be empty".to_string(),
            ));
        }

        let version_regex = Regex::new(&p.version_regex).map_err(|e| {
            RuntimeError::SourceError(kind.clone(), format!("invalid version-regex: {e}"))
        })?;

        let method = match (p.method.as_deref(), &p.data) {
            (Some(m), _) => {
                let m = m.to_uppercase();
                if m == "GET" && p.data.is_some() {
                    return Err(RuntimeError::SourceError(
                        kind,
                        "data cannot be used with GET method".to_string(),
                    ));
                }
                m.parse::<reqwest::Method>().map_err(|e| {
                    RuntimeError::SourceError(kind, format!("invalid HTTP method '{m}': {e}"))
                })?
            }
            (None, Some(_)) => reqwest::Method::POST,
            (None, None) => reqwest::Method::GET,
        };

        let data = p.data.clone();
        let custom_headers = p.headers.clone();
        Ok(Self {
            params: p,
            json_path,
            version_regex,
            method,
            data,
            custom_headers,
        })
    }

    async fn check(&self, _runtime: &Runtime) -> Result<String, RuntimeError> {
        let kind = SourceKind::Json;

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
            h.insert(ACCEPT, HeaderValue::from_static("application/json"));
            h
        });

        if let Some(ref hdrs) = self.custom_headers {
            let map = build_header_map(hdrs, &kind)?;
            client_builder = client_builder.default_headers(map);
        }

        let client = client_builder.build().map_err(|e| {
            RuntimeError::SourceError(kind.clone(), format!("failed to create HTTP client: {e}"))
        })?;

        let mut req = client.request(self.method.clone(), &self.params.url);
        if let Some(ref data) = self.data {
            req = req.body(data.clone());
        }

        let response = req.send().await.map_err(|e| {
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

        let json: Value = response.json().await.map_err(|e| {
            RuntimeError::TransientError(
                kind.clone(),
                format!("failed to parse JSON response: {e}"),
            )
        })?;

        let extracted = resolve_json_path(&json, &self.json_path, &kind)?;

        let text = match extracted {
            Value::String(s) => s.clone(),
            other => serde_json::to_string(other).map_err(|e| {
                RuntimeError::SourceError(
                    kind.clone(),
                    format!("failed to serialize extracted value: {e}"),
                )
            })?,
        };

        let version = self
            .version_regex
            .captures(&text)
            .and_then(|caps| caps.name("version"))
            .map(|m| m.as_str().to_string())
            .ok_or_else(|| {
                RuntimeError::SourceError(
                    kind,
                    format!("version-regex did not match extracted value '{text}'"),
                )
            })?;

        Ok(version)
    }
}
