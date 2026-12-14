import { expect, test } from "@playwright/test";
import { shot } from "./support/shot";
import { FAKE_PASSWORD } from "../src/backend/fake";
import { unlock } from "./support/unlock";

test("08 palette", async ({ page }, info) => {
  await unlock(page);
  await page.keyboard.press("Control+K");
  const palette = page.getByRole("dialog", { name: "Search" });
  await expect(palette).toBeVisible();
  await page.keyboard.type("resend");
  await expect(palette.getByRole("option")).toHaveCount(5);
  await expect(palette.getByText("Ctrl ↵")).toBeVisible();
  await page.mouse.move(0, 0);
  await shot(page, "08-command-palette", info);
  await page.keyboard.press("Enter");
  await expect(palette).toHaveCount(0);
  await expect(page.getByText("Copied RESEND_API_KEY")).toBeVisible();
});

test("arrow keys move and Ctrl+Enter opens the secret", async ({ page }) => {
  await unlock(page);
  await page.keyboard.press("Control+K");
  await page.keyboard.type("webhook");
  await page.keyboard.press("Control+Enter");
  await expect(page).toHaveURL(/#\/secrets\/acme\/workers$/);
  await expect(page.getByRole("complementary", { name: "RESEND_WEBHOOK_SECRET" })).toBeVisible();
});

test("Enter on a login opens it", async ({ page }) => {
  await unlock(page);
  await page.getByRole("button", { name: "Search" }).click();
  await page.keyboard.type("resend");
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("ArrowDown");
  await expect(page.getByRole("option", { name: /resend\.com/ })).toHaveAttribute("aria-selected", "true");
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL(/#\/logins\/resend$/);
});

test("mac uses Meta+K", async ({ page }) => {
  await unlock(page, "?platform=macos");
  await expect(page.getByRole("button", { name: "Search" }).getByText("⌘ K")).toBeVisible();
  await page.keyboard.press("Meta+K");
  await expect(page.getByRole("dialog", { name: "Search" }).getByText("⌘ ↵")).toBeVisible();
});

test("Esc closes palette before panel", async ({ page }) => {
  await unlock(page);
  await page.getByRole("row", { name: /RESEND_API_KEY/ }).click();
  await page.keyboard.press("Control+K");
  await expect(page.getByRole("dialog", { name: "Search" })).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog", { name: "Search" })).toHaveCount(0);
  await expect(page.getByRole("complementary", { name: "RESEND_API_KEY" })).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("complementary", { name: "RESEND_API_KEY" })).toHaveCount(0);
});

test("no palette while locked", async ({ page }) => {
  await page.goto("/#/unlock");
  await page.keyboard.press("Control+K");
  await expect(page.getByRole("dialog", { name: "Search" })).toHaveCount(0);
});

test("global Search pressed while locked opens Search after unlock", async ({ page }) => {
  await page.goto("/#/unlock");
  await expect(page.getByLabel("Master password")).toBeVisible();
  await page.evaluate(() => (window as unknown as { __drakosPrefs: { emit(n: string): void } }).__drakosPrefs.emit("open-search"));
  await page.getByLabel("Master password").fill(FAKE_PASSWORD);
  await page.getByRole("button", { name: "Unlock", exact: true }).click();
  await expect(page.getByRole("dialog", { name: "Search" })).toBeVisible();
});

test("at the smallest window every result can be reached", async ({ page }) => {
  await page.setViewportSize({ width: 960, height: 640 });
  await unlock(page);
  await page.keyboard.press("Control+K");
  const palette = page.getByRole("dialog", { name: "Search" });
  await page.keyboard.type("e");
  const options = palette.getByRole("option");
  await expect(options.nth(7)).toBeAttached();
  const count = await options.count();
  const box = (await palette.boundingBox())!;
  expect(box.y + box.height).toBeLessThanOrEqual(640);
  for (let i = 1; i < count; i++) await page.keyboard.press("ArrowDown");
  const last = options.nth(count - 1);
  await expect(last).toHaveAttribute("aria-selected", "true");
  await expect(last).toBeInViewport({ ratio: 1 });
  const list = (await palette.getByRole("listbox").boundingBox())!;
  const row = (await last.boundingBox())!;
  expect(row.y + row.height).toBeLessThanOrEqual(list.y + list.height + 1);
});

test("the search field shows keyboard focus", async ({ page }) => {
  await unlock(page);
  await page.keyboard.press("Control+K");
  const palette = page.getByRole("dialog", { name: "Search" });
  await expect(palette.getByRole("combobox")).toBeFocused();
  const ring = await palette.locator(".row:has(.pinput)").evaluate((el) => getComputedStyle(el).boxShadow);
  expect(ring).not.toBe("none");
});
