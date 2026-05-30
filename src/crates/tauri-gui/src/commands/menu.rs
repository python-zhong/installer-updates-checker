use std::collections::HashMap;
use std::sync::Mutex;
use tauri::AppHandle;
use tauri::Manager;
use tauri::menu::{Menu, MenuItemKind};

pub struct MenuState {
    pub menu: Mutex<Option<Menu<tauri::Wry>>>,
    pub items: HashMap<String, MenuItemKind<tauri::Wry>>,
}

#[tauri::command]
pub async fn init_menu(app: AppHandle) -> Result<(), String> {
    let state = app.state::<MenuState>();
    let mut guard = state.menu.lock().map_err(|e| e.to_string())?;
    if let Some(menu) = guard.take() {
        app.set_menu(menu).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub async fn set_menu_item_enabled(
    app: AppHandle,
    id: String,
    enabled: bool,
) -> Result<(), String> {
    let state = app.state::<MenuState>();
    if let Some(item) = state.items.get(&id) {
        set_enabled(item, enabled).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub async fn set_menu_labels(
    app: AppHandle,
    labels: HashMap<String, String>,
) -> Result<(), String> {
    let state = app.state::<MenuState>();
    for (id, label) in labels {
        if let Some(item) = state.items.get(&id) {
            set_text(item, &label).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn set_enabled(item: &MenuItemKind<tauri::Wry>, enabled: bool) -> Result<(), tauri::Error> {
    match item {
        MenuItemKind::MenuItem(m) => m.set_enabled(enabled),
        MenuItemKind::Check(m) => m.set_enabled(enabled),
        MenuItemKind::Icon(m) => m.set_enabled(enabled),
        MenuItemKind::Predefined(_) => Ok(()),
        MenuItemKind::Submenu(m) => m.set_enabled(enabled),
    }
}

fn set_text(item: &MenuItemKind<tauri::Wry>, text: &str) -> Result<(), tauri::Error> {
    match item {
        MenuItemKind::MenuItem(m) => m.set_text(text),
        MenuItemKind::Check(m) => m.set_text(text),
        MenuItemKind::Icon(m) => m.set_text(text),
        MenuItemKind::Predefined(_) => Ok(()),
        MenuItemKind::Submenu(m) => m.set_text(text),
    }
}
