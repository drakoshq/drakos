import { expect, test } from "vitest";
import { labels } from "../../src/lib/platform";

test("labels per platform", () => {
  expect(labels("windows")).toEqual({ mod: "Ctrl", biometric: "Windows Hello", sleep: "Lock when the PC sleeps", trafficLights: false });
  expect(labels("macos")).toEqual({ mod: "⌘", biometric: "Touch ID", sleep: "Lock when the Mac sleeps", trafficLights: true });
  expect(labels("linux")).toEqual({ mod: "Ctrl", biometric: null, sleep: "Lock when the computer sleeps", trafficLights: false });
});
