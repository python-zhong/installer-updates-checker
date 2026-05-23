use instckr_core::parse_config;
use tauri::State;

use crate::AppState;

#[tauri::command]
pub async fn read_config(state: State<'_, AppState>) -> Result<String, String> {
    let path = state
        .runtime
        .lock()
        .map_err(|e| e.to_string())?
        .repo_file_path();
    std::fs::read_to_string(&path).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn write_config(state: State<'_, AppState>, content: String) -> Result<(), String> {
    // Validate before writing
    parse_config(&content).map_err(|e| format!("Invalid config: {e}"))?;
    let path = state
        .runtime
        .lock()
        .map_err(|e| e.to_string())?
        .repo_file_path();
    std::fs::write(&path, &content).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn validate_config(content: String) -> Result<String, String> {
    match parse_config(&content) {
        Ok(_) => Ok("Valid configuration".to_string()),
        Err(e) => Err(format!("Invalid config: {e}")),
    }
}

#[tauri::command]
pub async fn get_data_dir(state: State<'_, AppState>) -> Result<String, String> {
    let rt = state.runtime.lock().map_err(|e| e.to_string())?;
    if !rt.is_configured() {
        return Err("No data directory configured".to_string());
    }
    let path = rt.get_data_dir().unwrap(); // safe — is_configured checked
    Ok(path.to_string_lossy().to_string())
}

#[tauri::command]
pub async fn check_repo_exists(path: String) -> Result<bool, String> {
    let repo_path = std::path::PathBuf::from(&path).join("repo.toml");
    Ok(repo_path.exists())
}

#[tauri::command]
pub async fn set_data_dir(state: State<'_, AppState>, path: String) -> Result<(), String> {
    let mut rt = state.runtime.lock().map_err(|e| e.to_string())?;
    rt.set_data_dir(std::path::PathBuf::from(&path));
    rt.create_data_dir().map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn create_repo_dir(state: State<'_, AppState>, path: String) -> Result<(), String> {
    let mut rt = state.runtime.lock().map_err(|e| e.to_string())?;
    let dir = std::path::PathBuf::from(&path);
    rt.set_data_dir(dir);
    rt.create_data_dir().map_err(|e| e.to_string())?;

    // Write a minimal template repo.toml
    let repo_path = rt.repo_file_path();
    if repo_path.exists() {
        return Err("repo.toml already exists in this directory".to_string());
    }
    let template = concat!(
        "# Installer Updates Checker — repo.toml\n",
        "#\n",
        "# This is a newly created configuration file.\n",
        "# Add software entries below or use the Configuration page.\n",
        "\n",
        "[softwares]\n",
    );
    std::fs::write(&repo_path, template).map_err(|e| e.to_string())?;

    Ok(())
}
