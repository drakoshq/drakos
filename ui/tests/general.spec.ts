import { expect, test, type Page } from "@playwright/test";
import { shot } from "./support/shot";
import { unlock } from "./support/unlock";

type Hook = { prefs: { startAtLogin: boolean; keepRunning: boolean }; emit(name: string): void };
const hook = (page: Page) => page.evaluate(() => (window as unknown as { __drakosPrefs: Hook }).__drakosPrefs.prefs);

async function openGeneral(page: Page, query = "") {
  await unlock(page, query);
  await page.goto(`/${query}#/settings/general`);
  await expect(page.getByRole("heading", { name: "General" })).toBeVisible();
}

test("21 general", async ({ page }, info) => {
  await openGeneral(page);
  await expect(page.getByLabel("Vault name")).toHaveValue("My vault");
  await expect(page.getByRole("switch", { name: "Start Drakos when you sign in" })).toBeChecked();
  await expect(page.getByRole("switch", { name: "Keep running when the window closes" })).toBeChecked();
  await expect(page.getByText("Agents and the CLI need Drakos running")).toBeVisible();
  await page.mouse.move(0, 0);
  await shot(page, "21-settings-general", info);
});

test("rename the vault", async ({ page }) => {
  await openGeneral(page);
  await page.getByLabel("Vault name").fill("Work vault");
  await page.getByLabel("Vault name").press("Enter");
  await expect(page.getByText("Renamed")).toBeVisible();
  await page.keyboard.press("Control+KeyL");
  await expect(page.getByRole("heading", { name: "Work vault" })).toBeVisible();
});

test("an empty vault name is not saved", async ({ page }) => {
  await openGeneral(page);
  await page.getByLabel("Vault name").fill("   ");
  await page.getByLabel("Vault name").press("Enter");
  await expect(page.getByText("Name needed")).toBeVisible();
  await page.getByRole("link", { name: "Security" }).click();
  await page.getByRole("link", { name: "General" }).click();
  await expect(page.getByLabel("Vault name")).toHaveValue("My vault");
});

test("startup toggles save", async ({ page }) => {
  await openGeneral(page);
  await page.getByRole("switch", { name: "Start Drakos when you sign in" }).click();
  await page.getByRole("switch", { name: "Keep running when the window closes" }).click();
  await expect(page.getByRole("switch", { name: "Start Drakos when you sign in" })).not.toBeChecked();
  expect(await hook(page)).toMatchObject({ startAtLogin: false, keepRunning: false });
});

test("shortcut problems from the OS show under the rows", async ({ page }) => {
  await unlock(page, "?shortcutErrors=openDrakos:taken,globalSearch:wayland");
  await page.goto("/?shortcutErrors=openDrakos:taken,globalSearch:wayland#/settings/shortcuts");
  await expect(page.getByText("Taken by another app")).toBeVisible();
  await expect(page.getByText("Not available on Wayland")).toBeVisible();
});

test("the global Search shortcut opens search", async ({ page }) => {
  await unlock(page);
  await page.evaluate(() => (window as unknown as { __drakosPrefs: Hook }).__drakosPrefs.emit("open-search"));
  await expect(page.getByRole("dialog", { name: "Search" })).toBeVisible();
});

test("the tray Lock item locks", async ({ page }) => {
  await unlock(page);
  await page.evaluate(() => (window as unknown as { __drakosPrefs: Hook }).__drakosPrefs.emit("lock"));
  await expect(page).toHaveURL(/#\/unlock$/);
});
