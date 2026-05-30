use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use instckr_core::check::{self, CheckFilters, CheckSummary};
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
    fn from(s: CheckSummary) -> Self {
        Self {
            success: s.success,
            failed: s.failed,
            results: s
                .results
                .into_iter()
                .map(|r| SingleCheckResultDto {
                    sw_id: r.sw_id,
                    sw_name: r.sw_name,
                    channel_name: r.channel_name,
                    source_kind: r.source_kind.to_string(),
                    version: r.version,
                    error: r.error,
                })
                .collect(),
        }
    }
}

fn spawn_progress_forwarder(
    app_handle: &tauri::AppHandle,
) -> (
    tokio::sync::mpsc::UnboundedSender<instckr_core::check::ProgressEvent>,
    tokio::task::JoinHandle<()>,
) {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<instckr_core::check::ProgressEvent>();
    let handle = app_handle.clone();
    let fwd = tokio::spawn(async move {
        while let Some(evt) = rx.recv().await {
            let payload = serde_json::json!({
                "total": evt.total,
                "sw_id": evt.sw_id,
                "sw_name": evt.sw_name,
                "channel_name": evt.channel_name,
                "source_kind": evt.source_kind,
                "status": evt.status,
                "version": evt.version,
                "error": evt.error,
            });
            let _ = handle.emit("check-progress", payload);
        }
    });
    (tx, fwd)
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
pub async fn run_check(
    app_handle: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<CheckResultDto, String> {
    let rt = state.runtime.lock().map_err(|e| e.to_string())?.clone();

    let cancel = Arc::new(AtomicBool::new(false));
    *state.cancel_check.lock().map_err(|e| e.to_string())? = Some(cancel.clone());

    let (tx, _fwd) = spawn_progress_forwarder(&app_handle);

    let config = rt.load_config().await.map_err(|e| e.to_string())?;
    let summary = check::perform_check(
        &rt,
        &config,
        CheckFilters::default(),
        0,
        Some(tx),
        Some(cancel),
    )
    .await
    .map_err(|e| e.to_string())?;

    *state.cancel_check.lock().map_err(|e| e.to_string())? = None;

    Ok(summary.into())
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

    let (tx, _fwd) = spawn_progress_forwarder(&app_handle);

    let config = rt.load_config().await.map_err(|e| e.to_string())?;
    let filters = CheckFilters {
        exclude_ids,
        include_ids,
    };
    let summary = check::perform_check(
        &rt,
        &config,
        filters,
        retry.unwrap_or(3),
        Some(tx),
        Some(cancel),
    )
    .await
    .map_err(|e| e.to_string())?;

    *state.cancel_check.lock().map_err(|e| e.to_string())? = None;

    Ok(summary.into())
}
