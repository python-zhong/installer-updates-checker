use instckr_core::check::CheckFilters;
use instckr_core::refresh::perform_refresh;
use serde::Serialize;
use tauri::State;

use crate::AppState;

#[derive(Serialize)]
pub struct RefreshResultDto {
    pub updated: u32,
    pub initialized: u32,
    pub unchanged: u32,
}

/// Acknowledge checked versions into `local.db`.
///
/// The whole operation (which entries exist, what counts as an update, the write
/// and the cleanup of stale rows) lives in `instckr_core::perform_refresh`; this
/// command only adapts it to Tauri.
#[tauri::command]
pub async fn run_refresh(
    state: State<'_, AppState>,
    exclude_ids: Option<String>,
    include_ids: Option<String>,
) -> Result<RefreshResultDto, String> {
    let rt = state.runtime.lock().map_err(|e| e.to_string())?.clone();
    let config = rt.load_config().await.map_err(|e| e.to_string())?;

    let filters = CheckFilters {
        exclude_ids,
        include_ids,
    };
    let summary = perform_refresh(&rt, &config, &filters).map_err(|e| e.to_string())?;

    Ok(RefreshResultDto {
        updated: summary.updated() as u32,
        initialized: summary.initialized() as u32,
        unchanged: summary.unchanged() as u32,
    })
}
