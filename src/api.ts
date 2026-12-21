import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { AppSettings, HistoryEvent, Snapshot } from "./types";

export function getSnapshot(): Promise<Snapshot> {
  return invoke("get_snapshot");
}

export function getSettings(): Promise<AppSettings> {
  return invoke("get_settings");
}

export function saveSettings(settings: AppSettings): Promise<AppSettings> {
  return invoke("save_settings", { settings });
}

export function connectDevice(id: string): Promise<Snapshot> {
  return invoke("connect_device", { id });
}

export function disconnectDevice(id: string): Promise<Snapshot> {
  return invoke("disconnect_device", { id });
}

export function customizeDevice(
  id: string,
  customName: string | null,
  customIcon: string | null,
): Promise<Snapshot> {
  return invoke("customize_device", { id, customName, customIcon });
}

export function recentHistory(): Promise<HistoryEvent[]> {
  return invoke("recent_history");
}

export function setWidgetExpanded(expanded: boolean): Promise<AppSettings> {
  return invoke("set_widget_expanded", { expanded });
}

export function openSettings(): Promise<void> {
  return invoke("open_settings");
}

export function onDevicesUpdated(handler: (snapshot: Snapshot) => void): Promise<UnlistenFn> {
  return listen<Snapshot>("devices-updated", (event) => handler(event.payload));
}

export function onSettingsUpdated(handler: (settings: AppSettings) => void): Promise<UnlistenFn> {
  return listen<AppSettings>("settings-updated", (event) => handler(event.payload));
}
