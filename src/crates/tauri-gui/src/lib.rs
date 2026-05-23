pub mod commands;

use std::collections::HashMap;
use instckr_core::Runtime;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use tauri::Emitter;
use tauri::Manager;
use tauri::menu::{MenuBuilder, MenuItemBuilder, MenuItemKind, SubmenuBuilder};

pub struct AppState {
    pub runtime: Mutex<Runtime>,
    pub cancel_check: Mutex<Option<Arc<AtomicBool>>>,
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_window_state::Builder::default().build())
        .manage(AppState {
            runtime: Mutex::new(Runtime::new(None)),
            cancel_check: Mutex::new(None),
        })
        .setup(|app| {
            // Create native menu handles during setup (fast, on main thread).
            // Don't set_menu yet — defer to frontend's init_menu call so the menu
            // remains hidden until the UI is loaded.
            let select_dir = MenuItemBuilder::with_id("select_dir", "Select Dir").build(app)?;
            let close_dir = MenuItemBuilder::with_id("close_dir", "Close Dir").build(app)?;
            close_dir.set_enabled(false)?;
            let config_item = MenuItemBuilder::with_id("config-app", "Config").build(app)?;
            let about = MenuItemBuilder::with_id("about", "About").build(app)?;

            let file_menu = SubmenuBuilder::new(app, "File")
                .id("file-menu")
                .item(&select_dir)
                .item(&close_dir)
                .separator()
                .item(&config_item)
                .build()?;

            let help_menu = SubmenuBuilder::new(app, "Help")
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
            items.insert("about".into(), MenuItemKind::MenuItem(about));
            items.insert("file-menu".into(), MenuItemKind::Submenu(file_menu));
            items.insert("help-menu".into(), MenuItemKind::Submenu(help_menu));

            app.manage(commands::menu::MenuState {
                menu: Mutex::new(Some(menu)),
                items,
            });
            Ok(())
        })
        .on_menu_event(|app, event| {
            let id = event.id().as_ref().to_string();
            let _ = app.emit(&id, ());
        })
        .invoke_handler(tauri::generate_handler![
            commands::check::run_check,
            commands::check::run_check_filtered,
            commands::check::cancel_check,
            commands::list::list_software,
            commands::config::read_config,
            commands::config::write_config,
            commands::config::validate_config,
            commands::config::get_data_dir,
            commands::config::check_repo_exists,
            commands::config::set_data_dir,
            commands::config::create_repo_dir,
            commands::fetch::fetch_html,
            commands::fetch::open_file_dialog,
            commands::repo_edit::get_repository_json,
            commands::repo_edit::get_source_kinds,
            commands::repo_edit::add_software,
            commands::repo_edit::remove_software,
            commands::repo_edit::add_channel,
            commands::repo_edit::remove_channel,
            commands::repo_edit::add_source,
            commands::repo_edit::remove_source,
            commands::repo_edit::add_costom_source,
            commands::repo_edit::remove_costom_source,
            commands::repo_edit::update_costom_source,
            commands::repo_edit::update_software,
            commands::repo_edit::update_channel,
            commands::repo_edit::update_source,
            commands::repo_edit::add_config,
            commands::repo_edit::remove_config,
            commands::repo_edit::set_config,
            commands::repo_edit::unset_config_param,
            commands::repo_edit::move_software,
            commands::repo_edit::move_channel,
            commands::repo_edit::move_costom_source,
            commands::repo_edit::add_costom_arg,
            commands::repo_edit::remove_costom_arg,
            commands::repo_edit::add_costom_condition,
            commands::repo_edit::remove_costom_condition,
            commands::repo_edit::get_source_params_info,
            commands::repo_edit::get_resolved_source_params,
            commands::source_schema::get_source_schemas,
            commands::refresh::run_refresh,
            commands::menu::init_menu,
            commands::menu::set_menu_item_enabled,
            commands::menu::set_menu_labels,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
