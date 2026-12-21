use std::path::{Path, PathBuf};

use rusqlite::{params, Connection, OptionalExtension};

use crate::error::Result;
use crate::models::{
    AppSettings, BatteryPoint, ConnectionKind, DeviceKind, DeviceView, HistoryEvent, RawDevice,
};

pub struct Database {
    conn: Connection,
}

impl Database {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        let db = Self { conn };
        db.migrate()?;
        Ok(db)
    }

    pub fn open_in_dir(dir: &Path) -> Result<Self> {
        Self::open(&dir.join("pulse.sqlite"))
    }

    fn migrate(&self) -> Result<()> {
        self.conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS settings (
              key TEXT PRIMARY KEY,
              value TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS devices (
              id TEXT PRIMARY KEY,
              name TEXT NOT NULL,
              custom_name TEXT,
              custom_icon TEXT,
              kind TEXT NOT NULL,
              connection TEXT NOT NULL,
              connected INTEGER NOT NULL DEFAULT 0,
              battery INTEGER,
              rssi INTEGER,
              last_seen INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS events (
              id INTEGER PRIMARY KEY AUTOINCREMENT,
              device_id TEXT NOT NULL,
              kind TEXT NOT NULL,
              detail TEXT,
              created_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS battery_samples (
              id INTEGER PRIMARY KEY AUTOINCREMENT,
              device_id TEXT NOT NULL,
              percent INTEGER NOT NULL,
              created_at INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_events_device ON events(device_id, created_at);
            CREATE INDEX IF NOT EXISTS idx_battery_device ON battery_samples(device_id, created_at);
            "#,
        )?;
        Ok(())
    }

    pub fn load_settings(&self) -> Result<AppSettings> {
        let raw: Option<String> = self
            .conn
            .query_row(
                "SELECT value FROM settings WHERE key = 'app'",
                [],
                |row| row.get(0),
            )
            .optional()?;
        match raw {
            Some(json) => {
                let mut settings: AppSettings = serde_json::from_str(&json)?;
                if settings.display_layout.is_empty() {
                    settings.display_layout = "list".into();
                }
                Ok(settings)
            }
            None => {
                let settings = AppSettings::default();
                self.save_settings(&settings)?;
                Ok(settings)
            }
        }
    }

    pub fn save_settings(&self, settings: &AppSettings) -> Result<()> {
        let json = serde_json::to_string(settings)?;
        self.conn.execute(
            "INSERT INTO settings(key, value) VALUES('app', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![json],
        )?;
        Ok(())
    }

    pub fn upsert_raw(&self, device: &RawDevice, now: i64) -> Result<Option<bool>> {
        let previous: Option<i64> = self
            .conn
            .query_row(
                "SELECT connected FROM devices WHERE id = ?1",
                params![device.id],
                |row| row.get(0),
            )
            .optional()?;
        self.conn.execute(
            r#"
            INSERT INTO devices(id, name, kind, connection, connected, battery, rssi, last_seen)
            VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
            ON CONFLICT(id) DO UPDATE SET
              name = excluded.name,
              kind = excluded.kind,
              connection = excluded.connection,
              connected = excluded.connected,
              battery = COALESCE(excluded.battery, devices.battery),
              rssi = COALESCE(excluded.rssi, devices.rssi),
              last_seen = excluded.last_seen
            "#,
            params![
                device.id,
                device.name,
                kind_to_str(device.kind),
                connection_to_str(device.connection),
                device.connected as i64,
                device.battery.map(|v| v as i64),
                device.rssi.map(|v| v as i64),
                now
            ],
        )?;
        Ok(previous.map(|v| v != 0))
    }

    pub fn mark_missing_offline(&self, seen_ids: &[String], now: i64) -> Result<Vec<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id FROM devices WHERE connected = 1")?;
        let connected: Vec<String> = stmt
            .query_map([], |row| row.get(0))?
            .filter_map(|r| r.ok())
            .collect();
        let mut went_offline = Vec::new();
        for id in connected {
            if !seen_ids.iter().any(|seen| seen == &id) {
                self.conn.execute(
                    "UPDATE devices SET connected = 0, last_seen = ?1 WHERE id = ?2",
                    params![now, id],
                )?;
                went_offline.push(id);
            }
        }
        Ok(went_offline)
    }

    pub fn set_customization(
        &self,
        id: &str,
        custom_name: Option<String>,
        custom_icon: Option<String>,
    ) -> Result<()> {
        self.conn.execute(
            "UPDATE devices SET custom_name = ?1, custom_icon = ?2 WHERE id = ?3",
            params![custom_name, custom_icon, id],
        )?;
        Ok(())
    }

    pub fn record_event(&self, device_id: &str, kind: &str, detail: Option<&str>, at: i64) -> Result<()> {
        self.conn.execute(
            "INSERT INTO events(device_id, kind, detail, created_at) VALUES(?1, ?2, ?3, ?4)",
            params![device_id, kind, detail, at],
        )?;
        Ok(())
    }

    pub fn record_battery(&self, device_id: &str, percent: u8, at: i64) -> Result<()> {
        let last: Option<(i64, i64)> = self
            .conn
            .query_row(
                "SELECT percent, created_at FROM battery_samples WHERE device_id = ?1 ORDER BY created_at DESC LIMIT 1",
                params![device_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        if let Some((prev, prev_at)) = last {
            if prev == percent as i64 && at - prev_at < 25 {
                return Ok(());
            }
        }
        self.conn.execute(
            "INSERT INTO battery_samples(device_id, percent, created_at) VALUES(?1, ?2, ?3)",
            params![device_id, percent as i64, at],
        )?;
        Ok(())
    }

    pub fn battery_history(&self, device_id: &str, limit: usize) -> Result<Vec<BatteryPoint>> {
        let mut stmt = self.conn.prepare(
            "SELECT created_at, percent FROM battery_samples WHERE device_id = ?1 ORDER BY created_at DESC LIMIT ?2",
        )?;
        let mut rows: Vec<BatteryPoint> = stmt
            .query_map(params![device_id, limit as i64], |row| {
                Ok(BatteryPoint {
                    at: row.get(0)?,
                    percent: row.get::<_, i64>(1)? as u8,
                })
            })?
            .filter_map(|r| r.ok())
            .collect();
        rows.reverse();
        Ok(rows)
    }

    pub fn battery_samples_since(&self, device_id: &str, since: i64) -> Result<Vec<(i64, u8)>> {
        let mut stmt = self.conn.prepare(
            "SELECT created_at, percent FROM battery_samples WHERE device_id = ?1 AND created_at >= ?2 ORDER BY created_at ASC",
        )?;
        let rows = stmt
            .query_map(params![device_id, since], |row| {
                Ok((row.get(0)?, row.get::<_, i64>(1)? as u8))
            })?
            .filter_map(|r| r.ok())
            .collect();
        Ok(rows)
    }

    pub fn recent_events(&self, limit: usize) -> Result<Vec<HistoryEvent>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, device_id, kind, detail, created_at FROM events ORDER BY created_at DESC LIMIT ?1",
        )?;
        let rows = stmt
            .query_map(params![limit as i64], |row| {
                Ok(HistoryEvent {
                    id: row.get(0)?,
                    device_id: row.get(1)?,
                    kind: row.get(2)?,
                    detail: row.get(3)?,
                    at: row.get(4)?,
                })
            })?
            .filter_map(|r| r.ok())
            .collect();
        Ok(rows)
    }

    pub fn load_devices(&self) -> Result<Vec<StoredDevice>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, custom_name, custom_icon, kind, connection, connected, battery, rssi FROM devices",
        )?;
        let rows = stmt
            .query_map([], |row| {
                Ok(StoredDevice {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    custom_name: row.get(2)?,
                    custom_icon: row.get(3)?,
                    kind: kind_from_str(&row.get::<_, String>(4)?),
                    connection: connection_from_str(&row.get::<_, String>(5)?),
                    connected: row.get::<_, i64>(6)? != 0,
                    battery: row.get::<_, Option<i64>>(7)?.map(|v| v as u8),
                    rssi: row.get::<_, Option<i64>>(8)?.map(|v| v as i16),
                })
            })?
            .filter_map(|r| r.ok())
            .collect();
        Ok(rows)
    }

    pub fn prune_old_samples(&self, older_than: i64) -> Result<()> {
        self.conn.execute(
            "DELETE FROM battery_samples WHERE created_at < ?1",
            params![older_than],
        )?;
        self.conn.execute(
            "DELETE FROM events WHERE created_at < ?1",
            params![older_than],
        )?;
        Ok(())
    }
}

#[derive(Debug, Clone)]
pub struct StoredDevice {
    pub id: String,
    pub name: String,
    pub custom_name: Option<String>,
    pub custom_icon: Option<String>,
    pub kind: DeviceKind,
    pub connection: ConnectionKind,
    pub connected: bool,
    pub battery: Option<u8>,
    pub rssi: Option<i16>,
}

pub fn default_db_path(app_data: PathBuf) -> PathBuf {
    app_data.join("pulse.sqlite")
}

fn kind_to_str(kind: DeviceKind) -> &'static str {
    match kind {
        DeviceKind::Headphones => "headphones",
        DeviceKind::Mouse => "mouse",
        DeviceKind::Keyboard => "keyboard",
        DeviceKind::Gamepad => "gamepad",
        DeviceKind::Other => "other",
    }
}

fn kind_from_str(value: &str) -> DeviceKind {
    match value {
        "headphones" => DeviceKind::Headphones,
        "mouse" => DeviceKind::Mouse,
        "keyboard" => DeviceKind::Keyboard,
        "gamepad" => DeviceKind::Gamepad,
        _ => DeviceKind::Other,
    }
}

fn connection_to_str(kind: ConnectionKind) -> &'static str {
    match kind {
        ConnectionKind::Bluetooth => "bluetooth",
        ConnectionKind::Usb => "usb",
    }
}

fn connection_from_str(value: &str) -> ConnectionKind {
    match value {
        "usb" => ConnectionKind::Usb,
        _ => ConnectionKind::Bluetooth,
    }
}

pub fn to_view(
    stored: &StoredDevice,
    history: Vec<BatteryPoint>,
    forecast_minutes: Option<u32>,
    low_threshold: u8,
) -> DeviceView {
    let display_name = stored
        .custom_name
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| stored.name.clone());
    let icon = stored
        .custom_icon
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| crate::classify::default_icon(stored.kind).to_string());
    DeviceView {
        id: stored.id.clone(),
        name: stored.name.clone(),
        display_name,
        custom_name: stored.custom_name.clone(),
        kind: stored.kind,
        icon,
        custom_icon: stored.custom_icon.clone(),
        connection: stored.connection,
        connected: stored.connected,
        battery: stored.battery,
        signal: crate::signal::resolve_signal(stored.connection, stored.connected, stored.rssi),
        rssi: stored.rssi,
        low_battery: stored.connected && crate::forecast::is_low(stored.battery, low_threshold),
        forecast_minutes,
        history,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{ConnectionKind, DeviceKind, RawDevice};

    #[test]
    fn stores_settings_history_and_offline_transition() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::open_in_dir(dir.path()).unwrap();
        let mut settings = db.load_settings().unwrap();
        assert!(!settings.autostart);
        assert_eq!(settings.display_layout, "list");
        settings.language = "en".into();
        db.save_settings(&settings).unwrap();
        assert_eq!(db.load_settings().unwrap().language, "en");

        let device = RawDevice {
            id: "bt:AABBCCDDEEFF".into(),
            name: "Test Headset".into(),
            kind: DeviceKind::Headphones,
            connection: ConnectionKind::Bluetooth,
            connected: true,
            battery: Some(18),
            rssi: Some(-70),
            address: Some(1),
        };
        assert_eq!(db.upsert_raw(&device, 100).unwrap(), None);
        db.record_battery(&device.id, 18, 100).unwrap();
        db.record_event(&device.id, "connected", None, 100).unwrap();
        let gone = db.mark_missing_offline(&[], 130).unwrap();
        assert_eq!(gone, vec![device.id.clone()]);
        let stored = db.load_devices().unwrap();
        assert_eq!(stored.len(), 1);
        assert!(!stored[0].connected);
        assert_eq!(db.battery_history(&device.id, 10).unwrap()[0].percent, 18);
        assert_eq!(db.recent_events(5).unwrap()[0].kind, "connected");
    }
}
