const ICONS: Record<string, string> = {
  headphones:
    '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 13a8 8 0 0 1 16 0v5a2 2 0 0 1-2 2h-1v-7h3M4 13v5a2 2 0 0 0 2 2h1v-7H4"/></svg>',
  mouse:
    '<svg viewBox="0 0 24 24" aria-hidden="true"><rect x="8" y="3" width="8" height="18" rx="4"/><path d="M12 7v3"/></svg>',
  keyboard:
    '<svg viewBox="0 0 24 24" aria-hidden="true"><rect x="3" y="7" width="18" height="10" rx="2"/><path d="M7 11h.01M11 11h.01M15 11h.01M8 14h8"/></svg>',
  gamepad:
    '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M7 9h10a4 4 0 0 1 4 4v1a3 3 0 0 1-5.2 2L14 14h-4l-1.8 2A3 3 0 0 1 3 14v-1a4 4 0 0 1 4-4z"/><path d="M8 12h2M9 11v2M15.5 12h.01M17.5 13h.01"/></svg>',
  device:
    '<svg viewBox="0 0 24 24" aria-hidden="true"><rect x="7" y="3" width="10" height="18" rx="2"/><path d="M11 18h2"/></svg>',
};

export const ICON_CHOICES = ["headphones", "mouse", "keyboard", "gamepad", "device"];

export function iconSvg(name: string): string {
  return ICONS[name] ?? ICONS.device;
}
