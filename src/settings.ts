import {
  customizeDevice,
  getSettings,
  getSnapshot,
  onDevicesUpdated,
  recentHistory,
  saveSettings,
} from "./api";
import { t } from "./i18n";
import { ICON_CHOICES } from "./icons";
import { applyTheme } from "./theme";
import type { AppSettings, DeviceView, HistoryEvent, Snapshot, ThemeColors } from "./types";
import { DARK_COLORS, LIGHT_COLORS } from "./types";

const app = document.querySelector<HTMLDivElement>("#app")!;
let snapshot: Snapshot | null = null;
let history: HistoryEvent[] = [];

function colorInput(key: keyof ThemeColors, label: string, value: string): string {
  return `<label class="color"><span>${label}</span><input type="color" data-color="${key}" value="${value}" /></label>`;
}

function fieldToggle(key: keyof AppSettings["visibleFields"], label: string, checked: boolean): string {
  return `<label class="check"><input type="checkbox" data-field="${key}" ${checked ? "checked" : ""}/> ${label}</label>`;
}

function render(): void {
  if (!snapshot) return;
  const settings = snapshot.settings;
  const language = settings.language;
  applyTheme(settings);
  document.title = `Pulse · ${t(language, "settings")}`;

  const devices = snapshot.devices
    .map((device) => deviceEditor(device, language))
    .join("");
  const events = history
    .map((event) => {
      const device = snapshot!.devices.find((item) => item.id === event.deviceId);
      const kind =
        event.kind === "connected"
          ? t(language, "eventConnected")
          : event.kind === "disconnected"
            ? t(language, "eventDisconnected")
            : t(language, "eventLowBattery");
      const when = new Date(event.at * 1000).toLocaleString(language === "uk" ? "uk-UA" : "en-US");
      return `<li><strong>${escapeHtml(device?.displayName ?? event.deviceId)}</strong> · ${kind} · ${when}</li>`;
    })
    .join("");

  app.innerHTML = `<main class="settings-shell">
    <h1>Pulse</h1>
    <section>
      <h2>${t(language, "settings")}</h2>
      <label>${t(language, "language")}
        <select data-language>
          <option value="uk" ${settings.language === "uk" ? "selected" : ""}>Українська</option>
          <option value="en" ${settings.language === "en" ? "selected" : ""}>English</option>
        </select>
      </label>
      <label>${t(language, "theme")}
        <select data-theme>
          <option value="dark" ${settings.theme === "dark" ? "selected" : ""}>${t(language, "dark")}</option>
          <option value="light" ${settings.theme === "light" ? "selected" : ""}>${t(language, "light")}</option>
        </select>
      </label>
      <label class="check"><input type="checkbox" data-autostart ${settings.autostart ? "checked" : ""}/> ${t(language, "autostart")}</label>
      <p class="muted">${t(language, "autostartHint")}</p>
    </section>
    <section>
      <h2>${t(language, "colors")}</h2>
      <div class="colors">
        ${colorInput("accent", t(language, "accent"), settings.colors.accent)}
        ${colorInput("background", t(language, "background"), settings.colors.background)}
        ${colorInput("surface", t(language, "surface"), settings.colors.surface)}
        ${colorInput("text", t(language, "text"), settings.colors.text)}
        ${colorInput("muted", t(language, "muted"), settings.colors.muted)}
        ${colorInput("border", t(language, "border"), settings.colors.border)}
        ${colorInput("danger", t(language, "danger"), settings.colors.danger)}
      </div>
      <button data-reset-colors>${t(language, "resetColors")}</button>
    </section>
    <section>
      <h2>${t(language, "fields")}</h2>
      ${fieldToggle("name", t(language, "fieldName"), settings.visibleFields.name)}
      ${fieldToggle("icon", t(language, "fieldIcon"), settings.visibleFields.icon)}
      ${fieldToggle("connection", t(language, "fieldConnection"), settings.visibleFields.connection)}
      ${fieldToggle("battery", t(language, "fieldBattery"), settings.visibleFields.battery)}
      ${fieldToggle("signal", t(language, "fieldSignal"), settings.visibleFields.signal)}
      ${fieldToggle("status", t(language, "fieldStatus"), settings.visibleFields.status)}
      ${fieldToggle("chart", t(language, "fieldChart"), settings.visibleFields.chart)}
      ${fieldToggle("actions", t(language, "fieldActions"), settings.visibleFields.actions)}
    </section>
    <section>
      <h2>${t(language, "devices")}</h2>
      ${devices || `<p class="muted">${t(language, "empty")}</p>`}
    </section>
    <section>
      <h2>${t(language, "history")}</h2>
      <ul class="history">${events || `<li class="muted">${t(language, "empty")}</li>`}</ul>
    </section>
  </main>`;
}

function deviceEditor(device: DeviceView, language: AppSettings["language"]): string {
  const options = ICON_CHOICES.map(
    (icon) => `<option value="${icon}" ${device.icon === icon ? "selected" : ""}>${icon}</option>`,
  ).join("");
  return `<form class="device-edit" data-device="${device.id}">
    <strong>${escapeHtml(device.name)}</strong>
    <label>${t(language, "customName")}<input name="customName" value="${escapeHtml(device.customName ?? "")}" /></label>
    <label>${t(language, "customIcon")}<select name="customIcon">${options}</select></label>
    <button type="submit">${t(language, "save")}</button>
  </form>`;
}

function escapeHtml(value: string): string {
  return value
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

async function persist(update: (settings: AppSettings) => void): Promise<void> {
  const latest = await getSettings();
  update(latest);
  snapshot!.settings = await saveSettings(latest);
  render();
}

app.addEventListener("change", async (event) => {
  if (!snapshot) return;
  const target = event.target as HTMLInputElement | HTMLSelectElement;
  if (target.matches("[data-language]")) {
    await persist((settings) => {
      settings.language = target.value === "en" ? "en" : "uk";
    });
  } else if (target.matches("[data-theme]")) {
    await persist((settings) => {
      settings.theme = target.value === "light" ? "light" : "dark";
      settings.colors = settings.theme === "light" ? { ...LIGHT_COLORS } : { ...DARK_COLORS };
    });
  } else if (target.matches("[data-autostart]")) {
    await persist((settings) => {
      settings.autostart = (target as HTMLInputElement).checked;
    });
  } else if (target.matches("[data-color]")) {
    const key = target.dataset.color as keyof ThemeColors;
    await persist((settings) => {
      settings.colors[key] = target.value;
    });
  } else if (target.matches("[data-field]")) {
    const key = target.dataset.field as keyof AppSettings["visibleFields"];
    await persist((settings) => {
      settings.visibleFields[key] = (target as HTMLInputElement).checked;
    });
  }
});

app.addEventListener("click", async (event) => {
  const target = event.target as HTMLElement;
  if (target.matches("[data-reset-colors]") && snapshot) {
    await persist((settings) => {
      settings.colors = settings.theme === "light" ? { ...LIGHT_COLORS } : { ...DARK_COLORS };
    });
  }
});

app.addEventListener("submit", async (event) => {
  const form = event.target as HTMLFormElement;
  if (!form.matches(".device-edit") || !snapshot) return;
  event.preventDefault();
  const data = new FormData(form);
  const customName = String(data.get("customName") ?? "").trim();
  const customIcon = String(data.get("customIcon") ?? "").trim();
  snapshot = await customizeDevice(form.dataset.device!, customName || null, customIcon || null);
  render();
});

async function boot(): Promise<void> {
  snapshot = await getSnapshot();
  history = await recentHistory();
  render();
  await onDevicesUpdated(async (next) => {
    snapshot = next;
    history = await recentHistory();
    render();
  });
}

boot().catch((error) => {
  app.innerHTML = `<pre class="error">${String(error)}</pre>`;
});
