import { expect, test } from "@playwright/test";

test("app boots with fonts and no console errors", async ({ page }) => {
  const errors: string[] = [];
  page.on("console", (m) => m.type() === "error" && errors.push(m.text()));
  page.on("pageerror", (e) => errors.push(e.message));
  await page.goto("/");
  await expect(page.locator(".app")).toBeVisible();
  expect(await page.evaluate(async () => (await document.fonts.load("600 14px Geist")).length)).toBeGreaterThan(0);
  expect(errors).toEqual([]);
});
