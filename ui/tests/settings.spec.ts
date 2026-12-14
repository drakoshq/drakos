import { expect, test } from "@playwright/test";
import { shot } from "./support/shot";
import { unlock } from "./support/unlock";

test("12 security", async ({ page }, info) => {
  await unlock(page);
  await page.getByRole("tab", { name: "Settings" }).click();
  await expect(page).toHaveURL(/#\/settings\/general$/);
  await page.getByRole("link", { name: "Security" }).click();
  await expect(page).toHaveURL(/#\/settings\/security$/);
  // Biometric rows return with release prep, when they work.
  await expect(page.getByRole("switch", { name: "Windows Hello" })).toHaveCount(0);
  await expect(page.getByRole("switch", { name: "Lock when the PC sleeps" })).toBeChecked();
  await expect(page.getByRole("switch", { name: "Reveal values" })).toHaveCount(0);
  await expect(page.getByText("Changed 7 Dec")).toBeVisible();
  const nav = page.getByRole("complementary", { name: "Navigation" }).locator(".sidenav").getByRole("link");
  await expect(nav).toHaveText(["Profile", "General", "Security", "Agents", "Appearance", "Shortcuts"]);
  await page.mouse.move(0, 0);
  await shot(page, "12-settings-security", info);
});

test("toggles persist for the session", async ({ page }) => {
  await unlock(page);
  await page.goto("/#/settings/security");
  await page.getByRole("switch", { name: "Lock when the PC sleeps" }).click();
  await expect(page.getByRole("switch", { name: "Lock when the PC sleeps" })).not.toBeChecked();
  await page.getByRole("link", { name: "Agents" }).click();
  await page.getByRole("link", { name: "Security" }).click();
  await expect(page.getByRole("switch", { name: "Lock when the PC sleeps" })).not.toBeChecked();
});

test("linux hides biometric rows", async ({ page }) => {
  await unlock(page, "?platform=linux");
  await page.goto("/?platform=linux#/settings/security");
  await expect(page.getByText(/Windows Hello|Touch ID/)).toHaveCount(0);
  await expect(page.getByRole("switch", { name: "Reveal values" })).toHaveCount(0);
  await expect(page.getByRole("switch", { name: "Lock when the computer sleeps" })).toBeVisible();
});

test("mac labels", async ({ page }) => {
  await unlock(page, "?platform=macos");
  await page.goto("/?platform=macos#/settings/security");
  await expect(page.getByRole("switch", { name: "Touch ID" })).toHaveCount(0);
  await expect(page.getByRole("switch", { name: "Lock when the Mac sleeps" })).toBeVisible();
});

test("13 agents", async ({ page, context, browserName }, info) => {
  // The setup command goes on the real clipboard; headless Chromium needs permission.
  if (browserName === "chromium") await context.grantPermissions(["clipboard-read", "clipboard-write"]);
  await unlock(page);
  await page.goto("/#/settings/agents");
  await expect(page.getByText("MCP ready")).toBeVisible();
  await expect(page.getByText(/localhost/)).toHaveCount(0);
  await page.mouse.move(0, 0);
  await shot(page, "13-settings-agents", info);
  await expect(page.getByText("claude.exe").first()).toBeVisible();
  await page.getByRole("button", { name: "Copy setup command" }).click();
  await page.getByRole("menu", { name: "Setup command" }).getByRole("menuitem", { name: "Codex" }).click();
  await expect(page.getByText("Copied setup command")).toBeVisible();
  if (browserName === "chromium") {
    expect(await page.evaluate(() => navigator.clipboard.readText())).toBe("codex mcp add drakos -- drakos mcp");
  }
});

test("15 default agent menu", async ({ page }, info) => {
  await unlock(page);
  await page.goto("/#/settings/agents");
  await page.getByRole("button", { name: "Claude Code", exact: true }).first().click();
  const menu = page.getByRole("menu", { name: "Default agent" });
  await expect(menu.getByText("Your agents")).toBeVisible();
  await expect(menu.getByRole("menuitemradio", { name: /Codex/ })).toBeVisible();
  await expect(menu.getByRole("menuitem", { name: /Local model/ })).toContainText("Ollama not found");
  await expect(menu.getByRole("menuitem", { name: /Your API key/ })).toContainText("Add");
  await page.mouse.move(0, 0);
  await shot(page, "15-default-agent", info);
  await menu.getByRole("menuitemradio", { name: /Codex/ }).click();
  await expect(page.getByRole("button", { name: "Codex", exact: true }).first()).toBeVisible();
});

test("remove an always-allowed rule", async ({ page }) => {
  await unlock(page);
  await page.goto("/#/settings/agents");
  await page.getByRole("button", { name: "Remove stripe.com → harbor" }).click();
  await expect(page.getByText("stripe.com → harbor")).toHaveCount(0);
});

test("auto-lock change updates lock tooltip", async ({ page }) => {
  await unlock(page);
  await page.goto("/#/settings/security");
  await page.getByRole("button", { name: "5 minutes" }).click();
  await page.getByRole("menuitemradio", { name: "15 minutes" }).click();
  await expect(page.getByRole("button", { name: "Lock now · auto-locks after 15 min" })).toBeVisible();
});

test("settings without a page opens general", async ({ page }) => {
  await unlock(page);
  await page.goto("/#/settings");
  await expect(page).toHaveURL(/#\/settings\/general$/);
});
