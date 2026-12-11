import { expect, test } from "@playwright/test";
import { shot } from "./support/shot";
import { unlock } from "./support/unlock";

test.beforeEach(async ({ page }) => {
  await unlock(page);
});

test("09 logins", async ({ page }, info) => {
  await page.getByRole("tab", { name: "Logins" }).click();
  await expect(page).toHaveURL(/#\/logins$/);
  await expect(page.getByRole("heading", { name: "GitHub" })).toBeVisible();
  await expect(page.getByText("482 913")).toBeVisible();
  await expect(page.getByText("Weak", { exact: true })).toBeVisible();
  await expect(page.getByText("Updated 12 Nov")).toBeVisible();
  await page.mouse.move(0, 0);
  await shot(page, "09-logins", info);
});

test("selecting a login shows it", async ({ page }) => {
  await page.getByRole("tab", { name: "Logins" }).click();
  await page.getByRole("link", { name: /Vercel/ }).click();
  await expect(page).toHaveURL(/#\/logins\/vercel$/);
  await expect(page.getByRole("heading", { name: "Vercel" })).toBeVisible();
  await expect(page.getByText("One-time code")).toHaveCount(0);
});

test("copy username toasts", async ({ page }) => {
  await page.getByRole("tab", { name: "Logins" }).click();
  await page.getByRole("button", { name: "Copy username" }).click();
  await expect(page.getByText("Copied username")).toBeVisible();
});

test("10 activity", async ({ page }, info) => {
  await page.getByRole("tab", { name: /Activity/ }).click();
  await expect(page).toHaveURL(/#\/activity$/);
  await expect(page.getByRole("heading", { name: "Activity" })).toBeVisible();
  const row = page.getByRole("row", { name: /Stripe test key/ });
  await expect(row.getByText("Needs you")).toBeVisible();
  await expect(page.getByRole("row", { name: /Resend key/ }).getByText("Running")).toBeVisible();
  await row.hover();
  await shot(page, "10-activity", info);
});

test("activity filters", async ({ page }) => {
  await page.goto("/#/activity/running");
  await expect(page.getByRole("row", { name: /Resend key/ })).toBeVisible();
  await expect(page.getByRole("row", { name: /Stripe test key/ })).toHaveCount(0);
  await page.goto("/#/activity/done");
  await expect(page.getByRole("row", { name: /Supabase service key/ })).toBeVisible();
});

test("11 approval", async ({ page }, info) => {
  await page.getByRole("tab", { name: /Activity/ }).click();
  await page.getByRole("row", { name: /Stripe test key/ }).click();
  await expect(page).toHaveURL(/#\/task\/t-stripe$/);
  await expect(page.getByText("Claude says:")).toBeVisible();
  await expect(page.getByText("Add 2 secrets?")).toBeVisible();
  await page.mouse.move(0, 0);
  await shot(page, "11-agent-approval", info);
  await page.getByRole("button", { name: "Approve" }).click();
  await expect(page.locator(".card", { hasText: "Approved" })).toBeVisible();
  await expect(page.getByRole("tab", { name: /Activity/ }).locator(".count")).toHaveCount(0);
});

test("deny records denied", async ({ page }) => {
  await page.goto("/#/task/t-stripe");
  await page.getByRole("button", { name: "Deny" }).click();
  await expect(page.locator(".card", { hasText: "Denied" })).toBeVisible();
  await page.goto("/#/activity");
  await expect(page.getByRole("row", { name: /Stripe test key/ }).getByText("Denied")).toBeVisible();
});

test("always allow adds a rule", async ({ page }) => {
  await page.goto("/#/task/t-stripe");
  await page.getByRole("checkbox", { name: "Always allow stripe.com for harbor" }).click();
  await page.getByRole("button", { name: "Approve" }).click();
  await expect(page.getByText("Approved")).toBeVisible();
});

test("agent filter", async ({ page }) => {
  await page.goto("/#/activity");
  await page.getByRole("button", { name: "All agents" }).click();
  await page.getByRole("menuitemradio", { name: "Codex" }).click();
  await expect(page.getByRole("row", { name: /Rotate Cloudflare token/ })).toBeVisible();
  await expect(page.getByRole("row", { name: /Stripe test key/ })).toHaveCount(0);
});

test("unknown task falls back to activity", async ({ page }) => {
  await page.goto("/#/task/nope");
  await expect(page.getByRole("heading", { name: "Activity" })).toBeVisible();
});
