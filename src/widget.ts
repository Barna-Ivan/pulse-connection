import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  connectDevice,
  disconnectDevice,
  getSnapshot,
  onDevicesUpdated,
  onSettingsUpdated,
  openSettings,
  setWidgetExpanded,
} from "./api";
import { formatForecast, t } from "./i18n";
import { iconSvg } from "./icons";
import { resolveLayout } from "./layout";
import { applyTheme } from "./theme";
import type { DeviceView, PrimaryMetric, Snapshot } from "./types";

const app = document.querySelector<HTMLDivElement>("#app")!;
let snapshot: Snapshot | null = null;
let offlineOpen = false;

const ACTION_ICONS = {
  expand:
    '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M9 4H4v5M15 4h5v5M9 20H4v-5M20 15v5h-5"/></svg>',
  collapse:
    '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M9 9H4V4M15 9h5V4M9 15H4v5M20 15v5h-5"/></svg>',
  settings:
    '<svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="3"/><path d="M12 3.5v2.2M12 18.3v2.2M4.8 7.2l1.9 1.1M17.3 15.7l1.9 1.1M4.8 16.8l1.9-1.1M17.3 8.3l1.9-1.1"/></svg>',
  hide: '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M5 12h14"/></svg>',
  chevron: '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 9l6 6 6-6"/></svg>',
};

function metricLabel(device: DeviceView, metric: PrimaryMetric, language: Snapshot["settings"]["language"]): string {
  if (metric === "signal") {
    return device.signal ? t(language, device.signal) : t(language, "unknown");
  }
  if (metric === "connected") {
    return device.connected ? "Online" : "Offline";
  }
  return device.battery == null ? t(language, "unknown") : `${device.battery}%`;
}

function sparkline(device: DeviceView): string {
  if (device.history.length < 2) {
    return "";
  }
  const width = 64;
  const height = 16;
  const points = device.history
    .map((point, index) => {
      const x = (index / (device.history.length - 1)) * width;
      const y = height - (point.percent / 100) * height;
      return `${x.toFixed(1)},${y.toFixed(1)}`;
    })
    .join(" ");
  return `<svg class="spark" viewBox="0 0 ${width} ${height}" aria-hidden="true"><polyline points="${points}" /></svg>`;
}

function batteryMeter(device: DeviceView): string {
  if (device.battery == null) return "";
  const width = Math.max(0, Math.min(100, device.battery));
  return `<div class="meter" aria-hidden="true"><span style="width:${width}%"></span></div>`;
}

function renderDevice(device: DeviceView, expanded: boolean): string {
  if (!snapshot) return "";
  const { settings } = snapshot;
  const language = settings.language;
  const fields = settings.visibleFields;
  const compactMetric = metricLabel(device, settings.primaryMetric, language);
  const compactClass =
    settings.primaryMetric === "signal" && device.signal
      ? `metric signal-${device.signal}`
      : "metric";
  const icon = fields.icon || !expanded ? `<span class="icon">${iconSvg(device.icon)}</span>` : "";
  const name = fields.name || !expanded ? `<span class="name">${escapeHtml(device.displayName)}</span>` : "";
  const connection = expanded && fields.connection
    ? `<span class="chip">${device.connection === "usb" ? "USB" : "Bluetooth"}</span>`
    : "";
  const battery = expanded && fields.battery
    ? `<span class="meta">${device.battery == null ? t(language, "unknown") : `${device.battery}%`}</span>`
    : "";
  const signal = expanded && fields.signal
    ? `<span class="meta signal-${device.signal ?? "none"}">${device.signal ? t(language, device.signal) : t(language, "unknown")}</span>`
    : "";
  const status = expanded && fields.status
    ? `<span class="status ${device.connected ? "on" : "off"}">${device.connected ? "Online" : "Offline"}</span>`
    : "";
  const chart = expanded && fields.chart ? sparkline(device) : "";
  const actions = expanded && fields.actions
    ? `<button class="ghost" data-action="${device.connected ? "disconnect" : "connect"}" data-id="${device.id}">${
        device.connected ? t(language, "disconnect") : t(language, "connect")
      }</button>`
    : "";
  const warning = device.lowBattery
    ? `<div class="warn">${t(language, "lowBattery")}${
        device.forecastMinutes ? ` · ${formatForecast(language, device.forecastMinutes)}` : ""
      }</div>`
    : device.forecastMinutes && expanded
      ? `<div class="forecast">${formatForecast(language, device.forecastMinutes)}</div>`
      : "";
  const showMeter =
    device.battery != null && !expanded && settings.primaryMetric === "battery";

  return `<article class="device ${device.connected ? "" : "is-offline"} ${device.lowBattery ? "is-low" : ""} ${actions ? "has-actions" : ""}">
    ${icon || `<span></span>`}
    <div class="device-main">
      <div class="titleline">${name}${expanded ? "" : `<strong class="${compactClass}">${compactMetric}</strong>`}</div>
      ${showMeter ? batteryMeter(device) : ""}
      ${expanded ? `<div class="meta-line">${connection}${battery}${signal}${status}</div>${chart}` : ""}
      ${warning}
    </div>
    ${actions}
  </article>`;
}

function titleButton(kind: "expand" | "collapse" | "settings" | "hide", label: string, attr: string): string {
  return `<button class="icon-btn" ${attr} title="${label}" aria-label="${label}">${ACTION_ICONS[kind]}<span class="btn-label">${label}</span></button>`;
}

function render(): void {
  const previousScroll = app.querySelector<HTMLElement>(".widget-scroll")?.scrollTop ?? 0;
  if (!snapshot) {
    app.innerHTML = `<div class="shell"><p class="muted empty">Pulse</p></div>`;
    return;
  }
  applyTheme(snapshot.settings);
  resolveLayout(snapshot.settings.displayLayout);
  const language = snapshot.settings.language;
  const expanded = snapshot.settings.expanded;
  const online = snapshot.devices.filter((device) => device.connected);
  const offline = snapshot.devices.filter((device) => !device.connected);
  const metrics: PrimaryMetric[] = ["battery", "signal", "connected"];
  const metricButtons = metrics
    .map((metric) => {
      const label =
        metric === "battery"
          ? t(language, "battery")
          : metric === "signal"
            ? t(language, "signal")
            : t(language, "connectedNow");
      const active = snapshot!.settings.primaryMetric === metric;
      return `<button class="metric-btn ${active ? "active" : ""}" data-metric="${metric}" aria-pressed="${active}">${label}</button>`;
    })
    .join("");

  app.innerHTML = `<div class="shell ${expanded ? "expanded" : "compact"}">
    <header class="titlebar" data-tauri-drag-region>
      <div class="brand" data-tauri-drag-region>
        <img src="/pulse-icon.png" alt="" />
        <span data-tauri-drag-region>Pulse</span>
      </div>
      <div class="title-actions">
        ${titleButton(expanded ? "collapse" : "expand", expanded ? t(language, "collapse") : t(language, "expand"), "data-expand")}
        ${titleButton("settings", t(language, "settings"), "data-settings")}
        ${titleButton("hide", t(language, "hide"), "data-hide")}
      </div>
    </header>
    <div class="widget-scroll">
      <div class="metrics" role="group">${metricButtons}</div>
      ${snapshot.source === "mock" ? `<p class="hint">${t(language, "sourceMock")}</p>` : ""}
      <section class="list">
        ${online.length ? online.map((device) => renderDevice(device, expanded)).join("") : `<p class="empty">${t(language, "empty")}</p>`}
      </section>
      <section class="offline">
        <button class="offline-toggle" data-offline aria-expanded="${offlineOpen}">
          <span>Offline (${offline.length})</span>
          ${ACTION_ICONS.chevron}
        </button>
        <div class="offline-list ${offlineOpen ? "open" : ""}">
          ${offline.map((device) => renderDevice(device, expanded)).join("")}
        </div>
      </section>
    </div>
  </div>`;

  const scroller = app.querySelector<HTMLElement>(".widget-scroll");
  if (scroller) scroller.scrollTop = previousScroll;
}

function escapeHtml(value: string): string {
  return value
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

app.addEventListener("click", async (event) => {
  const target = event.target as HTMLElement;
  if (!snapshot) return;
  if (target.closest("[data-expand]")) {
    const settings = await setWidgetExpanded(!snapshot.settings.expanded);
    snapshot.settings = settings;
    render();
    return;
  }
  if (target.closest("[data-settings]")) {
    await openSettings();
    return;
  }
  if (target.closest("[data-hide]")) {
    await getCurrentWindow().hide();
    return;
  }
  if (target.closest("[data-offline]")) {
    offlineOpen = !offlineOpen;
    render();
    return;
  }
  const metric = target.closest<HTMLElement>("[data-metric]")?.dataset.metric as PrimaryMetric | undefined;
  if (metric) {
    snapshot.settings.primaryMetric = metric;
    const { saveSettings } = await import("./api");
    snapshot.settings = await saveSettings(snapshot.settings);
    render();
    return;
  }
  const actionBtn = target.closest<HTMLButtonElement>("[data-action]");
  if (actionBtn) {
    const id = actionBtn.dataset.id!;
    actionBtn.disabled = true;
    try {
      snapshot =
        actionBtn.dataset.action === "connect" ? await connectDevice(id) : await disconnectDevice(id);
      render();
    } catch (error) {
      actionBtn.disabled = false;
      console.error(error);
    }
  }
});

async function boot(): Promise<void> {
  snapshot = await getSnapshot();
  render();
  await onDevicesUpdated((next) => {
    snapshot = next;
    render();
  });
  await onSettingsUpdated((settings) => {
    if (!snapshot) return;
    snapshot.settings = settings;
    render();
  });
}

boot().catch((error) => {
  app.innerHTML = `<pre class="error">${String(error)}</pre>`;
});
