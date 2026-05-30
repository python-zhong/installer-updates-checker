use std::collections::HashMap;

use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use serde::Serialize;

#[derive(Serialize)]
pub struct FetchHtmlResult {
    pub html: String,
    pub http_error: Option<String>,
}

#[derive(Serialize)]
pub struct OpenFileResult {
    pub html: String,
    pub path: String,
}

#[tauri::command]
pub async fn fetch_html(
    url: String,
    custom_headers: Option<HashMap<String, String>>,
    no_browser_ua: Option<bool>,
) -> Result<FetchHtmlResult, String> {
    let default_ua = if no_browser_ua.unwrap_or(false) {
        "instckr/0.0.1"
    } else {
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36"
    };

    let mut headers = HeaderMap::new();
    headers.insert(
        "Accept",
        HeaderValue::from_static("text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8"),
    );
    headers.insert(
        "User-Agent",
        HeaderValue::from_str(default_ua).map_err(|e| format!("Invalid UA: {e}"))?,
    );

    if let Some(ch) = custom_headers {
        for (k, v) in ch {
            let name = HeaderName::from_bytes(k.as_bytes())
                .map_err(|e| format!("Invalid header name '{k}': {e}"))?;
            headers.insert(
                name,
                HeaderValue::from_str(&v)
                    .map_err(|e| format!("Invalid header value for '{k}': {e}"))?,
            );
        }
    }

    let client = reqwest::Client::builder()
        .build()
        .map_err(|e| format!("Failed to create HTTP client: {e}"))?;

    let resp = client
        .get(&url)
        .headers(headers)
        .timeout(std::time::Duration::from_secs(30))
        .send()
        .await
        .map_err(|e| format!("Request failed: {e}"))?;

    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();

    if !status.is_success() {
        Ok(FetchHtmlResult {
            html: body,
            http_error: Some(format!("HTTP {status}")),
        })
    } else {
        Ok(FetchHtmlResult {
            html: body,
            http_error: None,
        })
    }
}

#[tauri::command]
pub async fn open_file_dialog(app: tauri::AppHandle) -> Result<Option<OpenFileResult>, String> {
    use tauri_plugin_dialog::DialogExt;

    let file = app
        .dialog()
        .file()
        .add_filter("HTML", &["html", "htm"])
        .blocking_pick_file();

    match file {
        Some(path) => {
            let path_buf = path.into_path().map_err(|e| e.to_string())?;
            let path_str = path_buf.to_string_lossy().to_string();
            let content = std::fs::read_to_string(&path_buf).map_err(|e| e.to_string())?;
            Ok(Some(OpenFileResult {
                html: content,
                path: path_str,
            }))
        }
        None => Ok(None),
    }
}
