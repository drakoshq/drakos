import { describe, expect, test } from "vitest";
import { BUILTIN_THEMES, contrastRatio, customTheme, themeVars, type ThemeDef } from "../../src/theme/palette";

const byId = (id: string): ThemeDef => {
  const t = BUILTIN_THEMES.find((x) => x.id === id);
  if (!t) throw new Error(`no theme ${id}`);
  return t;
};

const lum = (hex: string) => {
  const n = parseInt(hex.slice(1, 7), 16);
  return ((n >> 16) & 255) + ((n >> 8) & 255) + (n & 255);
};

const hue = (hex: string) => {
  const n = parseInt(hex.slice(1, 7), 16);
  const [r, g, b] = [(n >> 16) & 255, (n >> 8) & 255, n & 255].map((c) => c / 255) as [number, number, number];
  const max = Math.max(r, g, b);
  const d = max - Math.min(r, g, b);
  if (d === 0) return 0;
  const h = max === r ? ((g - b) / d) % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
  return (h * 60 + 360) % 360;
};

describe("built-in themes", () => {
  test("ids in order", () => {
    expect(BUILTIN_THEMES.map((t) => t.id)).toEqual(["drakos", "jade", "tide", "cinder", "rose", "sand"]);
    expect(BUILTIN_THEMES.map((t) => t.name)).toEqual(["Drakos", "Jade", "Tide", "Cinder", "Rose", "Sand"]);
  });

  test("drakos dark equals today's tokens", () => {
    const v = themeVars(byId("drakos"), "dark", 100);
    expect(v).toMatchObject({
      bg100: "#0a0a0a",
      bg200: "#000000",
      g100: "#1a1a1a",
      g400: "#2e2e2e",
      g800: "#7d7d7d",
      g1000: "#ededed",
      blue700: "#0071f6",
      acc: "#0071f6",
      link: "#50a8ff",
      ontext: "#000000",
    });
  });

  test("jade dark blends the accent like build.py", () => {
    expect(themeVars(byId("jade"), "dark", 100).bg100).toBe("#0b120f");
  });

  test("light scheme uses Geist light greys and status colours", () => {
    const v = themeVars(byId("drakos"), "light", 100);
    expect(v).toMatchObject({ bg100: "#ffffff", bg200: "#fafafa", g1000: "#171717", red900: "#cb2a2f", green900: "#107d32", ontext: "#ffffff", acc: "#006bff" });
  });

  test.each(BUILTIN_THEMES.flatMap((t) => (["light", "dark"] as const).map((s) => [t.id, s] as const)))(
    "%s %s keeps text readable",
    (id, s) => {
      const v = themeVars(byId(id), s, 100);
      expect(contrastRatio(v.g1000!, v.bg100!)).toBeGreaterThanOrEqual(4.5);
      expect(contrastRatio(v.g900!, v.bg100!)).toBeGreaterThanOrEqual(4.5);
      // g800 is --dim: 12-13px labels and table headers, so normal-text contrast.
      expect(contrastRatio(v.g800!, v.bg100!)).toBeGreaterThanOrEqual(4.5);
      expect(contrastRatio(v.g800!, v.bg200!)).toBeGreaterThanOrEqual(4.5);
    },
  );

  test("no built-in accent is purple", () => {
    for (const t of BUILTIN_THEMES) {
      for (const c of [t.dark.accent, t.dark.link, t.light.accent]) {
        const h = hue(c);
        expect(h < 250 || h > 300, `${t.id} ${c} hue ${h}`).toBe(true);
      }
    }
  });
});

describe("contrast", () => {
  test("150 moves borders toward the text colour, 50 toward the background", () => {
    const at = (c: number) => lum(themeVars(byId("drakos"), "dark", c).g400!);
    expect(at(50)).toBeLessThan(at(100));
    expect(at(150)).toBeGreaterThan(at(100));
  });

  test("contrast leaves backgrounds and primary text alone", () => {
    const a = themeVars(byId("drakos"), "dark", 150);
    expect(a.bg100).toBe("#0a0a0a");
    expect(a.g1000).toBe("#ededed");
  });
});

describe("custom themes", () => {
  test("derive light accent and link", () => {
    const t = customTheme("c1", "Mine", "#1fae6c", 50);
    expect(t).toMatchObject({ id: "custom:c1", name: "Mine", strength: 1 });
    expect(t.light.accent).toBe("#1a945c");
    expect(t.dark.accent).toBe("#1fae6c");
    expect(t.dark.link).toBe("#62c698");
  });

  test("tint 0 is untinted", () => {
    expect(themeVars(customTheme("c2", "Plain", "#ee6a32", 0), "dark", 100).bg100).toBe("#0a0a0a");
  });
});

test("selected text stays readable on any accent", () => {
  for (const accent of ["#ffffff", "#f5f5a0", "#0071f6", "#808080", "#000000"]) {
    for (const scheme of ["dark", "light"] as const) {
      const v = themeVars(customTheme("c3", "Any", accent, 50), scheme, 100);
      expect(contrastRatio(v.acc!, v.onacc!), `${accent} ${scheme}`).toBeGreaterThanOrEqual(3);
    }
  }
  expect(themeVars(customTheme("c4", "White", "#ffffff", 50), "dark", 100).onacc).toBe("#000000");
  expect(themeVars(BUILTIN_THEMES[0]!, "dark", 100).onacc).toBe("#ffffff");
  for (const t of BUILTIN_THEMES) {
    for (const scheme of ["dark", "light"] as const) {
      const v = themeVars(t, scheme, 100);
      expect(contrastRatio(v.acc!, v.onacc!), `${t.id} ${scheme}`).toBeGreaterThanOrEqual(3);
    }
  }
});

test("contrastRatio is WCAG", () => {
  expect(contrastRatio("#000000", "#ffffff")).toBeCloseTo(21, 1);
  expect(contrastRatio("#777777", "#ffffff")).toBeCloseTo(4.48, 1);
});
