// The shareable theme file. Rust writes the same text (prefs::theme_file_text).
import type { CustomThemePref } from "../prefs/types";

export const MAX_THEME_FILE = 16 * 1024;
export const HEX = /^#[0-9a-fA-F]{6}$/;

export type ParsedTheme = { ok: true; name: string; accent: string; tint: number } | { ok: false };

export function themeFileText(t: Pick<CustomThemePref, "name" | "accent" | "tint"> & { id?: string }): string {
  return JSON.stringify({ drakosTheme: 1, name: t.name, accent: t.accent, tint: t.tint }, null, 2);
}

export function parseThemeFile(text: string): ParsedTheme {
  if (text.length > MAX_THEME_FILE) return { ok: false };
  let v: unknown;
  try {
    v = JSON.parse(text);
  } catch {
    return { ok: false };
  }
  if (!v || typeof v !== "object" || Array.isArray(v)) return { ok: false };
  const o = v as Record<string, unknown>;
  const name = typeof o.name === "string" ? o.name.trim() : "";
  const { accent, tint } = o;
  if (o.drakosTheme !== 1) return { ok: false };
  if (name.length < 1 || [...name].length > 32 || /\p{Cc}/u.test(name)) return { ok: false };
  if (typeof accent !== "string" || !HEX.test(accent)) return { ok: false };
  if (typeof tint !== "number" || !Number.isInteger(tint) || tint < 0 || tint > 100) return { ok: false };
  return { ok: true, name, accent: accent.toLowerCase(), tint };
}
