// Theme definitions and the one function that turns a theme, a scheme and a
// contrast level into CSS variables. Same formula as the mockups (build.py).

export type Scheme = "light" | "dark";
export type SchemePref = "system" | Scheme;

export interface ThemeDef {
  id: string;
  name: string;
  /** How much of the accent tints the greys: 0 = none, 1 = built-in strength. */
  strength: number;
  dark: { accent: string; link: string };
  light: { accent: string };
}

export const BUILTIN_THEMES: ThemeDef[] = [
  { id: "drakos", name: "Drakos", strength: 0, dark: { accent: "#0071f6", link: "#50a8ff" }, light: { accent: "#006bff" } },
  { id: "jade", name: "Jade", strength: 1, dark: { accent: "#1fae6c", link: "#4fd394" }, light: { accent: "#0e8a52" } },
  { id: "tide", name: "Tide", strength: 1, dark: { accent: "#1ba6c2", link: "#5fd0e6" }, light: { accent: "#0a7f99" } },
  { id: "cinder", name: "Cinder", strength: 1, dark: { accent: "#ee6a32", link: "#ff9466" }, light: { accent: "#cf4e17" } },
  { id: "rose", name: "Rose", strength: 1, dark: { accent: "#e44f82", link: "#ff86ad" }, light: { accent: "#cc356a" } },
  { id: "sand", name: "Sand", strength: 1, dark: { accent: "#c9963a", link: "#e6bd6e" }, light: { accent: "#9a6b17" } },
];

type Grey = "bg100" | "bg200" | "g100" | "g200" | "g300" | "g400" | "g500" | "g600" | "g700" | "g800" | "g900" | "g1000";

const BASE: Record<Scheme, Record<Grey, string>> = {
  dark: {
    bg100: "#0a0a0a", bg200: "#000000", g100: "#1a1a1a", g200: "#1f1f1f", g300: "#292929", g400: "#2e2e2e",
    g500: "#454545", g600: "#878787", g700: "#8f8f8f", g800: "#7d7d7d", g900: "#a1a1a1", g1000: "#ededed",
  },
  // g800 (--dim, small labels) is darker than Geist's #7d7d7d: 4.5:1 on white and #fafafa.
  light: {
    bg100: "#ffffff", bg200: "#fafafa", g100: "#f2f2f2", g200: "#ebebeb", g300: "#e6e6e6", g400: "#e0e0e0",
    g500: "#c9c9c9", g600: "#a8a8a8", g700: "#8f8f8f", g800: "#707070", g900: "#666666", g1000: "#171717",
  },
};

/** Share of the accent each grey takes at strength 1 (build.py MIX). */
const MIX: Record<Scheme, Record<Grey, number>> = {
  dark: { bg100: 0.05, bg200: 0.035, g100: 0.07, g200: 0.08, g300: 0.09, g400: 0.1, g500: 0.1, g600: 0.06, g700: 0.06, g800: 0.06, g900: 0.05, g1000: 0.02 },
  light: { bg100: 0.012, bg200: 0.03, g100: 0.05, g200: 0.06, g300: 0.07, g400: 0.08, g500: 0.1, g600: 0.08, g700: 0.08, g800: 0.08, g900: 0.06, g1000: 0.03 },
};

const STATUS: Record<Scheme, Record<string, string>> = {
  dark: { green700: "#00ab3e", green900: "#00ca52", red700: "#f13242", red900: "#ff5e63", amber700: "#ffb200", amber900: "#ff9900", blue700: "#0071f6", blue900: "#50a8ff" },
  light: { green700: "#2fa84f", green900: "#107d32", red700: "#e5484d", red900: "#cb2a2f", amber700: "#ffa600", amber900: "#a35200" },
};

/** Greys that the contrast setting moves (borders and secondary text). */
const CONTRAST_GREYS: Grey[] = ["g200", "g400", "g500", "g800", "g900"];

const rgb = (hex: string): [number, number, number] => {
  const n = parseInt(hex.slice(1, 7), 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
};
const hex = (c: number[]) => "#" + c.map((x) => Math.round(Math.max(0, Math.min(255, x))).toString(16).padStart(2, "0")).join("");

/** Linear blend of `a` toward `b` by `t` (0–1), per channel. */
export function blend(a: string, b: string, t: number): string {
  if (t === 0) return a.toLowerCase();
  const x = rgb(a);
  const y = rgb(b);
  return hex(x.map((v, k) => v * (1 - t) + y[k]! * t));
}

export function themeVars(theme: ThemeDef, scheme: Scheme, contrast: number): Record<string, string> {
  const acc = scheme === "dark" ? theme.dark.accent : theme.light.accent;
  const v: Record<string, string> = {};
  for (const k of Object.keys(BASE[scheme]) as Grey[]) v[k] = blend(BASE[scheme][k], acc, MIX[scheme][k] * theme.strength);
  if (contrast !== 100) {
    const toward = contrast > 100 ? v.g1000! : v.bg100!;
    const t = (Math.abs(contrast - 100) / 100) * 0.5;
    for (const k of CONTRAST_GREYS) v[k] = blend(v[k]!, toward, t);
  }
  Object.assign(v, STATUS[scheme]);
  // Text on the accent (selected text): white, as the built-ins have it,
  // unless the accent is too light for white to read (a white custom accent).
  v.onacc = contrastRatio(acc, "#ffffff") >= 3 ? "#ffffff" : "#000000";
  if (scheme === "dark") {
    Object.assign(v, {
      acc, link: theme.dark.link, ring: acc + "40", ontext: v.bg200!, phover: "#ffffff",
      shadow: "rgba(0,0,0,.5)", scrim: "rgba(0,0,0,.6)",
    });
  } else {
    Object.assign(v, {
      blue700: acc, blue900: acc, acc, link: acc, ring: acc + "33", ontext: "#ffffff", phover: "#383838",
      shadow: "rgba(0,0,0,.12)", scrim: "rgba(0,0,0,.3)",
    });
  }
  return v;
}

/** A user theme from one accent colour. `tint` 0–100, where 50 matches the built-ins. */
export function customTheme(id: string, name: string, accent: string, tint: number): ThemeDef {
  const a = accent.toLowerCase();
  return {
    id: `custom:${id}`,
    name,
    strength: tint / 50,
    dark: { accent: a, link: blend(a, "#ffffff", 0.3) },
    light: { accent: blend(a, "#000000", 0.15) },
  };
}

const luminance = (c: string) => {
  const [r, g, b] = rgb(c).map((x) => {
    const s = x / 255;
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  }) as [number, number, number];
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};

/** WCAG 2 contrast ratio between two #rrggbb colours. */
export function contrastRatio(a: string, b: string): number {
  const [x, y] = [luminance(a), luminance(b)].sort((p, q) => q - p) as [number, number];
  return (x + 0.05) / (y + 0.05);
}
