use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use instckr_core::check::{self, CheckEvent, CheckFilters, CheckItem, CheckOptions, CheckSummary};
use serde::Serialize;
use tauri::{Emitter, State};

use crate::AppState;

#[derive(Serialize)]
pub struct CheckResultDto {
    pub success: u32,
    pub failed: u32,
    pub results: Vec<SingleCheckResultDto>,
}

#[derive(Serialize)]
pub struct SingleCheckResultDto {
    pub sw_id: String,
    pub sw_name: String,
    pub channel_name: String,
    pub source_kind: String,
    pub version: Option<String>,
    pub error: Option<String>,
}

impl From<CheckSummary> for CheckResultDto {
    fn from(summary: CheckSummary) -> Self {
        Self {
            success: summary.success,
            failed: summary.failed,
            results: summary
                .results
                .into_iter()
                .map(|result| SingleCheckResultDto {
                    sw_id: result.item.sw_id,
                    sw_name: result.item.sw_name,
                    channel_name: result.item.channel_name,
                    source_kind: result.item.source_kind.to_string(),
                    version: result.version,
                    error: result.error,
                })
                .collect(),
        }
    }
}

/// The payload the frontend's `check-progress` listener understands.
///
/// `status` is one of `begin`, `winget`, `checking`, `retrying`, `success`,
/// `failed`; the extra fields are `null` when they do not apply.
fn progress_payload(
    total: u32,
    item: Option<&CheckItem>,
    status: &str,
    version: Option<String>,
    error: Option<String>,
) -> serde_json::Value {
    serde_json::json!({
        "total": total,
        "sw_id": item.map(|item| item.sw_id.clone()).unwrap_or_default(),
        "sw_name": item.map(|item| item.sw_name.clone()).unwrap_or_default(),
        "channel_name": item.map(|item| item.channel_name.clone()).unwrap_or_default(),
        "source_kind": item.map(|item| item.source_kind.to_string()).unwrap_or_default(),
        "status": status,
        "version": version,
        "error": error,
    })
}

/// Translate one core event into one or more frontend payloads.
///
/// Kept as a pure function so the mapping can be read (and tested) without a
/// Tauri handle.
fn payloads_for(event: &CheckEvent, total: u32) -> Vec<serde_json::Value> {
    match event {
        CheckEvent::WingetFetching { .. } => vec![progress_payload(0, None, "winget", None, None)],
        CheckEvent::Begin { total } => {
            vec![progress_payload(*total, None, "begin", None, None)]
        }
        CheckEvent::Started { item, attempt } => vec![progress_payload(
            total,
            Some(item),
            if *attempt == 0 {
                "checking"
            } else {
                "retrying"
            },
            None,
            None,
        )],
        CheckEvent::Succeeded {
            item,
            version,
            warnings,
        } => {
            let mut payloads = vec![progress_payload(
                total,
                Some(item),
                "success",
                Some(version.clone()),
                None,
            )];
            for warning in warnings {
                payloads.push(progress_payload(
                    total,
                    Some(item),
                    "warning",
                    None,
                    Some(warning.clone()),
                ));
            }
            payloads
        }
        CheckEvent::VersionRejected { item, error } => vec![progress_payload(
            total,
            Some(item),
            "failed",
            None,
            Some(error.clone()),
        )],
        CheckEvent::Failed {
            item,
            error,
            retries_left,
            ..
        } => vec![progress_payload(
            total,
            Some(item),
            if *retries_left > 0 {
                "retrying"
            } else {
                "failed"
            },
            None,
            Some(error.clone()),
        )],
        // Cancellation is surfaced through the returned summary; the frontend
        // already tracks its own "stopped" state.
        CheckEvent::Cancelled => Vec::new(),
    }
}

fn spawn_progress_forwarder(
    app_handle: &tauri::AppHandle,
) -> (
    tokio::sync::mpsc::UnboundedSender<CheckEvent>,
    tokio::task::JoinHandle<()>,
) {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<CheckEvent>();
    let handle = app_handle.clone();
    let forwarder = tokio::spawn(async move {
        let mut total = 0;
        while let Some(event) = rx.recv().await {
            if let CheckEvent::Begin { total: begin_total } = &event {
                total = *begin_total;
            }
            for payload in payloads_for(&event, total) {
                let _ = handle.emit("check-progress", payload);
            }
        }
    });
    (tx, forwarder)
}

#[tauri::command]
pub async fn cancel_check(state: State<'_, AppState>) -> Result<(), String> {
    if let Some(flag) = state
        .cancel_check
        .lock()
        .map_err(|e| e.to_string())?
        .as_ref()
    {
        flag.store(true, std::sync::atomic::Ordering::SeqCst);
    }
    Ok(())
}

#[tauri::command]
pub async fn run_check_filtered(
    app_handle: tauri::AppHandle,
    state: State<'_, AppState>,
    exclude_ids: Option<String>,
    include_ids: Option<String>,
    retry: Option<u32>,
) -> Result<CheckResultDto, String> {
    let rt = state.runtime.lock().map_err(|e| e.to_string())?.clone();

    let cancel = Arc::new(AtomicBool::new(false));
    *state.cancel_check.lock().map_err(|e| e.to_string())? = Some(cancel.clone());

    let (events, _forwarder) = spawn_progress_forwarder(&app_handle);

    let config = rt.load_config().await.map_err(|e| e.to_string())?;
    let options = CheckOptions {
        filters: CheckFilters {
            exclude_ids,
            include_ids,
        },
        retry: retry.unwrap_or(3),
        cancel: Some(cancel),
        events: Some(events),
    };
    let summary = check::perform_check(&rt, &config, options)
        .await
        .map_err(|e| e.to_string())?;

    *state.cancel_check.lock().map_err(|e| e.to_string())? = None;

    Ok(summary.into())
}
