import { expect, test } from "vitest";
import { DEFAULT_PREFS } from "../../src/prefs/types";
import { bindings, checkCombo, comboFromEvent, formatCombo, SHORTCUTS } from "../../src/app/shortcuts";

const key = (code: string, mods: Partial<Pick<KeyboardEvent, "ctrlKey" | "metaKey" | "altKey" | "shiftKey">> = {}) =>
  ({ code, key: code, ctrlKey: false, metaKey: false, altKey: false, shiftKey: false, ...mods }) as KeyboardEvent;

const defaults = bindings(DEFAULT_PREFS);

test("defaults follow the design table", () => {
  expect(SHORTCUTS.map((s) => s.id)).toEqual(["openDrakos", "globalSearch", "search", "addSecrets", "lock", "settings"]);
  expect(defaults).toEqual({
    openDrakos: "Mod+Shift+Space",
    globalSearch: "Mod+Shift+K",
    search: "Mod+K",
    addSecrets: "Mod+N",
    lock: "Mod+L",
    settings: "Mod+Comma",
  });
});

test("overrides replace defaults and null turns a global off", () => {
  const b = bindings({ ...DEFAULT_PREFS, shortcuts: { search: "Mod+J", openDrakos: null } });
  expect(b.search).toBe("Mod+J");
  expect(b.openDrakos).toBeNull();
  expect(b.lock).toBe("Mod+L");
});

test("comboFromEvent", () => {
  expect(comboFromEvent(key("KeyK", { ctrlKey: true, shiftKey: true }), false)).toBe("Mod+Shift+K");
  expect(comboFromEvent(key("KeyK", { metaKey: true }), true)).toBe("Mod+K");
  expect(comboFromEvent(key("KeyK", { ctrlKey: true }), true)).toBeNull();
  expect(comboFromEvent(key("KeyK"), false)).toBeNull();
  expect(comboFromEvent(key("ControlLeft", { ctrlKey: true }), false)).toBeNull();
  expect(comboFromEvent(key("Digit4", { altKey: true }), false)).toBe("Alt+4");
  expect(comboFromEvent(key("Comma", { ctrlKey: true }), false)).toBe("Mod+Comma");
  expect(comboFromEvent(key("F5", { ctrlKey: true, altKey: true }), false)).toBe("Mod+Alt+F5");
  expect(comboFromEvent(key("BracketLeft", { ctrlKey: true }), false)).toBeNull();
});

test("checkCombo", () => {
  expect(checkCombo("Mod+L", "search", defaults)).toEqual({ error: "used", by: "lock" });
  expect(checkCombo("Mod+C", "search", defaults)).toEqual({ error: "reserved" });
  expect(checkCombo("Mod+2", "lock", defaults)).toEqual({ error: "reserved" });
  expect(checkCombo("Mod+K", "search", defaults)).toBeNull();
  expect(checkCombo("Mod+J", "search", defaults)).toBeNull();
});

test("formatCombo", () => {
  expect(formatCombo("Mod+Shift+Space", true)).toEqual(["⌘", "⇧", "Space"]);
  expect(formatCombo("Mod+Shift+K", false)).toEqual(["Ctrl", "Shift", "K"]);
  expect(formatCombo("Mod+Comma", false)).toEqual(["Ctrl", ","]);
  expect(formatCombo("Alt+F5", true)).toEqual(["⌥", "F5"]);
});
