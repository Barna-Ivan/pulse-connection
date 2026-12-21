import type { AppSettings, ThemeColors } from "./types";
import { DARK_COLORS, LIGHT_COLORS } from "./types";

export function colorsFor(settings: AppSettings): ThemeColors {
  return settings.colors ?? (settings.theme === "light" ? LIGHT_COLORS : DARK_COLORS);
}

export function applyTheme(settings: AppSettings): void {
  const colors = colorsFor(settings);
  const root = document.documentElement;
  root.dataset.theme = settings.theme;
  root.lang = settings.language;
  root.style.colorScheme = settings.theme === "light" ? "light" : "dark";
  root.style.setProperty("--accent", colors.accent);
  root.style.setProperty("--bg", colors.background);
  root.style.setProperty("--surface", colors.surface);
  root.style.setProperty("--text", colors.text);
  root.style.setProperty("--muted", colors.muted);
  root.style.setProperty("--border", colors.border);
  root.style.setProperty("--danger", colors.danger);
  root.style.setProperty("--good", colors.good);
  root.style.setProperty("--normal", colors.normal);
  root.style.setProperty("--poor", colors.poor);
}
