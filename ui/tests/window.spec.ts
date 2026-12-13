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

test("mac leaves the bar to the system's drag region", async ({ page }) => {
  await unlock(page, "?platform=macos");
  await expect(page.locator(".top")).toHaveAttribute("data-tauri-drag-region", "deep");
});

for (const platform of ["windows", "linux"]) {
  // Dragging starts only once the pointer moves, so a double-click still reaches
  // the page (a window manager takes the pointer as soon as a drag starts).
  test(`bar drags and double-click maximises on ${platform}`, async ({ page }) => {
    await unlock(page, `?platform=${platform}`);
    const bar = (await page.locator(".top > .grow").boundingBox())!;
    const at = { x: bar.x + bar.width / 2, y: bar.y + bar.height / 2 };
    await page.mouse.move(at.x, at.y);
    await page.mouse.down();
    await page.mouse.up();
    expect(await calls(page)).toEqual([]);
    await page.mouse.down();
    await page.mouse.move(at.x + 20, at.y + 10, { steps: 4 });
    await page.mouse.up();
    expect(await calls(page)).toEqual(["startDragging"]);
    await page.mouse.dblclick(at.x, at.y);
    expect(await calls(page)).toEqual(["startDragging", "toggleMaximize"]);
    await expect(group(page).getByRole("button", { name: "Restore" })).toBeVisible();
    // The bar's own controls never drag or maximise.
    const search = (await page.getByRole("button", { name: "Search" }).boundingBox())!;
    await page.mouse.move(search.x + 10, search.y + 10);
    await page.mouse.down();
    await page.mouse.move(search.x + 40, search.y + 20, { steps: 4 });
    await page.mouse.up();
    await page.keyboard.press("Escape");
    await page.getByRole("button", { name: "Search" }).dblclick();
    expect(await calls(page)).toEqual(["startDragging", "toggleMaximize"]);
  });
}

test("gate screens get the strip", async ({ page }) => {
  const strip = async (platform: string) => {
    const s = page.locator(".gatebar");
    if (platform === "macos") await expect(s).toHaveAttribute("data-tauri-drag-region", "deep");
    else await expect(s).not.toHaveAttribute("data-tauri-drag-region", /.*/);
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

test("buttons go grey again after a click", async ({ page }) => {
  await unlock(page, "?platform=windows");
  const bg = (name: string) => group(page).getByRole("button", { name }).evaluate((el) => getComputedStyle(el).backgroundColor);
  await group(page).getByRole("button", { name: "Minimise" }).click();
  await page.mouse.move(700, 450);
  expect(await bg("Close")).toBe(await bg("Minimise"));
  expect(await bg("Close")).not.toBe("rgb(255, 95, 87)");
  // Keyboard focus still shows the colours.
  await group(page).getByRole("button", { name: "Close" }).focus();
  await page.keyboard.press("Tab");
  await page.keyboard.press("Shift+Tab");
  expect(await bg("Close")).toBe("rgb(255, 95, 87)");
});

test("while the app is starting, the window can still be moved and closed", async ({ page }) => {
  await page.goto("/?hang=1&platform=windows");
  await expect(group(page)).toBeVisible();
  await expect(page.locator(".gatebar")).toBeVisible();
});
