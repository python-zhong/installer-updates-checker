use instckr_core::list::{self, ListFilters};
use serde::Serialize;
use tauri::State;

use crate::AppState;

#[derive(Serialize)]
pub struct ListEntryDto {
    pub sw_name: String,
    pub sw_id: String,
    pub channel_name: String,
    pub source_label: String,
    pub version_type: String,
    pub version_info: Option<String>,
    pub last_check: Option<String>,
    pub local_version: Option<String>,
    pub download_urls: Option<String>,
    pub update_available: bool,
}

#[tauri::command]
pub async fn list_software(state: State<'_, AppState>) -> Result<Vec<ListEntryDto>, String> {
    let rt = state.runtime.lock().map_err(|e| e.to_string())?.clone();

    let config = rt.load_config().await.map_err(|e| e.to_string())?;
    let current_db = rt.load_database("current.db").map_err(|e| e.to_string())?;
    let local_db = rt.load_database("local.db").map_err(|e| e.to_string())?;

    let entries = list::collect_list_entries(
        &current_db,
        &local_db,
        &config.softwares,
        &ListFilters::default(),
    )
    .map_err(|e| e.to_string())?;

    Ok(entries
        .into_iter()
        .map(|e| ListEntryDto {
            update_available: list::is_update_available(
                e.version_info.as_deref(),
                e.local_version.as_deref(),
                &e.version_type,
            ),
            sw_name: e.sw_name,
            sw_id: e.sw_id,
            channel_name: e.channel_name,
            source_label: e.source_label,
            version_type: e.version_type,
            version_info: e.version_info,
            last_check: e.last_check,
            local_version: e.local_version,
            download_urls: e.download_urls,
        })
        .collect())
}

#[tauri::command]
pub async fn list_software_raw(state: State<'_, AppState>) -> Result<Vec<ListEntryDto>, String> {
    let rt = state.runtime.lock().map_err(|e| e.to_string())?.clone();

    let config = rt.load_config().await.map_err(|e| e.to_string())?;
    let current_db = rt.load_database("current.db").map_err(|e| e.to_string())?;
    let local_db = rt.load_database("local.db").map_err(|e| e.to_string())?;

    let entries = list::collect_list_entries_raw(
        &current_db,
        &local_db,
        &config.softwares,
        &ListFilters::default(),
    )
    .map_err(|e| e.to_string())?;

    Ok(entries
        .into_iter()
        .map(|e| ListEntryDto {
            update_available: list::is_update_available(
                e.version_info.as_deref(),
                e.local_version.as_deref(),
                &e.version_type,
            ),
            sw_name: e.sw_name,
            sw_id: e.sw_id,
            channel_name: e.channel_name,
            source_label: e.source_label,
            version_type: e.version_type,
            version_info: e.version_info,
            last_check: e.last_check,
            local_version: e.local_version,
            download_urls: e.download_urls,
        })
        .collect())
}
