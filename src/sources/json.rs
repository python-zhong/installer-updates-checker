use async_trait::async_trait;
use regex::Regex;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue, ACCEPT};
use serde_json::Value;

use crate::common::RuntimeError;
use crate::repo::{SourceKind, TOMLTable};
use crate::runtime::Runtime;
use crate::sources::Source;

pub struct Json {
    url: String,
    json_path: Vec<String>,
    version_regex: Regex,
    method: reqwest::Method,
    data: Option<String>,
    custom_headers: Option<Vec<(String, String)>>,
    no_browser_ua: bool,
}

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
                    RuntimeError::SourceError(
                        kind.clone(),
                        format!("key not found: '{segment}'"),
                    )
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

        let url = config
            .get("url")
            .and_then(|v| v.as_str())
            .map(String::from)
            .ok_or_else(|| {
                RuntimeError::SourceError(kind.clone(), "missing required field: url".to_string())
            })?;

        let json_path_str = config
            .get("json-path")
            .and_then(|v| v.as_str())
            .map(String::from)
            .ok_or_else(|| {
                RuntimeError::SourceError(
                    kind.clone(),
                    "missing required field: json-path".to_string(),
                )
            })?;

        let json_path: Vec<String> = json_path_str.split('.').map(|s| s.to_string()).collect();

        if json_path.is_empty() {
            return Err(RuntimeError::SourceError(
                kind,
                "json-path must not be empty".to_string(),
            ));
        }

        let version_regex_str = config
            .get("version-regex")
            .and_then(|v| v.as_str())
            .map(String::from)
            .ok_or_else(|| {
                RuntimeError::SourceError(
                    kind.clone(),
                    "missing required field: version-regex".to_string(),
                )
            })?;

        let version_regex = Regex::new(&version_regex_str).map_err(|e| {
            RuntimeError::SourceError(kind.clone(), format!("invalid version-regex: {e}"))
        })?;

        let explicit_method = config.get("method").and_then(|v| v.as_str());
        let data = config
            .get("data")
            .and_then(|v| v.as_str())
            .map(String::from);

        let method = match (explicit_method, &data) {
            (Some(m), _) => {
                let m = m.to_uppercase();
                if m == "GET" && data.is_some() {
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

        let custom_headers = parse_headers(config);

        let no_browser_ua = config
            .get("no-browser-ua")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);

        Ok(Self {
            url,
            json_path,
            version_regex,
            method,
            data,
            custom_headers,
            no_browser_ua,
        })
    }

    async fn check(&self, _runtime: &Runtime) -> Result<String, RuntimeError> {
        let kind = SourceKind::Json;

        let mut client_builder =
            reqwest::Client::builder().redirect(reqwest::redirect::Policy::limited(10));
        if !self.no_browser_ua {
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

        let mut req = client.request(self.method.clone(), &self.url);
        if let Some(ref data) = self.data {
            req = req.body(data.clone());
        }

        let response = req.send().await.map_err(|e| {
            RuntimeError::TransientError(kind.clone(), format!("HTTP request failed: {e}"))
        })?;

        if !response.status().is_success() {
            return Err(RuntimeError::TransientError(
                kind.clone(),
                format!("server returned {} for `{}`", response.status(), self.url),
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
