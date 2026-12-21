/**
 * Display layouts. Version 1 ships only the compact list.
 * Later versions can register cards or other layouts here without changing
 * device collection, history, or settings storage.
 */
export type DisplayLayoutId = "list" | (string & {});

export interface DisplayLayout {
  id: DisplayLayoutId;
  /** Version 1 only enables the list layout. */
  enabled: boolean;
}

export const DISPLAY_LAYOUTS: DisplayLayout[] = [
  { id: "list", enabled: true },
];

export function resolveLayout(id: string | undefined): DisplayLayout {
  const found = DISPLAY_LAYOUTS.find((layout) => layout.id === id && layout.enabled);
  return found ?? DISPLAY_LAYOUTS[0];
}
