export type DeviceKind = "headphones" | "mouse" | "keyboard" | "gamepad" | "other";
export type ConnectionKind = "bluetooth" | "usb";
export type SignalQuality = "poor" | "normal" | "good";
export type Language = "uk" | "en";
export type ThemeName = "dark" | "light";
export type PrimaryMetric = "battery" | "signal" | "connected";

export interface BatteryPoint {
  at: number;
  percent: number;
}

export interface DeviceView {
  id: string;
  name: string;
  displayName: string;
  customName: string | null;
  kind: DeviceKind;
  icon: string;
  customIcon: string | null;
  connection: ConnectionKind;
  connected: boolean;
  battery: number | null;
  signal: SignalQuality | null;
  rssi: number | null;
  lowBattery: boolean;
  forecastMinutes: number | null;
  history: BatteryPoint[];
}

export interface VisibleFields {
  name: boolean;
  icon: boolean;
  connection: boolean;
  battery: boolean;
  signal: boolean;
  status: boolean;
  chart: boolean;
  actions: boolean;
}

export interface ThemeColors {
  accent: string;
  background: string;
  surface: string;
  text: string;
  muted: string;
  border: string;
  danger: string;
  good: string;
  normal: string;
  poor: string;
}

export interface AppSettings {
  language: Language;
  theme: ThemeName;
  colors: ThemeColors;
  autostart: boolean;
  expanded: boolean;
  primaryMetric: PrimaryMetric;
  displayLayout: string;
  visibleFields: VisibleFields;
  lowBatteryPercent: number;
  widgetX: number | null;
  widgetY: number | null;
  widgetWidth: number | null;
  widgetHeight: number | null;
}

export interface Snapshot {
  devices: DeviceView[];
  settings: AppSettings;
  source: string;
}

export interface HistoryEvent {
  id: number;
  deviceId: string;
  kind: string;
  detail: string | null;
  at: number;
}

export const DARK_COLORS: ThemeColors = {
  accent: "#2ee6d6",
  background: "#12141a",
  surface: "#1b1e27",
  text: "#f4f7fb",
  muted: "#9aa3b5",
  border: "#2a3140",
  danger: "#ff6b7a",
  good: "#3ddc97",
  normal: "#f0c14b",
  poor: "#ff6b7a",
};

export const LIGHT_COLORS: ThemeColors = {
  accent: "#0f9d90",
  background: "#f4f7fb",
  surface: "#ffffff",
  text: "#16202b",
  muted: "#5b6777",
  border: "#d5deea",
  danger: "#d7263d",
  good: "#1f9d63",
  normal: "#c48a12",
  poor: "#d7263d",
};
