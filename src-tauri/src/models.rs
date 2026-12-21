use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DeviceKind {
    Headphones,
    Mouse,
    Keyboard,
    Gamepad,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ConnectionKind {
    Bluetooth,
    Usb,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SignalQuality {
    Poor,
    Normal,
    Good,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatteryPoint {
    pub at: i64,
    pub percent: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEvent {
    pub id: i64,
    pub device_id: String,
    pub kind: String,
    pub detail: Option<String>,
    pub at: i64,
}

#[derive(Debug, Clone)]
pub struct RawDevice {
    pub id: String,
    pub name: String,
    pub kind: DeviceKind,
    pub connection: ConnectionKind,
    pub connected: bool,
    pub battery: Option<u8>,
    pub rssi: Option<i16>,
    pub address: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceView {
    pub id: String,
    pub name: String,
    pub display_name: String,
    pub custom_name: Option<String>,
    pub kind: DeviceKind,
    pub icon: String,
    pub custom_icon: Option<String>,
    pub connection: ConnectionKind,
    pub connected: bool,
    pub battery: Option<u8>,
    pub signal: Option<SignalQuality>,
    pub rssi: Option<i16>,
    pub low_battery: bool,
    pub forecast_minutes: Option<u32>,
    pub history: Vec<BatteryPoint>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VisibleFields {
    pub name: bool,
    pub icon: bool,
    pub connection: bool,
    pub battery: bool,
    pub signal: bool,
    pub status: bool,
    pub chart: bool,
    pub actions: bool,
}

impl Default for VisibleFields {
    fn default() -> Self {
        Self {
            name: true,
            icon: true,
            connection: true,
            battery: true,
            signal: true,
            status: true,
            chart: true,
            actions: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemeColors {
    pub accent: String,
    pub background: String,
    pub surface: String,
    pub text: String,
    pub muted: String,
    pub border: String,
    pub danger: String,
    pub good: String,
    pub normal: String,
    pub poor: String,
}

impl ThemeColors {
    pub fn dark() -> Self {
        Self {
            accent: "#2ee6d6".into(),
            background: "#12141a".into(),
            surface: "#1b1e27".into(),
            text: "#f4f7fb".into(),
            muted: "#9aa3b5".into(),
            border: "#2a3140".into(),
            danger: "#ff6b7a".into(),
            good: "#3ddc97".into(),
            normal: "#f0c14b".into(),
            poor: "#ff6b7a".into(),
        }
    }

    pub fn light() -> Self {
        Self {
            accent: "#0f9d90".into(),
            background: "#f4f7fb".into(),
            surface: "#ffffff".into(),
            text: "#16202b".into(),
            muted: "#5b6777".into(),
            border: "#d5deea".into(),
            danger: "#d7263d".into(),
            good: "#1f9d63".into(),
            normal: "#c48a12".into(),
            poor: "#d7263d".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub language: String,
    pub theme: String,
    pub colors: ThemeColors,
    pub autostart: bool,
    pub expanded: bool,
    pub primary_metric: String,
    pub display_layout: String,
    pub visible_fields: VisibleFields,
    pub low_battery_percent: u8,
    pub widget_x: Option<i32>,
    pub widget_y: Option<i32>,
    pub widget_width: Option<u32>,
    pub widget_height: Option<u32>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            language: default_language(),
            theme: "dark".into(),
            colors: ThemeColors::dark(),
            autostart: false,
            expanded: false,
            primary_metric: "battery".into(),
            display_layout: "list".into(),
            visible_fields: VisibleFields::default(),
            low_battery_percent: 20,
            widget_x: None,
            widget_y: None,
            widget_width: None,
            widget_height: None,
        }
    }
}

fn default_language() -> String {
    std::env::var("LANG")
        .or_else(|_| std::env::var("LC_ALL"))
        .ok()
        .filter(|v| v.to_lowercase().starts_with("uk"))
        .map(|_| "uk".into())
        .unwrap_or_else(|| "uk".into())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub devices: Vec<DeviceView>,
    pub settings: AppSettings,
    pub source: String,
}
