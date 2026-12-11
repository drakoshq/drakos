import { expect, test, type Page } from "@playwright/test";
import { FAKE_PASSWORD } from "../src/backend/fake";
import { unlock } from "./support/unlock";

const calls = (page: Page) => page.evaluate(() => (window as unknown as { __drakosWindowCalls?: string[] }).__drakosWindowCalls ?? []);
const group = (page: Page) => page.getByRole("group", { name: "Window" });

for (const platform of ["windows", "linux"]) {
  test(`drawn buttons on ${platform}`, async ({ page }) => {
    await unlock(page, `?platform=${platform}`);
    const buttons = group(page).getByRole("button");
    await expect(buttons).toHaveCount(3);
    expect(await buttons.evaluateAll((els) => els.map((e) => e.getAttribute("aria-label")))).toEqual(["Close", "Minimise", "Maximise"]);
    const box = (await buttons.first().boundingBox())!;
    expect(box.x).toBe(16);
    expect([box.width, box.height]).toEqual([12, 12]);
    // Centred like the rest of the bar (the lock button).
    const lock = (await page.locator(".top").getByRole("button", { name: /Lock now/ }).boundingBox())!;
    expect(box.y + box.height / 2).toBeCloseTo(lock.y + lock.height / 2, 0);
  });
}

test("no drawn buttons on mac", async ({ page }) => {
  await unlock(page, "?platform=macos");
  await expect(group(page)).toHaveCount(0);
  expect(await page.locator(".top").evaluate((el) => getComputedStyle(el).paddingLeft)).toBe("84px");
});

test("buttons call the window", async ({ page }) => {
  await unlock(page, "?platform=windows");
  await group(page).getByRole("button", { name: "Minimise" }).click();
  expect(await calls(page)).toEqual(["minimize"]);
  await group(page).getByRole("button", { name: "Maximise" }).click();
  expect(await calls(page)).toEqual(["minimize", "toggleMaximize"]);
  await expect(group(page).getByRole("button", { name: "Restore" })).toBeVisible();
  await group(page).getByRole("button", { name: "Restore" }).click();
  await expect(group(page).getByRole("button", { name: "Maximise" })).toBeVisible();
  await group(page).getByRole("button", { name: "Close" }).click();
  expect(await calls(page)).toEqual(["minimize", "toggleMaximize", "toggleMaximize", "close"]);
});

test("colours only on hover", async ({ page }) => {
  await unlock(page, "?platform=windows");
  const bg = (name: string) => group(page).getByRole("button", { name }).evaluate((el) => getComputedStyle(el).backgroundColor);
  await page.mouse.move(700, 450);
  expect(await bg("Close")).toBe(await bg("Minimise"));
  await group(page).hover();
  expect(await bg("Close")).not.toBe(await bg("Minimise"));
  expect(await bg("Close")).toBe("rgb(255, 95, 87)");
});

test("bar controls still click", async ({ page }) => {
  await unlock(page, "?platform=windows");
  await page.getByRole("button", { name: "Search" }).click();
  await expect(page.getByRole("dialog")).toBeVisible();
  await page.keyboard.press("Escape");
  await page.locator(".top").getByRole("button", { name: /Lock now/ }).click();
  await expect(page.getByLabel("Master password")).toBeVisible();
});

for (const platform of ["windows", "macos", "linux"]) {
  test(`top bar drags on ${platform}`, async ({ page }) => {
    await unlock(page, `?platform=${platform}`);
    const top = page.locator(".top");
    await expect(top).toHaveAttribute("data-tauri-drag-region", /.*/);
    for (const sel of [".mark", ".crumbs", ".grow"]) {
      await expect(top.locator(sel).first()).toHaveAttribute("data-tauri-drag-region", /.*/);
    }
  });
}

test("gate screens get the strip", async ({ page }) => {
  const strip = async (platform: string) => {
    const s = page.locator(".gatebar");
    await expect(s).toHaveAttribute("data-tauri-drag-region", /.*/);
    expect((await s.boundingBox())!.height).toBe(52);
    await expect(group(page)).toHaveCount(platform === "macos" ? 0 : 1);
  };
  for (const platform of ["windows", "macos", "linux"]) {
    await page.goto(`/?platform=${platform}#/unlock`);
    await expect(page.getByLabel("Master password")).toBeVisible();
    await strip(platform);
  }
  await page.goto("/?fresh=1&platform=windows");
  await expect(page.getByText("Step 1 of 2")).toBeVisible();
  await strip("windows");
  await page.getByLabel("Password", { exact: true }).fill(FAKE_PASSWORD);
  await page.getByLabel("Confirm password").fill(FAKE_PASSWORD);
  await page.getByRole("button", { name: "Continue" }).click();
  await expect(page).toHaveURL(/#\/kit$/);
  await strip("windows");
});
