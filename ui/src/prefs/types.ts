// Mirrors crates/app/src/prefs.rs (serde camelCase). Not secret: lives outside the vault.
import type { SchemePref } from "../theme/palette";

export type ShortcutId = "openDrakos" | "globalSearch" | "search" | "addSecrets" | "lock" | "settings";
export type TextSize = "small" | "default" | "large";
export type ShortcutError = "taken" | "wayland";

export interface CustomThemePref {
  /** 8 lower-case hex characters. */
  id: string;
  name: string;
  /** Lower-case #rrggbb. */
  accent: string;
  /** 0–100; 50 matches the built-in themes. */
  tint: number;
}

export interface Prefs {
  version: 1;
  scheme: SchemePref;
  /** A built-in id ("drakos") or "custom:<id>". */
  theme: string;
  customThemes: CustomThemePref[];
  contrast: number;
  textSize: TextSize;
  /** Overrides only. `null` turns a global shortcut off. */
  shortcuts: Partial<Record<ShortcutId, string | null>>;
  startAtLogin: boolean;
  keepRunning: boolean;
}

export interface PrefsView {
  prefs: Prefs;
  shortcutErrors: Partial<Record<ShortcutId, ShortcutError>>;
}

export const DEFAULT_PREFS: Prefs = {
  version: 1,
  scheme: "system",
  theme: "drakos",
  customThemes: [],
  contrast: 100,
  textSize: "default",
  shortcuts: {},
  startAtLogin: true,
  keepRunning: true,
};

export const MAX_CUSTOM_THEMES = 20;
