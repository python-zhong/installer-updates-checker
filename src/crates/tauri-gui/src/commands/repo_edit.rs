//! Tauri commands that edit `repo.toml`.
//!
//! Every mutation lives in `instckr_core::repo_edit`; this module only adapts
//! the commands to that API: it locates the open repository, parses the JSON
//! payloads the UI submits, and turns core errors into the plain messages the
//! frontend displays. Keeping the command names and argument names unchanged is
//! what lets the frontend stay as it is.

use instckr_core::repo_edit::{
    self, ArgDefinition, CustomSourceDefinition, DownloadEntryOptions, MoveDirection,
};
use instckr_core::{ParamCondition, Runtime, RuntimeError};
use tauri::State;

use crate::AppState;

// ── Adapters ────────────────────────────────────────────────────────────────

/// Error string for "no repository is open", recognisable by the frontend.
///
/// Every command funnels through [`with_repo`], so tagging this one case here
/// gives all of them a stable signal and removes the frontend's need to guess
/// from OS text (`"No such file"`, `"os error 2"`, ...), which varies by
/// platform and locale and used to swallow unrelated failures.
fn missing_repo_error() -> String {
    format!(
        "{}: no repository is open (repo.toml not found)",
        crate::commands::MISSING_REPO_BRAND
    )
}

/// Render a core error the way the frontend shows it.
///
/// The configuration errors are already worded for the user, so their category
/// prefix is dropped; anything else is passed through.
fn error_text(error: RuntimeError) -> String {
    match error {
        RuntimeError::RepoDirError(message)
        | RuntimeError::InvalidConfig(message)
        | RuntimeError::InvalidValue(message) => message,
        other => other.to_string(),
    }
}

/// Run `edit` against the open repository.
fn with_repo<T>(
    state: &State<'_, AppState>,
    edit: impl FnOnce(&Runtime) -> Result<T, RuntimeError>,
) -> Result<T, String> {
    let runtime = state.runtime.lock().map_err(|e| e.to_string())?.clone();
    if !runtime.is_configured() || !runtime.repo_file_path().exists() {
        return Err(missing_repo_error());
    }
    edit(&runtime).map_err(error_text)
}

/// The optional channel of a source: the frontend sends `""` for software-level.
fn channel_of(channel_name: &str) -> Option<&str> {
    (!channel_name.is_empty()).then_some(channel_name)
}

fn parse_params(text: &str) -> Result<serde_json::Map<String, serde_json::Value>, String> {
    serde_json::from_str(text).map_err(|e| format!("invalid params JSON: {e}"))
}

fn parse_args(text: &str) -> Result<Vec<ArgDefinition>, String> {
    let args: Vec<serde_json::Value> =
        serde_json::from_str(text).map_err(|e| format!("invalid args JSON: {e}"))?;
    Ok(args
        .iter()
        .filter_map(|arg| {
            Some(ArgDefinition {
                name: arg.get("name")?.as_str()?.to_string(),
                required: arg
                    .get("required")
                    .and_then(|value| value.as_bool())
                    .unwrap_or(false),
                description: arg
                    .get("description")
                    .and_then(|value| value.as_str())
                    .filter(|text| !text.is_empty())
                    .map(str::to_string),
            })
        })
        .collect())
}

/// The JSON the frontend submits for one download entry.
#[derive(serde::Deserialize)]
struct DownloadEntryInput {
    url: Option<String>,
    url_raw: Option<String>,
    glob: Option<String>,
    prefix_type: Option<String>,
    description: Option<String>,
}

impl From<DownloadEntryInput> for DownloadEntryOptions {
    fn from(input: DownloadEntryInput) -> Self {
        Self {
            url: input.url,
            url_raw: input.url_raw,
            glob: input.glob,
            prefix_type: input.prefix_type,
            description: input.description,
        }
    }
}

// ── Read commands ───────────────────────────────────────────────────────────

#[tauri::command]
pub async fn get_repository_json(state: State<'_, AppState>) -> Result<String, String> {
    let json = with_repo(&state, |runtime| {
        repo_edit::read_doc(runtime).map(|doc| repo_edit::doc_to_json(&doc))
    })?;
    serde_json::to_string_pretty(&json).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_source_params_info(
    state: State<'_, AppState>,
    kind: String,
) -> Result<String, String> {
    let info = with_repo(&state, |runtime| {
        repo_edit::source_params_info(runtime, &kind)
    })?;
    serde_json::to_string(&info).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_resolved_source_params(
    state: State<'_, AppState>,
    sw_id: String,
    channel_name: String,
    kind: String,
) -> Result<String, String> {
    let resolved = with_repo(&state, |runtime| {
        repo_edit::resolved_source_params(runtime, &sw_id, &channel_name, &kind)
    })?;
    serde_json::to_string(&resolved).map_err(|e| e.to_string())
}

// ── Software and channel commands ───────────────────────────────────────────

#[tauri::command]
pub async fn add_software(
    state: State<'_, AppState>,
    sw_id: String,
    sw_name: String,
    description: Option<String>,
) -> Result<(), String> {
    with_repo(&state, |runtime| {
        repo_edit::add_software(runtime, &sw_id, &sw_name, description.as_deref())?;
        // The UI expects a new software to be usable right away, so it starts
        // with one channel.
        repo_edit::add_channel(runtime, &sw_id, "stable", None)
    })
}

#[tauri::command]
pub async fn remove_software(state: State<'_, AppState>, sw_id: String) -> Result<(), String> {
    with_repo(&state, |runtime| {
        repo_edit::remove_software(runtime, &sw_id)
    })
}

#[tauri::command]
pub async fn update_software(
    state: State<'_, AppState>,
    sw_id: String,
    sw_name: String,
    description: Option<String>,
) -> Result<(), String> {
    with_repo(&state, |runtime| {
        repo_edit::modify_software(
            runtime,
            &sw_id,
            None,
            Some(&sw_name),
            description.as_deref(),
        )
    })
}

#[tauri::command]
pub async fn add_channel(
    state: State<'_, AppState>,
    sw_id: String,
    channel_name: String,
    description: Option<String>,
) -> Result<(), String> {
    with_repo(&state, |runtime| {
        repo_edit::add_channel(runtime, &sw_id, &channel_name, description.as_deref())
    })
}

#[tauri::command]
pub async fn remove_channel(
    state: State<'_, AppState>,
    sw_id: String,
    channel_name: String,
) -> Result<(), String> {
    with_repo(&state, |runtime| {
        repo_edit::remove_channel(runtime, &sw_id, &channel_name)
    })
}

#[tauri::command]
pub async fn update_channel(
    state: State<'_, AppState>,
    sw_id: String,
    channel_name: String,
    new_name: String,
    description: Option<String>,
) -> Result<(), String> {
    with_repo(&state, |runtime| {
        repo_edit::modify_channel(
            runtime,
            &sw_id,
            &channel_name,
            Some(&new_name),
            description.as_deref(),
        )
    })
}

#[tauri::command]
pub async fn move_software(
    state: State<'_, AppState>,
    sw_id: String,
    direction: String,
) -> Result<(), String> {
    let direction: MoveDirection = direction.parse().map_err(error_text)?;
    with_repo(&state, |runtime| {
        repo_edit::move_software(runtime, &sw_id, direction)
    })
}

#[tauri::command]
pub async fn move_channel(
    state: State<'_, AppState>,
    sw_id: String,
    channel_name: String,
    direction: String,
) -> Result<(), String> {
    let direction: MoveDirection = direction.parse().map_err(error_text)?;
    with_repo(&state, |runtime| {
        repo_edit::move_channel(runtime, &sw_id, &channel_name, direction)
    })
}

// ── Source commands ─────────────────────────────────────────────────────────

#[tauri::command]
pub async fn add_source(
    state: State<'_, AppState>,
    sw_id: String,
    channel_name: String,
    kind: String,
    params_json: String,
) -> Result<(), String> {
    let params = parse_params(&params_json)?;
    with_repo(&state, |runtime| {
        repo_edit::add_source(
            runtime,
            &sw_id,
            channel_of(&channel_name),
            &kind,
            repo_edit::params_from_json(&params),
        )
    })
}

#[tauri::command]
pub async fn update_source(
    state: State<'_, AppState>,
    sw_id: String,
    channel_name: String,
    kind: String,
    params_json: String,
) -> Result<(), String> {
    let params = parse_params(&params_json)?;
    with_repo(&state, |runtime| {
        repo_edit::set_source_params(
            runtime,
            &sw_id,
            channel_of(&channel_name),
            &kind,
            repo_edit::params_from_json(&params),
        )
    })
}

#[tauri::command]
pub async fn remove_source(
    state: State<'_, AppState>,
    sw_id: String,
    channel_name: String,
    kind: String,
) -> Result<(), String> {
    with_repo(&state, |runtime| {
        repo_edit::remove_source(runtime, &sw_id, channel_of(&channel_name), &kind)
    })
}

// ── Custom source commands ──────────────────────────────────────────────────

#[tauri::command]
pub async fn add_custom_source(
    state: State<'_, AppState>,
    name: String,
    base: String,
    description: Option<String>,
    args_json: String,
    params_json: String,
) -> Result<(), String> {
    let args = parse_args(&args_json)?;
    let params = parse_params(&params_json)?;
    with_repo(&state, |runtime| {
        repo_edit::add_custom_source(
            runtime,
            &name,
            CustomSourceDefinition {
                base: Some(base),
                description,
                args: Some(args),
                params: Some(repo_edit::custom_params_from_json(&params)),
            },
        )
    })
}

#[tauri::command]
pub async fn update_custom_source(
    state: State<'_, AppState>,
    name: String,
    new_name: Option<String>,
    base: String,
    description: Option<String>,
    args_json: String,
    params_json: String,
) -> Result<(), String> {
    let args = parse_args(&args_json)?;
    let params = parse_params(&params_json)?;
    with_repo(&state, |runtime| {
        repo_edit::update_custom_source(
            runtime,
            &name,
            new_name.as_deref(),
            CustomSourceDefinition {
                base: Some(base),
                description,
                args: Some(args),
                params: Some(repo_edit::custom_params_from_json(&params)),
            },
        )
    })
}

#[tauri::command]
pub async fn remove_custom_source(state: State<'_, AppState>, name: String) -> Result<(), String> {
    with_repo(&state, |runtime| {
        // Removing a custom source that is still referenced would leave the
        // configuration broken, so refuse and name the users.
        let users = repo_edit::custom_source_used_by(runtime, &name)?;
        if !users.is_empty() {
            return Err(RuntimeError::RepoDirError(format!(
                "cannot remove custom source '{name}': used by software: {}",
                users.join(", ")
            )));
        }
        repo_edit::remove_custom_source(runtime, &name)
    })
}

#[tauri::command]
pub async fn move_custom_source(
    state: State<'_, AppState>,
    name: String,
    direction: String,
) -> Result<(), String> {
    let direction: MoveDirection = direction.parse().map_err(error_text)?;
    with_repo(&state, |runtime| {
        repo_edit::move_custom_source(runtime, &name, direction)
    })
}

#[tauri::command]
pub async fn add_custom_arg(
    state: State<'_, AppState>,
    name: String,
    arg_name: String,
    required: bool,
    description: Option<String>,
) -> Result<(), String> {
    with_repo(&state, |runtime| {
        repo_edit::add_custom_arg(runtime, &name, &arg_name, required, description.as_deref())
    })
}

#[tauri::command]
pub async fn remove_custom_arg(
    state: State<'_, AppState>,
    name: String,
    arg_name: String,
) -> Result<(), String> {
    with_repo(&state, |runtime| {
        repo_edit::remove_custom_arg(runtime, &name, &arg_name)
    })
}

#[tauri::command]
pub async fn add_custom_condition(
    state: State<'_, AppState>,
    name: String,
    arg: String,
    condition: String,
    params_json: String,
) -> Result<(), String> {
    let condition: ParamCondition = condition.parse().map_err(error_text)?;
    let params = parse_params(&params_json)?;
    with_repo(&state, |runtime| {
        repo_edit::set_custom_condition(
            runtime,
            &name,
            repo_edit::ConditionalParams {
                arg: &arg,
                condition,
            },
            &repo_edit::params_from_json(&params),
        )
    })
}

#[tauri::command]
pub async fn remove_custom_condition(
    state: State<'_, AppState>,
    name: String,
    arg: String,
    condition: String,
) -> Result<(), String> {
    let condition: ParamCondition = condition.parse().map_err(error_text)?;
    with_repo(&state, |runtime| {
        repo_edit::remove_custom_condition(
            runtime,
            &name,
            repo_edit::ConditionalParams {
                arg: &arg,
                condition,
            },
        )
    })
}

// ── Repo-level config commands ──────────────────────────────────────────────

#[tauri::command]
pub async fn add_config(state: State<'_, AppState>, source_type: String) -> Result<(), String> {
    with_repo(&state, |runtime| {
        repo_edit::add_config(runtime, &source_type)
    })
}

#[tauri::command]
pub async fn remove_config(state: State<'_, AppState>, source_type: String) -> Result<(), String> {
    with_repo(&state, |runtime| {
        repo_edit::remove_config(runtime, &source_type)
    })
}

#[tauri::command]
pub async fn set_config(
    state: State<'_, AppState>,
    source_type: String,
    params_json: String,
) -> Result<(), String> {
    let params = parse_params(&params_json)?;
    with_repo(&state, |runtime| {
        repo_edit::set_config(runtime, &source_type, repo_edit::params_from_json(&params))
    })
}

#[tauri::command]
pub async fn unset_config_param(
    state: State<'_, AppState>,
    source_type: String,
    key: String,
) -> Result<(), String> {
    with_repo(&state, |runtime| {
        repo_edit::unset_config_param(runtime, &source_type, &key)
    })
}

// ── Download entries ────────────────────────────────────────────────────────

#[tauri::command]
pub async fn set_download_entries(
    state: State<'_, AppState>,
    sw_id: String,
    channel_name: String,
    kind: String,
    entries_json: String,
) -> Result<(), String> {
    let entries: Vec<DownloadEntryInput> =
        serde_json::from_str(&entries_json).map_err(|e| format!("invalid entries JSON: {e}"))?;
    let entries: Vec<DownloadEntryOptions> = entries.into_iter().map(Into::into).collect();
    with_repo(&state, |runtime| {
        repo_edit::set_download_entries(runtime, &sw_id, &channel_name, &kind, &entries)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channel_of_treats_an_empty_name_as_software_level() {
        assert_eq!(channel_of(""), None);
        assert_eq!(channel_of("stable"), Some("stable"));
    }

    /// The shape `ManageRepository` sends for custom source arguments.
    #[test]
    fn args_json_becomes_argument_definitions() {
        let args = parse_args(
            r#"[{"name":"token","required":true,"description":"API token"},{"name":"edition"}]"#,
        )
        .unwrap();
        assert_eq!(args.len(), 2);
        assert_eq!(args[0].name, "token");
        assert!(args[0].required);
        assert_eq!(args[0].description.as_deref(), Some("API token"));
        assert_eq!(args[1].name, "edition");
        assert!(!args[1].required);
        assert_eq!(args[1].description, None);

        let error = parse_args("not json").unwrap_err();
        assert!(error.contains("invalid args JSON"), "{error}");
    }

    /// The shape `ManageRepository` sends for download entries.
    #[test]
    fn download_entry_json_maps_to_options() {
        let entries: Vec<DownloadEntryInput> = serde_json::from_str(
            r#"[{"url":"https://x/{version}.zip","url_raw":null,"glob":null,
                 "prefix_type":null,"description":"zip"}]"#,
        )
        .unwrap();
        let options: Vec<DownloadEntryOptions> = entries.into_iter().map(Into::into).collect();
        assert_eq!(options[0].url.as_deref(), Some("https://x/{version}.zip"));
        assert_eq!(options[0].description.as_deref(), Some("zip"));
        assert!(options[0].glob.is_none());
    }

    #[test]
    fn params_json_rejects_invalid_input() {
        assert!(parse_params("{").is_err());
        assert!(parse_params(r#"{"repo":"owner/repo"}"#).is_ok());
    }
}
