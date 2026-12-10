import { expect, test } from "vitest";
import { parseThemeFile, themeFileText } from "../../src/theme/themeFile";

export const FIXTURE = `{
  "drakosTheme": 1,
  "name": "Moss",
  "accent": "#3f8f4a",
  "tint": 40
}`;

test("writes the documented format", () => {
  expect(themeFileText({ id: "0a1b2c3d", name: "Moss", accent: "#3f8f4a", tint: 40 })).toBe(FIXTURE);
});

test("reads a valid file", () => {
  expect(parseThemeFile(FIXTURE)).toEqual({ ok: true, name: "Moss", accent: "#3f8f4a", tint: 40 });
});

test("normalises an upper-case accent and trims the name", () => {
  expect(parseThemeFile('{"drakosTheme":1,"name":"  Moss ","accent":"#3F8F4A","tint":0}')).toEqual({ ok: true, name: "Moss", accent: "#3f8f4a", tint: 0 });
});

test.each([
  ["missing marker", '{"name":"Moss","accent":"#3f8f4a","tint":40}'],
  ["future version", '{"drakosTheme":2,"name":"Moss","accent":"#3f8f4a","tint":40}'],
  ["named colour", '{"drakosTheme":1,"name":"Moss","accent":"red","tint":40}'],
  ["short hex", '{"drakosTheme":1,"name":"Moss","accent":"#12","tint":40}'],
  ["long name", `{"drakosTheme":1,"name":"${"x".repeat(33)}","accent":"#3f8f4a","tint":40}`],
  ["empty name", '{"drakosTheme":1,"name":"  ","accent":"#3f8f4a","tint":40}'],
  ["tint too high", '{"drakosTheme":1,"name":"Moss","accent":"#3f8f4a","tint":101}'],
  ["fractional tint", '{"drakosTheme":1,"name":"Moss","accent":"#3f8f4a","tint":4.5}'],
  ["not json", "{oops"],
  ["array", "[]"],
  ["too big", `{"drakosTheme":1,"name":"Moss","accent":"#3f8f4a","tint":40,"pad":"${"x".repeat(20 * 1024)}"}`],
])("rejects %s", (_, text) => {
  expect(parseThemeFile(text)).toEqual({ ok: false });
});
