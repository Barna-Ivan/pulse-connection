import type { Language } from "./types";

const KEEP = ["Online", "Offline", "Bluetooth", "USB", "Pulse", "CSV", "Windows", "Linux", "macOS"];

const uk = {
  settings: "Налаштування",
  quit: "Вийти",
  expand: "Розгорнути",
  collapse: "Згорнути",
  battery: "Заряд",
  signal: "Сигнал",
  connectedNow: "Підключені",
  poor: "погано",
  normal: "нормально",
  good: "добре",
  connect: "Підключити",
  disconnect: "Відключити",
  empty: "Немає пристроїв",
  language: "Мова",
  theme: "Тема",
  dark: "Темна",
  light: "Світла",
  accent: "Акцент",
  background: "Тло",
  surface: "Картки",
  text: "Текст",
  muted: "Другорядний текст",
  border: "Рамки",
  danger: "Попередження",
  autostart: "Автозапуск разом із Windows",
  autostartHint: "Вимкнено за замовчуванням.",
  fields: "Що показувати",
  fieldName: "Назва",
  fieldIcon: "Іконка",
  fieldConnection: "Тип підключення",
  fieldBattery: "Заряд",
  fieldSignal: "Сигнал",
  fieldStatus: "Статус",
  fieldChart: "Короткий графік",
  fieldActions: "Кнопки підключити і відключити",
  customName: "Своя назва",
  customIcon: "Своя іконка",
  save: "Зберегти",
  lowBattery: "Низький заряд",
  forecast: "Вистачить приблизно на",
  minutes: "хв",
  hours: "год",
  history: "Історія",
  eventConnected: "підключено",
  eventDisconnected: "відключено",
  eventLowBattery: "низький заряд",
  sourceMock: "Демо-дані: ця збірка не читає Bluetooth Windows.",
  hide: "Сховати",
  colors: "Кольори",
  resetColors: "Скинути кольори теми",
  devices: "Пристрої",
  unknown: "немає даних",
};

const en: typeof uk = {
  settings: "Settings",
  quit: "Quit",
  expand: "Expand",
  collapse: "Collapse",
  battery: "Battery",
  signal: "Signal",
  connectedNow: "Connected",
  poor: "poor",
  normal: "normal",
  good: "good",
  connect: "Connect",
  disconnect: "Disconnect",
  empty: "No devices",
  language: "Language",
  theme: "Theme",
  dark: "Dark",
  light: "Light",
  accent: "Accent",
  background: "Background",
  surface: "Cards",
  text: "Text",
  muted: "Muted text",
  border: "Borders",
  danger: "Warning",
  autostart: "Start with Windows",
  autostartHint: "Off by default.",
  fields: "Visible fields",
  fieldName: "Name",
  fieldIcon: "Icon",
  fieldConnection: "Connection type",
  fieldBattery: "Battery",
  fieldSignal: "Signal",
  fieldStatus: "Status",
  fieldChart: "Short chart",
  fieldActions: "Connect and disconnect buttons",
  customName: "Custom name",
  customIcon: "Custom icon",
  save: "Save",
  lowBattery: "Low battery",
  forecast: "About",
  minutes: "min",
  hours: "h",
  history: "History",
  eventConnected: "connected",
  eventDisconnected: "disconnected",
  eventLowBattery: "low battery",
  sourceMock: "Demo data: this build does not read Windows Bluetooth.",
  hide: "Hide",
  colors: "Colors",
  resetColors: "Reset theme colors",
  devices: "Devices",
  unknown: "no data",
};

const tables: Record<Language, typeof uk> = { uk, en };

export function t(language: Language, key: keyof typeof uk): string {
  return tables[language][key];
}

export function keptTerms(): string[] {
  return KEEP;
}

export function formatForecast(language: Language, minutes: number): string {
  if (minutes >= 90) {
    const hours = Math.round(minutes / 60);
    return `${t(language, "forecast")} ${hours} ${t(language, "hours")}`;
  }
  return `${t(language, "forecast")} ${minutes} ${t(language, "minutes")}`;
}
