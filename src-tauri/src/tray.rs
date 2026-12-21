use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager};

use crate::commands;
use crate::AppState;

pub fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let language = app
        .state::<AppState>()
        .settings
        .lock()
        .language
        .clone();
    let (settings_label, quit_label) = tray_labels(&language);
    let settings = MenuItem::with_id(app, "settings", settings_label, true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", quit_label, true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&settings, &quit])?;

    let mut builder = TrayIconBuilder::with_id("pulse")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .tooltip(tray_tooltip(0))
        .on_menu_event(|app, event| match event.id.as_ref() {
            "settings" => {
                let _ = commands::open_settings_window(app);
            }
            "quit" => {
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle();
                let _ = commands::show_widget_expanded(app);
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

pub fn refresh_tray_menu(app: &AppHandle) {
    let language = app.state::<AppState>().settings.lock().language.clone();
    let online = app
        .state::<AppState>()
        .snapshot
        .lock()
        .devices
        .iter()
        .filter(|device| device.connected)
        .count();
    if let Some(tray) = app.tray_by_id("pulse") {
        let _ = tray.set_tooltip(Some(tray_tooltip(online)));
    }
    let (settings_label, quit_label) = tray_labels(&language);
    if let Some(tray) = app.tray_by_id("main") {
        let _ = tray;
    }
    if let (Ok(settings), Ok(quit)) = (
        MenuItem::with_id(app, "settings", settings_label, true, None::<&str>),
        MenuItem::with_id(app, "quit", quit_label, true, None::<&str>),
    ) {
        if let Ok(menu) = Menu::with_items(app, &[&settings, &quit]) {
            if let Some(tray) = app.tray_by_id("pulse") {
                let _ = tray.set_menu(Some(menu));
            }
        }
    }
}

fn tray_labels(language: &str) -> (&'static str, &'static str) {
    if language == "en" {
        ("Settings", "Quit")
    } else {
        ("Налаштування", "Вийти")
    }
}

fn tray_tooltip(online: usize) -> String {
    format!("Pulse · {online} Online")
}
