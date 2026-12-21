use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, Manager};

use crate::db;
use crate::devices::{self, DeviceSource};
use crate::models::Snapshot;
use crate::AppState;

const BATTERY_EVERY: Duration = Duration::from_secs(30);
const POLL_EVERY: Duration = Duration::from_secs(2);

pub fn start(app: AppHandle) {
    let (tx, rx) = mpsc::channel();
    devices::start_watchers(tx.clone());
    let monitor_app = app.clone();
    std::thread::Builder::new()
        .name("pulse-monitor".into())
        .spawn(move || {
            let mut source = devices::create_source();
            let mut last_battery = Instant::now() - BATTERY_EVERY;
            loop {
                let refresh_battery = last_battery.elapsed() >= BATTERY_EVERY;
                if refresh_battery {
                    last_battery = Instant::now();
                }
                if let Err(err) = refresh(&monitor_app, source.as_mut(), refresh_battery) {
                    eprintln!("pulse monitor: {err}");
                }
                match rx.recv_timeout(POLL_EVERY) {
                    Ok(()) | Err(RecvTimeoutError::Timeout) => {
                        while rx.try_recv().is_ok() {}
                    }
                    Err(RecvTimeoutError::Disconnected) => break,
                }
            }
        })
        .ok();

    std::thread::Builder::new()
        .name("pulse-fullscreen".into())
        .spawn(move || loop {
            apply_fullscreen_policy(&app);
            std::thread::sleep(Duration::from_millis(800));
        })
        .ok();
}

pub fn refresh(app: &AppHandle, source: &mut dyn DeviceSource, refresh_battery: bool) -> Result<(), String> {
    let now = chrono::Utc::now().timestamp();
    let raw = source.list(refresh_battery);
    let state = app.state::<AppState>();
    let snapshot = {
        let db = state.db.lock();
        let settings = state.settings.lock().clone();
        let seen: Vec<String> = raw.iter().map(|d| d.id.clone()).collect();
        for device in &raw {
            let previous = db.upsert_raw(device, now).map_err(|e| e.to_string())?;
            match previous {
                None if device.connected => {
                    db.record_event(&device.id, "connected", None, now)
                        .map_err(|e| e.to_string())?;
                }
                Some(false) if device.connected => {
                    db.record_event(&device.id, "connected", None, now)
                        .map_err(|e| e.to_string())?;
                }
                Some(true) if !device.connected => {
                    db.record_event(&device.id, "disconnected", None, now)
                        .map_err(|e| e.to_string())?;
                }
                _ => {}
            }
            if refresh_battery {
                if let Some(percent) = device.battery {
                    db.record_battery(&device.id, percent, now)
                        .map_err(|e| e.to_string())?;
                    if device.connected && crate::forecast::is_low(Some(percent), settings.low_battery_percent)
                    {
                        db.record_event(
                            &device.id,
                            "low_battery",
                            Some(&percent.to_string()),
                            now,
                        )
                        .map_err(|e| e.to_string())?;
                    }
                }
            }
        }
        for id in db
            .mark_missing_offline(&seen, now)
            .map_err(|e| e.to_string())?
        {
            db.record_event(&id, "disconnected", None, now)
                .map_err(|e| e.to_string())?;
        }
        if refresh_battery {
            let _ = db.prune_old_samples(now - 14 * 24 * 3600);
        }
        build_snapshot(&db, &settings, source.name())?
    };
    *state.snapshot.lock() = snapshot.clone();
    let tray_app = app.clone();
    let _ = app.run_on_main_thread(move || {
        crate::tray::refresh_tray_menu(&tray_app);
    });
    let _ = app.emit("devices-updated", snapshot);
    Ok(())
}

fn build_snapshot(
    database: &db::Database,
    settings: &crate::models::AppSettings,
    source: &str,
) -> Result<Snapshot, String> {
    let now = chrono::Utc::now().timestamp();
    let mut devices = Vec::new();
    for stored in database.load_devices().map_err(|e| e.to_string())? {
        let history = database
            .battery_history(&stored.id, 24)
            .map_err(|e| e.to_string())?;
        let samples = database
            .battery_samples_since(&stored.id, now - 6 * 3600)
            .map_err(|e| e.to_string())?;
        let forecast = if stored.connected {
            crate::forecast::remaining_minutes(&samples)
        } else {
            None
        };
        devices.push(db::to_view(
            &stored,
            history,
            forecast,
            settings.low_battery_percent,
        ));
    }
    devices.sort_by(|a, b| {
        b.connected
            .cmp(&a.connected)
            .then_with(|| a.display_name.to_lowercase().cmp(&b.display_name.to_lowercase()))
    });
    Ok(Snapshot {
        devices,
        settings: settings.clone(),
        source: source.into(),
    })
}

fn apply_fullscreen_policy(app: &AppHandle) {
    let Some(widget) = app.get_webview_window("widget") else {
        return;
    };
    let fullscreen = crate::fullscreen::foreground_is_fullscreen();
    if fullscreen {
        if widget.is_visible().unwrap_or(false) {
            let _ = widget.hide();
            *app.state::<AppState>().hidden_for_fullscreen.lock() = true;
        }
    } else if *app.state::<AppState>().hidden_for_fullscreen.lock() {
        let _ = widget.show();
        *app.state::<AppState>().hidden_for_fullscreen.lock() = false;
    }
}
