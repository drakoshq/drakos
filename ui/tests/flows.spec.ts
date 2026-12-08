import { expect, test } from "@playwright/test";
import { FAKE_PASSWORD } from "../src/backend/fake";
import { shot } from "./support/shot";
import { FAKE_NOW, unlock } from "./support/unlock";

test.beforeEach(async ({ page }) => {
  await page.clock.setFixedTime(FAKE_NOW);
});

test("01 unlock shows wrong password", async ({ page }, info) => {
  await page.goto("/#/unlock");
  await expect(page.getByRole("heading", { name: "My vault" })).toBeVisible();
  await expect(page.getByText("Locked 4 min ago")).toBeVisible();
  await page.getByLabel("Master password").fill("wrong-password");
  await page.getByRole("button", { name: "Unlock", exact: true }).click();
  await expect(page.getByText("Wrong password")).toBeVisible();
  await expect(page).toHaveURL(/#\/unlock$/);
  await page.mouse.move(0, 0);
  await shot(page, "01-unlock", info);
});

test("unlock with the right password opens secrets", async ({ page }) => {
  await unlock(page);
});

test("02 create vault", async ({ page }, info) => {
  await page.goto("/?fresh=1");
  await expect(page).toHaveURL(/#\/create$/);
  await expect(page.getByText("Step 1 of 2")).toBeVisible();
  const cont = page.getByRole("button", { name: "Continue" });
  await expect(cont).toBeDisabled();
  await page.getByLabel("Confirm password").fill(FAKE_PASSWORD);
  await page.getByLabel("Password", { exact: true }).fill(FAKE_PASSWORD);
  await expect(page.getByText("Strong")).toBeVisible();
  await expect(cont).toBeEnabled();
  await shot(page, "02-create-vault", info);
});

test("weak or mismatched passwords keep Continue disabled", async ({ page }) => {
  await page.goto("/?fresh=1");
  await page.getByLabel("Password", { exact: true }).fill("short");
  await page.getByLabel("Confirm password").fill("short");
  await expect(page.getByRole("button", { name: "Continue" })).toBeDisabled();
  await page.getByLabel("Password", { exact: true }).fill(FAKE_PASSWORD);
  await page.getByLabel("Confirm password").fill(FAKE_PASSWORD + "x");
  await expect(page.getByRole("button", { name: "Continue" })).toBeDisabled();
});

test("03 emergency kit gate", async ({ page }, info) => {
  await page.goto("/?fresh=1");
  await page.getByLabel("Password", { exact: true }).fill(FAKE_PASSWORD);
  await page.getByLabel("Confirm password").fill(FAKE_PASSWORD);
  await page.getByRole("button", { name: "Continue" }).click();
  await expect(page).toHaveURL(/#\/kit$/);
  await expect(page.getByText("A3-7KQ2PX-9WMD4R-")).toBeVisible();
  const open = page.getByRole("button", { name: "Open vault" });
  await expect(open).toBeDisabled();
  await page.getByRole("checkbox", { name: "I've saved it somewhere safe" }).click();
  await expect(open).toBeEnabled();
  await page.getByRole("checkbox", { name: "I've saved it somewhere safe" }).focus();
  await page.mouse.move(0, 0);
  await shot(page, "03-emergency-kit", info);
  await open.click();
  await expect(page).toHaveURL(/#\/secrets\/acme\/api$/);
});

test("deep link while locked shows unlock", async ({ page }) => {
  await page.goto("/#/settings/agents");
  await expect(page).toHaveURL(/#\/unlock$/);
  await page.goto("/#/secrets/acme/web");
  await expect(page).toHaveURL(/#\/unlock$/);
});

test("unknown routes fall back", async ({ page }) => {
  await unlock(page);
  await page.goto("/#/nope");
  await expect(page).toHaveURL(/#\/secrets\/acme\/api$/);
});

test("lock returns to unlock", async ({ page }) => {
  await unlock(page);
  await page.getByRole("button", { name: "Lock now · auto-locks after 5 min" }).click();
  await expect(page).toHaveURL(/#\/unlock$/);
  await page.goto("/#/secrets/acme/api");
  await expect(page).toHaveURL(/#\/unlock$/);
});

test("platform labels", async ({ page }) => {
  await page.goto("/#/unlock");
  await expect(page.getByRole("button", { name: "Use Windows Hello" })).toBeVisible();
  await page.goto("/?platform=macos#/unlock");
  await expect(page.getByRole("button", { name: "Use Touch ID" })).toBeVisible();
  await page.goto("/?platform=linux#/unlock");
  await expect(page.getByRole("button", { name: /Use (Touch ID|Windows Hello)/ })).toHaveCount(0);
});

test("mac top bar leaves room for the window buttons", async ({ page }) => {
  await unlock(page, "?platform=macos");
  const pad = await page.locator(".top").evaluate((el) => getComputedStyle(el).paddingLeft);
  expect(pad).toBe("84px");
});

test("text fields draw one focus ring, on the field box", async ({ page }) => {
  await page.goto("/?fresh=1");
  const input = page.getByLabel("Password", { exact: true });
  await input.focus();
  await page.keyboard.type("a");
  expect(await input.evaluate((el) => getComputedStyle(el).boxShadow)).toBe("none");
  expect(await input.evaluate((el) => getComputedStyle(el.parentElement!).boxShadow)).not.toBe("none");
});
