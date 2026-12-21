mod classify;
mod commands;
mod db;
mod devices;
mod error;
mod forecast;
mod fullscreen;
mod models;
mod monitor;
mod signal;
mod tray;

use std::sync::Arc;

use parking_lot::Mutex;
use tauri::{Emitter, Manager, WindowEvent};
use tauri_plugin_autostart::MacosLauncher;

use crate::db::Database;
use crate::devices::{create_source, DeviceSource};
use crate::models::{AppSettings, Snapshot};

pub struct AppState {
    pub db: Mutex<Database>,
    pub settings: Mutex<AppSettings>,
    pub snapshot: Mutex<Snapshot>,
    pub source: Mutex<Box<dyn DeviceSource>>,
    pub hidden_for_fullscreen: Mutex<bool>,
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            None,
        ))
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&data_dir)?;
            let database = Database::open(&db::default_db_path(data_dir))?;
            let settings = database.load_settings()?;
            if !settings.autostart {
                let _ = {
                    use tauri_plugin_autostart::ManagerExt;
                    app.autolaunch().disable()
                };
            }

            let snapshot = Snapshot {
                devices: Vec::new(),
                settings: settings.clone(),
                source: "starting".into(),
            };
            app.manage(AppState {
                db: Mutex::new(database),
                settings: Mutex::new(settings.clone()),
                snapshot: Mutex::new(snapshot),
                source: Mutex::new(create_source()),
                hidden_for_fullscreen: Mutex::new(false),
            });

            tray::setup_tray(app.handle())?;
            commands::apply_widget_geometry(app.handle(), &settings);

            if let Some(settings_window) = app.get_webview_window("settings") {
                let handle = settings_window.clone();
                settings_window.on_window_event(move |event| {
                    if let WindowEvent::CloseRequested { api, .. } = event {
                        api.prevent_close();
                        let _ = handle.hide();
                    }
                });
            }
            if let Some(widget) = app.get_webview_window("widget") {
                let handle = widget.clone();
                widget.on_window_event(move |event| match event {
                    WindowEvent::CloseRequested { api, .. } => {
                        api.prevent_close();
                        let _ = handle.hide();
                    }
                    WindowEvent::Moved(_) | WindowEvent::Resized(_) => {
                        let app = handle.app_handle().clone();
                        let state = app.state::<AppState>();
                        let _ = commands::remember_widget_bounds(app.clone(), state);
                    }
                    _ => {}
                });
            }

            monitor::start(app.handle().clone());
            let _ = app.emit("pulse-ready", ());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_snapshot,
            commands::get_settings,
            commands::save_settings,
            commands::connect_device,
            commands::disconnect_device,
            commands::customize_device,
            commands::recent_history,
            commands::set_widget_expanded,
            commands::remember_widget_bounds,
            commands::open_settings
        ])
        .build(tauri::generate_context!())
        .expect("error while building Pulse")
        .run(|app, event| {
            if let tauri::RunEvent::ExitRequested { api, code, .. } = event {
                if code.is_none() {
                    api.prevent_exit();
                    if let Some(window) = app.get_webview_window("widget") {
                        let _ = window.hide();
                    }
                }
            }
        });
}

#[allow(dead_code)]
fn _keep_arc(_: Arc<()>) {}
