use instckr_core::instance::Instance;
use instckr_core::parse_config;
use instckr_core::validate::validate_config as validate_repo_config;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tauri::Emitter;
use tauri::Manager;
use tauri::State;

use crate::AppState;
use crate::commands::CommandError;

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
    // "Not open yet" keeps its stable token rather than letting the OS produce
    // "No such file".
    let instance = state.instance()?;
    std::fs::read_to_string(instance.repo_file_path()).map_err(|e| e.to_string())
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
    let instance = state.instance()?;
    std::fs::write(instance.repo_file_path(), &content).map_err(|e| e.to_string())?;
    // The file was replaced under the instance, so it has to pick it up before
    // any other command reads the configuration.
    instance.reload().map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn validate_config(content: String) -> Result<String, CommandError> {
    // A typed error keeps the two outcomes apart without the caller having to
    // pattern-match English text: `Validation` means "parsed, but wrong", while
    // `Message` covers a parse failure or anything else.
    let config = parse_config(&content).map_err(|e| CommandError::Message {
        message: format!("Invalid config: {e}"),
    })?;
    let issues = validate_repo_config(&config);
    if issues.is_empty() {
        Ok("Valid configuration".to_string())
    } else {
        let msg: Vec<String> = issues.iter().map(|i| i.description.clone()).collect();
        Err(CommandError::Validation {
            issues: msg.join("\n"),
        })
    }
}

#[tauri::command]
pub async fn get_app_version() -> Result<String, String> {
    Ok(env!("INSTCKR_GUI_VERSION").to_string())
}

#[tauri::command]
pub async fn get_data_dir(state: State<'_, AppState>) -> Result<String, String> {
    Ok(state
        .dir()?
        .map(|dir| dir.to_string_lossy().to_string())
        .unwrap_or_default())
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
) -> Result<(), CommandError> {
    // Opening the instance takes `repo.lock`, and keeping the instance for as
    // long as the directory stays open is what makes the lock meaningful.
    // Replacing it also releases the lock of a previously opened directory.
    state.select_dir(PathBuf::from(&path))?;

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
    // Dropping the instance removes repo.lock.
    state.clear()?;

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
pub async fn create_repo_dir(_state: State<'_, AppState>, path: String) -> Result<(), String> {
    // The CLI's `init` and this command must produce the same starting point;
    // the template lives in the core so the two cannot drift.
    Instance::create(std::path::PathBuf::from(&path)).map_err(|e| e.to_string())?;
    Ok(())
}
