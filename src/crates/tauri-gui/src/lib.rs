pub mod commands;

use instckr_core::RuntimeError;
use instckr_core::instance::Instance;

use crate::commands::CommandError;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use tauri::Emitter;
use tauri::Manager;
use tauri::menu::{MenuBuilder, MenuItemBuilder, MenuItemKind, SubmenuBuilder};

use crate::commands::config::{load_config, save_config};

/// Everything a command needs to reach the user's repository.
pub struct AppState {
    /// The selected data directory, whether or not it holds a `repo.toml` yet.
    dir: Mutex<Option<PathBuf>>,
    /// The open repository. An instance exists as soon as `repo.toml` does, and
    /// holds `repo.lock` until it is dropped.
    instance: Mutex<Option<Arc<Instance>>>,
    pub cancel_check: Mutex<Option<Arc<AtomicBool>>>,
}

impl AppState {
    /// The selected data directory, if any.
    pub fn dir(&self) -> Result<Option<PathBuf>, String> {
        Ok(self.dir.lock().map_err(|e| e.to_string())?.clone())
    }

    /// Select a directory, opening the repository in it when `repo.toml` exists.
    ///
    /// A directory without `repo.toml` is a valid state: the UI shows its
    /// "no configuration yet" screen there.
    pub fn select_dir(&self, path: PathBuf) -> Result<(), CommandError> {
        let instance = if path.join("repo.toml").exists() {
            // The lock conflict is the one failure the Dashboard treats
            // specially, so it keeps its own error variant.
            Some(Instance::open(&path).map_err(|e| match e {
                RuntimeError::RepoDirError(message) => CommandError::Locked { message },
                other => CommandError::from(other.to_string()),
            })?)
        } else {
            None
        };
        *self.dir.lock().map_err(|e| e.to_string())? = Some(path);
        // Replacing the instance drops the previous one, releasing its lock.
        *self.instance.lock().map_err(|e| e.to_string())? = instance;
        Ok(())
    }

    /// Clear the selection, releasing `repo.lock`.
    pub fn clear(&self) -> Result<(), String> {
        *self.dir.lock().map_err(|e| e.to_string())? = None;
        *self.instance.lock().map_err(|e| e.to_string())? = None;
        Ok(())
    }

    /// The open repository.
    ///
    /// The `Arc` is cloned out so a command can drop the mutex guard before it
    /// awaits, which is what keeps a long check from blocking every other
    /// command.
    pub fn instance(&self) -> Result<Arc<Instance>, String> {
        self.instance
            .lock()
            .map_err(|e| e.to_string())?
            .clone()
            .ok_or_else(missing_repo_error)
    }
}

/// The error the frontend recognises as "no repository is open".
pub fn missing_repo_error() -> String {
    format!(
        "{}: no repository is open (repo.toml not found)",
        crate::commands::MISSING_REPO_BRAND
    )
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        // Opens a fetched download URL in the user's browser. The capability
        // restricts it to http/https through an explicit scope, so the frontend
        // cannot ask the OS to launch arbitrary schemes or local paths.
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_window_state::Builder::default().build())
        .manage(AppState {
            dir: Mutex::new(None),
            instance: Mutex::new(None),
            cancel_check: Mutex::new(None),
        })
        .setup(|app| {
            // Create native menu handles during setup (fast, on main thread).
            // Don't set_menu yet — defer to frontend's init_menu call so the menu
            // remains hidden until the UI is loaded.
            let select_dir = MenuItemBuilder::with_id("select_dir", "&Select Dir").build(app)?;
            let close_dir = MenuItemBuilder::with_id("close_dir", "Close &Dir").build(app)?;
            close_dir.set_enabled(false)?;
            let config_item = MenuItemBuilder::with_id("config-app", "Con&fig").build(app)?;
            let quit_item = MenuItemBuilder::with_id("quit", "&Quit").build(app)?;
            let about = MenuItemBuilder::with_id("about", "&About").build(app)?;

            let file_menu = SubmenuBuilder::new(app, "&File")
                .id("file-menu")
                .item(&select_dir)
                .item(&close_dir)
                .separator()
                .item(&config_item)
                .separator()
                .item(&quit_item)
                .build()?;

            let help_menu = SubmenuBuilder::new(app, "&Help")
                .id("help-menu")
                .item(&about)
                .build()?;

            let menu = MenuBuilder::new(app)
                .item(&file_menu)
                .item(&help_menu)
                .build()?;

            let mut items: HashMap<String, MenuItemKind<tauri::Wry>> = HashMap::new();
            items.insert("select_dir".into(), MenuItemKind::MenuItem(select_dir));
            items.insert("close_dir".into(), MenuItemKind::MenuItem(close_dir));
            items.insert("config-app".into(), MenuItemKind::MenuItem(config_item));
            items.insert("quit".into(), MenuItemKind::MenuItem(quit_item));
            items.insert("about".into(), MenuItemKind::MenuItem(about));
            items.insert("file-menu".into(), MenuItemKind::Submenu(file_menu));
            items.insert("help-menu".into(), MenuItemKind::Submenu(help_menu));

            app.manage(commands::menu::MenuState {
                menu: Mutex::new(Some(menu)),
                items,
            });

            // Startup: restore last directory from persisted config
            if let Some(_window) = app.get_webview_window("main") {
                let state = app.state::<AppState>();
                {
                    let handle = app.handle();
                    let config = load_config(handle);
                    let behavior = config.startup_behavior.as_str();
                    let candidate = match behavior {
                        "default" => config.default_dir.as_deref(),
                        "last" => config.last_dir.as_deref(),
                        _ => None,
                    };
                    if let Some(dir) = candidate {
                        let path = PathBuf::from(dir);
                        let toml_path = path.join("repo.toml");
                        // Validate that the config can actually be parsed
                        let config_valid = toml_path.exists()
                            && std::fs::read_to_string(&toml_path)
                                .ok()
                                .and_then(|c| instckr_core::parse_config(&c).ok())
                                .is_some();
                        if config_valid {
                            // The frontend calls `set_data_dir` right after startup
                            // too, and that is where a lock conflict is reported;
                            // failing here must not abort the launch.
                            let _ = state.select_dir(path.clone());
                            let mut new_config = config.clone();
                            if behavior == "last" {
                                new_config.last_dir = Some(dir.to_string());
                            }
                            save_config(handle, &new_config);
                        } else {
                            // Notify the user but don't clear user-configured default_dir
                            if behavior == "default" && config.default_dir.is_some() {
                                let _ = app.emit("dir-error",
                                    serde_json::json!({"msg": format!("Default directory '{}' is no longer valid or has an invalid config.toml", dir)}));
                            }
                            if behavior == "last" {
                                // last_dir is auto-tracked — clear stale reference silently
                                let mut new_config = config.clone();
                                new_config.last_dir = None;
                                save_config(handle, &new_config);
                            }
                        }
                        // default_dir (user-configured) is left alone even if invalid
                    }
                }
            }

            // Window was created with visible: false so window-state plugin
            // can restore saved size/position before the user sees it.
            if let Some(window) = app.get_webview_window("main") {
                window.show()?;
                window.set_focus()?;

                // Release repo lock when window closes (X button, Alt+F4, etc.)
                // so repo.lock doesn't get orphaned.  The "Quit" menu item already
                // does this in on_menu_event, but that path isn't taken when the
                // user closes via the native window chrome.
                let win = window.clone();
                window.on_window_event(move |event| {
                    if let tauri::WindowEvent::CloseRequested { .. } = event {
                        let state = win.state::<AppState>();
                        let _ = state.clear();
                    }
                });
            }

            Ok(())
        })
        .on_menu_event(|app, event| {
            let id = event.id().as_ref().to_string();
            if id == "quit" {
                let state = app.state::<AppState>();
                // `app.exit` skips destructors, so release the lock explicitly.
                let _ = state.clear();
                app.exit(0);
            } else {
                let _ = app.emit(&id, ());
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::check::run_check_filtered,
            commands::check::cancel_check,
            commands::list::list_software,
            commands::list::list_software_raw,
            commands::config::read_config,
            commands::config::write_config,
            commands::config::validate_config,
            commands::config::get_app_version,
            commands::config::get_data_dir,
            commands::config::check_repo_exists,
            commands::config::set_data_dir,
            commands::config::create_repo_dir,
            commands::config::close_repo,
            commands::config::get_app_config,
            commands::config::set_app_config,
            commands::fetch::fetch_html,
            commands::fetch::open_file_dialog,
            commands::repo_edit::get_repository_json,
            commands::repo_edit::add_software,
            commands::repo_edit::remove_software,
            commands::repo_edit::add_channel,
            commands::repo_edit::remove_channel,
            commands::repo_edit::add_source,
            commands::repo_edit::remove_source,
            commands::repo_edit::add_custom_source,
            commands::repo_edit::remove_custom_source,
            commands::repo_edit::update_custom_source,
            commands::repo_edit::update_software,
            commands::repo_edit::update_channel,
            commands::repo_edit::update_source,
            commands::repo_edit::add_config,
            commands::repo_edit::remove_config,
            commands::repo_edit::set_config,
            commands::repo_edit::move_software,
            commands::repo_edit::move_channel,
            commands::repo_edit::move_custom_source,
            commands::repo_edit::add_custom_arg,
            commands::repo_edit::remove_custom_arg,
            commands::repo_edit::add_custom_condition,
            commands::repo_edit::remove_custom_condition,
            commands::repo_edit::get_source_params_info,
            commands::repo_edit::get_resolved_source_params,
            commands::repo_edit::set_download_entries,
            commands::source_schema::get_source_schemas,
            commands::refresh::run_refresh,
            commands::menu::init_menu,
            commands::menu::set_menu_item_enabled,
            commands::menu::set_menu_labels,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
