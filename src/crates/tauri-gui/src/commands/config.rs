use instckr_core::parse_config;
use instckr_core::validate::validate_config as validate_repo_config;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tauri::Emitter;
use tauri::Manager;
use tauri::State;

use crate::AppState;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub last_dir: Option<String>,
    pub default_dir: Option<String>,
    pub startup_behavior: String,
    pub language: String,
    pub theme: String,
    pub font_mono: String,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            last_dir: None,
            default_dir: None,
            startup_behavior: "last".into(),
            language: "auto".into(),
            theme: "dark".into(),
            font_mono: String::new(),
        }
    }
}

pub(crate) fn config_path(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir.join("config.toml"))
}

pub(crate) fn load_config(app: &tauri::AppHandle) -> AppConfig {
    let path = match config_path(app) {
        Ok(p) => p,
        Err(_) => return AppConfig::default(),
    };
    let content = match std::fs::read_to_string(&path) {
        Ok(c) => c,
        Err(_) => return AppConfig::default(),
    };
    toml::from_str(&content).unwrap_or_default()
}

pub(crate) fn save_config(app: &tauri::AppHandle, config: &AppConfig) {
    if let Ok(path) = config_path(app)
        && let Ok(toml_str) = toml::to_string_pretty(config)
    {
        let _ = std::fs::write(&path, toml_str);
    }
}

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
    let config = parse_config(&content).map_err(|e| format!("Invalid config: {e}"))?;
    let issues = validate_repo_config(&config);
    if !issues.is_empty() {
        let msg: Vec<String> = issues.iter().map(|i| i.description.clone()).collect();
        return Err(format!("Validation issues:\n{}", msg.join("\n")));
    }
    let path = state
        .runtime
        .lock()
        .map_err(|e| e.to_string())?
        .repo_file_path();
    std::fs::write(&path, &content).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn validate_config(content: String) -> Result<String, String> {
    let config = parse_config(&content).map_err(|e| format!("Invalid config: {e}"))?;
    let issues = validate_repo_config(&config);
    if issues.is_empty() {
        Ok("Valid configuration".to_string())
    } else {
        let msg: Vec<String> = issues.iter().map(|i| i.description.clone()).collect();
        Err(msg.join("\n"))
    }
}

#[tauri::command]
pub async fn get_app_version() -> Result<String, String> {
    Ok(env!("INSTCKR_GUI_VERSION").to_string())
}

#[tauri::command]
pub async fn get_data_dir(state: State<'_, AppState>) -> Result<String, String> {
    let rt = state.runtime.lock().map_err(|e| e.to_string())?;
    if !rt.is_configured() {
        return Ok(String::new());
    }
    Ok(rt
        .get_data_dir()
        .ok_or_else(|| "data directory not configured".to_string())?
        .to_string_lossy()
        .to_string())
}

#[tauri::command]
pub async fn check_repo_exists(path: String) -> Result<bool, String> {
    let repo_path = std::path::PathBuf::from(&path).join("repo.toml");
    Ok(repo_path.exists())
}

#[tauri::command]
pub async fn set_data_dir(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    path: String,
) -> Result<(), String> {
    let mut rt = state.runtime.lock().map_err(|e| e.to_string())?;
    rt.set_data_dir(PathBuf::from(&path));
    rt.create_data_dir().map_err(|e| e.to_string())?;
    rt.lock_repo().map_err(|e| e.to_string())?;

    // Persist last_dir
    let mut config = load_config(&app);
    config.last_dir = Some(path.clone());
    save_config(&app, &config);

    // Emit dir-changed event
    let _ = app.emit("dir-changed", serde_json::json!({"path": &path}));

    Ok(())
}

#[tauri::command]
pub async fn close_repo(app: tauri::AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let mut rt = state.runtime.lock().map_err(|e| e.to_string())?;
    rt.unlock_repo();
    rt.clear_data_dir();

    let _ = app.emit("dir-changed", serde_json::json!({"path": null}));

    Ok(())
}

#[tauri::command]
pub async fn get_app_config(app: tauri::AppHandle) -> Result<AppConfig, String> {
    Ok(load_config(&app))
}

#[tauri::command]
pub async fn set_app_config(app: tauri::AppHandle, config: AppConfig) -> Result<(), String> {
    save_config(&app, &config);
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
