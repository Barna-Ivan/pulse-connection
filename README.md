# Pulse

Windows desktop widget for wireless devices: Bluetooth headsets, mice, keyboards, PlayStation and Xbox controllers, and USB dongles.

Pulse lives in the tray and as a compact desktop list. It shows battery, signal quality (`погано` / `нормально` / `добре`, or `poor` / `normal` / `good`), and whether a device is Online. History is stored locally in SQLite. There is no cloud.

## Version 1

- Tray icon and desktop widget
- Tray click opens the widget expanded; tray menu has Settings and Quit
- Compact list that can expand, drag, and resize
- Widget hides while a fullscreen app is in front; the tray stays
- Main widget metric: battery, signal, or who is connected
- Dark theme by default, light theme, custom accent and colors
- Expanded view can toggle name, icon, connection type, battery, signal, status, short chart, and connect/disconnect
- Automatic device list; active devices on top; Offline collapsed by default
- Low-battery warning and remaining-time forecast
- Custom device names and icons
- Battery and status refresh every 30 seconds; connect and disconnect follow system events
- Ukrainian and English
- Optional Windows autostart, off by default

Not in this version: reminders, history export, config import/export, selected-devices-only mode, extra display layouts. The layout registry is in `src/layout` so later layouts can be added without changing device collection.

Untranslated terms: Online, Offline, Bluetooth, USB, Pulse, CSV, Windows, Linux, macOS.

UI work follows the project skill at `.cursor/skills/anti-ui-slop/`.

## Develop

Windows is the target. Install [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/), then:

```bash
npm install
npm run tauri dev
```

Linux and macOS device backends are not in version 1. On Linux the app uses demo devices so the widget, settings, SQLite history, themes, and languages can be exercised. Set `PULSE_MOCK=1` to force demo devices on Windows.

```bash
npm run build
cd src-tauri && cargo test
```

SQLite lives in the app data folder (`pulse.sqlite`).

## Windows check still needed

Real Bluetooth/USB enumeration, GATT and PnP battery, RSSI, connect/disconnect, tray click, autostart, and hide-on-fullscreen need a Windows machine with paired devices.
