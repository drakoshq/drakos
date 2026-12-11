import { expect, test, type Page } from "@playwright/test";
import { BUILTIN_THEMES, themeVars } from "../src/theme/palette";
import { shot } from "./support/shot";
import { FAKE_NOW, unlock } from "./support/unlock";

const cssVar = (page: Page, name: string) =>
  page.evaluate((n) => getComputedStyle(document.documentElement).getPropertyValue(n).trim(), name);
const tide = BUILTIN_THEMES.find((t) => t.id === "tide")!;

async function openAppearance(page: Page, query = "") {
  await unlock(page, query);
  await page.goto(`/${query}#/settings/appearance`);
  await expect(page.getByRole("heading", { name: "Appearance" })).toBeVisible();
}

test("16 appearance", async ({ page }, info) => {
  await openAppearance(page, "?scheme=dark");
  const schemes = page.getByRole("radiogroup", { name: "Colour scheme" }).getByRole("radio");
  await expect(schemes).toHaveText(["System", "Light", "Dark"]);
  await expect(page.getByRole("radio", { name: "Dark" })).toHaveAttribute("aria-checked", "true");
  const themes = page.getByRole("radiogroup", { name: "Theme" }).getByRole("radio");
  await expect(themes).toHaveCount(6);
  await expect(page.getByRole("radio", { name: "Drakos" })).toHaveAttribute("aria-checked", "true");
  for (const t of BUILTIN_THEMES) await expect(page.getByRole("button", { name: `Duplicate ${t.name}` })).toBeVisible();
  await page.mouse.move(0, 0);
  await shot(page, "16-settings-appearance", info);
});

test("17 appearance light", async ({ page }, info) => {
  await openAppearance(page, "?scheme=light");
  await expect(page.getByRole("radio", { name: "Light" })).toHaveAttribute("aria-checked", "true");
  expect(await page.evaluate(() => getComputedStyle(document.body).backgroundColor)).toBe("rgb(250, 250, 250)");
  await page.mouse.move(0, 0);
  await shot(page, "17-settings-appearance-light", info);
});

test("picking Light recolours the app", async ({ page }) => {
  await openAppearance(page);
  await page.getByRole("radio", { name: "Light" }).click();
  expect(await cssVar(page, "--bg100")).toBe("#ffffff");
  await page.getByRole("tab", { name: "Secrets" }).click();
  expect(await cssVar(page, "--bg100")).toBe("#ffffff");
});

test("system scheme follows the OS live", async ({ page }) => {
  await openAppearance(page);
  await expect(page.getByRole("radio", { name: "System" })).toHaveAttribute("aria-checked", "true");
  await page.emulateMedia({ colorScheme: "light" });
  await expect.poll(() => cssVar(page, "--bg100")).toBe("#ffffff");
  await page.emulateMedia({ colorScheme: "dark" });
  await expect.poll(() => cssVar(page, "--bg100")).toBe("#0a0a0a");
});

test("picking Tide tints the greys", async ({ page }, info) => {
  await openAppearance(page, "?scheme=dark");
  await page.getByRole("radio", { name: "Tide" }).click();
  expect(await cssVar(page, "--bg100")).toBe(themeVars(tide, "dark", 100).bg100);
  await page.goto("/?scheme=dark#/secrets/acme/api");
  await expect(page.getByRole("heading", { name: "api" })).toBeVisible();
  await page.mouse.move(0, 0);
  await shot(page, "20-secrets-tide", info);
});

test("19 secrets light", async ({ page }, info) => {
  await unlock(page, "?scheme=light");
  await page.mouse.move(0, 0);
  await shot(page, "19-secrets-light", info);
});

test("unlock light", async ({ page }, info) => {
  await page.clock.setFixedTime(FAKE_NOW);
  await page.goto("/?scheme=light#/unlock");
  await expect(page.getByRole("button", { name: "Unlock", exact: true })).toBeVisible();
  await shot(page, "unlock-light", info);
});

test("contrast and text size", async ({ page }) => {
  await openAppearance(page, "?scheme=dark");
  const slider = page.getByRole("slider", { name: "Contrast" });
  await slider.focus();
  for (let k = 0; k < 10; k++) await page.keyboard.press("ArrowRight");
  await expect(page.getByText("150%")).toBeVisible();
  expect(await cssVar(page, "--g400")).toBe(themeVars(BUILTIN_THEMES[0]!, "dark", 150).g400);
  await page.getByRole("button", { name: "Default", exact: true }).click();
  await page.getByRole("menuitemradio", { name: "Large" }).click();
  expect(await page.evaluate(() => getComputedStyle(document.documentElement).zoom)).toBe("1.12");
});

test("choices survive a reload", async ({ page }) => {
  await openAppearance(page);
  await page.getByRole("radio", { name: "Light" }).click();
  await page.getByRole("radio", { name: "Jade" }).click();
  await page.reload();
  await unlock(page);
  await page.goto("/#/settings/appearance");
  await expect(page.getByRole("radio", { name: "Light" })).toHaveAttribute("aria-checked", "true");
  await expect(page.getByRole("radio", { name: "Jade" })).toHaveAttribute("aria-checked", "true");
});

test("scheme radios work by keyboard", async ({ page }) => {
  await openAppearance(page, "?scheme=dark");
  await page.getByRole("radio", { name: "Dark" }).focus();
  await page.keyboard.press("ArrowLeft");
  await expect(page.getByRole("radio", { name: "Light" })).toHaveAttribute("aria-checked", "true");
  await expect(page.getByRole("radio", { name: "Light" })).toBeFocused();
});

for (const size of ["Small", "Large"] as const) {
  test(`text size ${size} keeps the app inside the window`, async ({ page }) => {
    await openAppearance(page, "?scheme=dark");
    await page.getByRole("button", { name: "Default", exact: true }).click();
    await page.getByRole("menuitemradio", { name: size }).click();
    const lock = await page.getByRole("button", { name: /^Lock now/ }).boundingBox();
    expect(lock!.x + lock!.width).toBeLessThanOrEqual(1440);
    const fill = await page.evaluate(() => {
      const hit = (x: number, y: number) => !!document.elementFromPoint(x, y)?.closest(".app");
      return hit(1435, 895) && hit(5, 895) && hit(1435, 5);
    });
    expect(fill).toBe(true);
  });
}

test("the window is told the UI is ready even without animation frames", async ({ page }) => {
  await page.addInitScript(() => {
    window.requestAnimationFrame = () => 0;
  });
  await page.goto("/#/unlock");
  await expect
    .poll(() => page.evaluate(() => (window as unknown as { __drakosPrefs: { readyCalls: number } }).__drakosPrefs.readyCalls))
    .toBe(1);
});
