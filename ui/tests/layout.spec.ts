import { expect, test } from "@playwright/test";
import { unlock } from "./support/unlock";

// Each route and the last breadcrumb its screen shows once it has rendered.
const SCREENS: Record<string, string> = {
  "#/secrets/acme/api": "api",
  "#/secrets/ledger": "ledger",
  "#/secrets/portfolio": "portfolio",
  "#/logins": "Logins",
  "#/activity": "Activity",
  "#/task/t-stripe": "STRIPE_SECRET_KEY",
  "#/settings/security": "Security",
  "#/settings/agents": "Agents",
};
const READY = Object.keys(SCREENS);
// Routes whose screens arrive in later tasks; their fixme is removed when they land.
const LATER: string[] = [];

/** Go to `hash` and wait for that screen, not the previous one, to render. */
async function go(page: import("@playwright/test").Page, hash: string) {
  await page.evaluate((h) => (location.hash = h), hash);
  await expect(page).toHaveURL(new RegExp(hash.replace(/\//g, "\\/") + "$"));
  if (SCREENS[hash]) await expect(page.locator(".crumbs b")).toHaveText(SCREENS[hash]);
}

for (const hash of [...READY, ...LATER]) {
  test(`no horizontal scroll at minimum window size ${hash}`, async ({ page }) => {
    test.fixme(LATER.includes(hash), "screen not built yet");
    await page.setViewportSize({ width: 1024, height: 640 });
    await unlock(page);
    await go(page, hash);
    await expect
      .poll(() => page.evaluate(() => [...document.querySelectorAll("main, .app, .body")].every((el) => el.scrollWidth <= el.clientWidth + 1)))
      .toBe(true);
  });

  test(`every icon-only button has a tooltip ${hash}`, async ({ page }) => {
    test.fixme(LATER.includes(hash), "screen not built yet");
    await unlock(page);
    await go(page, hash);
    await expect
      .poll(() =>
        page.evaluate(() =>
          [...document.querySelectorAll("button")]
            .filter((b) => !b.textContent?.trim())
            .filter((b) => !b.getAttribute("aria-label") || !b.getAttribute("title"))
            .map((b) => b.outerHTML.slice(0, 80)),
        ),
      )
      .toEqual([]);
  });
}

test("long names truncate with a tooltip", async ({ page }) => {
  await unlock(page);
  await go(page, "#/secrets/ledger");
  const name = "A_VERY_LONG_SECRET_NAME_FOR_LAYOUT_TESTS_THAT_KEEPS_GOING_TO_64";
  await page.setViewportSize({ width: 1024, height: 640 });
  const cell = page.locator("td.name", { hasText: name });
  await expect(cell).toHaveAttribute("title", name);
  expect(await cell.evaluate((el) => el.scrollWidth > el.clientWidth)).toBe(true);
});
