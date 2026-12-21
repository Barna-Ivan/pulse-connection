use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize, State};

use crate::models::{AppSettings, HistoryEvent, Snapshot};
use crate::tray;
use crate::AppState;

#[tauri::command]
pub fn get_snapshot(state: State<AppState>) -> Snapshot {
    let mut snapshot = state.snapshot.lock().clone();
    snapshot.settings = state.settings.lock().clone();
    snapshot
}

#[tauri::command]
pub fn get_settings(state: State<AppState>) -> AppSettings {
    state.settings.lock().clone()
}

#[tauri::command]
pub fn save_settings(
    app: AppHandle,
    state: State<AppState>,
    mut settings: AppSettings,
) -> Result<AppSettings, String> {
    if settings.language != "en" && settings.language != "uk" {
        settings.language = "uk".into();
    }
    if settings.display_layout != "list" {
        // Version 1 only ships the list layout; keep the stored key for later layouts.
        settings.display_layout = "list".into();
    }
    if settings.theme == "light" || settings.theme == "dark" {
        // keep
    } else {
        settings.theme = "dark".into();
    }
    {
        let db = state.db.lock();
        db.save_settings(&settings).map_err(|e| e.to_string())?;
    }
    apply_autostart(&app, settings.autostart)?;
    *state.settings.lock() = settings.clone();
    tray::refresh_tray_menu(&app);
    let _ = app.emit("settings-updated", settings.clone());
    Ok(settings)
}

#[tauri::command]
pub fn connect_device(app: AppHandle, state: State<AppState>, id: String) -> Result<Snapshot, String> {
    {
        let mut source = state.source.lock();
        source.connect(&id)?;
    }
    refresh_now(&app, &state)?;
    Ok(get_snapshot(state))
}

#[tauri::command]
pub fn disconnect_device(
    app: AppHandle,
    state: State<AppState>,
    id: String,
) -> Result<Snapshot, String> {
    {
        let mut source = state.source.lock();
        source.disconnect(&id)?;
    }
    refresh_now(&app, &state)?;
    Ok(get_snapshot(state))
}

#[tauri::command]
pub fn customize_device(
    app: AppHandle,
    state: State<AppState>,
    id: String,
    custom_name: Option<String>,
    custom_icon: Option<String>,
) -> Result<Snapshot, String> {
    {
        let db = state.db.lock();
        db.set_customization(&id, custom_name, custom_icon)
            .map_err(|e| e.to_string())?;
    }
    refresh_now(&app, &state)?;
    Ok(get_snapshot(state))
}

#[tauri::command]
pub fn recent_history(state: State<AppState>) -> Result<Vec<HistoryEvent>, String> {
    state
        .db
        .lock()
        .recent_events(40)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_widget_expanded(
    app: AppHandle,
    state: State<AppState>,
    expanded: bool,
) -> Result<AppSettings, String> {
    let mut settings = state.settings.lock().clone();
    settings.expanded = expanded;
    save_settings(app, state, settings)
}

#[tauri::command]
pub fn remember_widget_bounds(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let Some(window) = app.get_webview_window("widget") else {
        return Ok(());
    };
    let mut settings = state.settings.lock().clone();
    if let Ok(position) = window.outer_position() {
        settings.widget_x = Some(position.x);
        settings.widget_y = Some(position.y);
    }
    if let Ok(size) = window.outer_size() {
        settings.widget_width = Some(size.width);
        settings.widget_height = Some(size.height);
    }
    state
        .db
        .lock()
        .save_settings(&settings)
        .map_err(|e| e.to_string())?;
    *state.settings.lock() = settings;
    Ok(())
}

#[tauri::command]
pub fn open_settings(app: AppHandle) -> Result<(), String> {
    open_settings_window(&app)
}

pub fn open_settings_window(app: &AppHandle) -> Result<(), String> {
    let window = app
        .get_webview_window("settings")
        .ok_or_else(|| "settings window missing".to_string())?;
    window.show().map_err(|e| e.to_string())?;
    window.set_focus().map_err(|e| e.to_string())?;
    Ok(())
}

pub fn show_widget_expanded(app: &AppHandle) -> Result<(), String> {
    let window = app
        .get_webview_window("widget")
        .ok_or_else(|| "widget window missing".to_string())?;
    window.show().map_err(|e| e.to_string())?;
    window.set_focus().map_err(|e| e.to_string())?;
    let state = app.state::<AppState>();
    let mut settings = state.settings.lock().clone();
    if !settings.expanded {
        settings.expanded = true;
        let _ = state.db.lock().save_settings(&settings);
        *state.settings.lock() = settings.clone();
        let _ = app.emit("settings-updated", settings);
    }
    *state.hidden_for_fullscreen.lock() = false;
    Ok(())
}

fn refresh_now(app: &AppHandle, state: &State<AppState>) -> Result<(), String> {
    let mut source = state.source.lock();
    crate::monitor::refresh(app, source.as_mut(), true)
}

fn apply_autostart(app: &AppHandle, enabled: bool) -> Result<(), String> {
    use tauri_plugin_autostart::ManagerExt;
    let manager = app.autolaunch();
    if enabled {
        manager.enable().map_err(|e| e.to_string())?;
    } else {
        manager.disable().map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn apply_widget_geometry(app: &AppHandle, settings: &AppSettings) {
    let Some(window) = app.get_webview_window("widget") else {
        return;
    };
    if let (Some(width), Some(height)) = (settings.widget_width, settings.widget_height) {
        let _ = window.set_size(PhysicalSize::new(width, height));
    }
    if let (Some(x), Some(y)) = (settings.widget_x, settings.widget_y) {
        let _ = window.set_position(PhysicalPosition::new(x, y));
    }
}

use tauri::Emitter;
