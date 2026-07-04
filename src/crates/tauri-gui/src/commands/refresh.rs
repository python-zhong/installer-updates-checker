use std::collections::HashSet;

use instckr_core::check::{self, CheckFilters};
use serde::Serialize;
use tauri::State;

use crate::AppState;

#[derive(Serialize)]
pub struct RefreshResultDto {
    pub total: u32,
    pub refreshed: u32,
}

#[tauri::command]
pub async fn run_refresh(
    state: State<'_, AppState>,
    exclude_ids: Option<String>,
    include_ids: Option<String>,
) -> Result<RefreshResultDto, String> {
    let rt = state.runtime.lock().map_err(|e| e.to_string())?.clone();
    let config = rt.load_config().await.map_err(|e| e.to_string())?;

    let local_db = rt.load_database("local.db").map_err(|e| e.to_string())?;
    local_db.create_tables().map_err(|e| e.to_string())?;
    let current_db = rt.load_database("current.db").map_err(|e| e.to_string())?;
    current_db.create_tables().map_err(|e| e.to_string())?;

    let filters = CheckFilters {
        exclude_ids,
        include_ids,
    };

    let mut total = 0u32;
    let mut refreshed = 0u32;

    for sw in &config.softwares {
        if check::is_sw_filtered(sw, &filters) {
            continue;
        }
        for ch in &sw.channels {
            if check::is_item_filtered(&sw.id, &ch.name, &filters) {
                continue;
            }
            let mut seen = HashSet::new();
            for sk in ch.sources.keys().chain(sw.source_configs.keys()) {
                if !seen.insert(sk) {
                    continue;
                }
                total += 1;
                if let Some(info) = current_db
                    .fetch_info(sw, ch, sk)
                    .map_err(|e| e.to_string())?
                {
                    local_db
                        .update_info(
                            sw,
                            ch,
                            sk,
                            &info.version_info,
                            &info.last_check,
                            info.download_urls.as_deref(),
                        )
                        .map_err(|e| e.to_string())?;
                    refreshed += 1;
                }
            }
        }
    }

    Ok(RefreshResultDto { total, refreshed })
}
