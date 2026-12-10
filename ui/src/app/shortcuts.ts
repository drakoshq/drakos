// Keyboard shortcuts: defaults, user overrides, recording and conflicts.
// Combos are platform-neutral strings: "Mod+Shift+K", where Mod is ⌘ on macOS and Ctrl elsewhere.
import type { Prefs, ShortcutId } from "../prefs/types";

export interface ShortcutDef {
  id: ShortcutId;
  label: string;
  sub?: string;
  /** Works while Drakos is in the background (registered with the OS). */
  global: boolean;
  default: string;
}

export const SHORTCUTS: ShortcutDef[] = [
  { id: "openDrakos", label: "Open Drakos", sub: "Works while Drakos is in the background", global: true, default: "Mod+Shift+Space" },
  { id: "globalSearch", label: "Search", sub: "Opens Drakos with search ready", global: true, default: "Mod+Shift+K" },
  { id: "search", label: "Search", global: false, default: "Mod+K" },
  { id: "addSecrets", label: "Add secrets", global: false, default: "Mod+N" },
  { id: "lock", label: "Lock", global: false, default: "Mod+L" },
  { id: "settings", label: "Settings", global: false, default: "Mod+Comma" },
];

/** Rows that can't be changed: shown on the Shortcuts page as they are. */
export const FIXED: { label: string; keys: string[] }[] = [
  { label: "Secrets · Logins · Activity", keys: ["Mod", "1–3"] },
  { label: "Close or go back", keys: ["Esc"] },
];

const RESERVED = new Set(["C", "V", "X", "A", "Z", "Y", "1", "2", "3"].map((k) => `Mod+${k}`));

export type Bindings = Record<ShortcutId, string | null>;

export function bindings(prefs: Prefs): Bindings {
  const out = {} as Bindings;
  for (const s of SHORTCUTS) {
    const o = prefs.shortcuts[s.id];
    out[s.id] = o === undefined ? s.default : o;
  }
  return out;
}

const NAMED: Record<string, string> = { Space: "Space", Comma: "Comma", Period: "Period", Slash: "Slash" };

function keyName(code: string): string | null {
  if (/^Key[A-Z]$/.test(code)) return code.slice(3);
  if (/^Digit[0-9]$/.test(code)) return code.slice(5);
  if (/^F([1-9]|1[0-2])$/.test(code)) return code;
  return NAMED[code] ?? null;
}

/** The combo a key press makes, or null when it isn't a usable shortcut. */
export function comboFromEvent(e: Pick<KeyboardEvent, "code" | "ctrlKey" | "metaKey" | "altKey" | "shiftKey">, mac: boolean): string | null {
  const mod = mac ? e.metaKey : e.ctrlKey;
  const other = mac ? e.ctrlKey : e.metaKey;
  const key = keyName(e.code);
  if (!key || other || (!mod && !e.altKey)) return null;
  return [mod && "Mod", e.altKey && "Alt", e.shiftKey && "Shift", key].filter(Boolean).join("+");
}

const LABEL: Record<string, [mac: string, other: string]> = {
  Mod: ["⌘", "Ctrl"],
  Alt: ["⌥", "Alt"],
  Shift: ["⇧", "Shift"],
  Comma: [",", ","],
  Period: [".", "."],
  Slash: ["/", "/"],
};

/** Key-cap labels for a combo. */
export function formatCombo(combo: string, mac: boolean): string[] {
  return combo.split("+").map((p) => LABEL[p]?.[mac ? 0 : 1] ?? p);
}

/** ARIA `aria-keyshortcuts` value, e.g. "Control+Shift+K". */
export function ariaCombo(combo: string, mac: boolean): string {
  const map: Record<string, string> = { Mod: mac ? "Meta" : "Control", Comma: ",", Period: ".", Slash: "/" };
  return combo
    .split("+")
    .map((p) => map[p] ?? p)
    .join("+");
}

export type ComboProblem = { error: "used"; by: ShortcutId } | { error: "reserved" };

export function checkCombo(combo: string, id: ShortcutId, all: Bindings): ComboProblem | null {
  if (RESERVED.has(combo)) return { error: "reserved" };
  const by = (Object.keys(all) as ShortcutId[]).find((k) => k !== id && all[k] === combo);
  return by ? { error: "used", by } : null;
}

/** Does this key press match the combo? */
export function matches(e: KeyboardEvent, combo: string | null, mac: boolean): boolean {
  return combo !== null && comboFromEvent(e, mac) === combo;
}
