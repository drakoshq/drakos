import { expect, test, type Page } from "@playwright/test";
import { shot } from "./support/shot";
import { unlock } from "./support/unlock";

async function openShortcuts(page: Page, query = "") {
  await unlock(page, query);
  await page.goto(`/${query}#/settings/shortcuts`);
  await expect(page.getByRole("heading", { name: "Shortcuts" })).toBeVisible();
}

const change = (page: Page, name: string) => page.getByRole("button", { name: `Change ${name}`, exact: true });

test("22 shortcuts", async ({ page }, info) => {
  await openShortcuts(page);
  await expect(change(page, "Open Drakos (anywhere)")).toHaveText("CtrlShiftSpace");
  await expect(change(page, "Search (anywhere)")).toHaveText("CtrlShiftK");
  await expect(change(page, "Search")).toHaveText("CtrlK");
  await expect(change(page, "Settings")).toHaveText("Ctrl,");
  await expect(page.getByText("Secrets · Logins · Activity")).toBeVisible();
  await expect(page.getByRole("button", { name: /^Reset (?!all$)/ })).toHaveCount(0);
  await page.mouse.move(0, 0);
  await shot(page, "22-settings-shortcuts", info);
});

test("23 shortcut record", async ({ page }, info) => {
  await openShortcuts(page);
  await page.evaluate(async () => {
    const s = (window as unknown as { __drakosPrefs: { prefs: Record<string, unknown>; set(p: unknown): Promise<unknown> } }).__drakosPrefs;
    await s.set({ ...s.prefs, shortcuts: { globalSearch: "Mod+Shift+K" } });
  });
  await change(page, "Search (anywhere)").click();
  const rec = page.getByRole("textbox", { name: "Press keys for Search (anywhere)" });
  await expect(rec).toBeFocused();
  await expect(rec).toHaveAttribute("placeholder", "Press keys…");
  await page.mouse.move(0, 0);
  await shot(page, "23-shortcut-record", info);
  await page.keyboard.press("Control+Shift+KeyJ");
  await expect(change(page, "Search (anywhere)")).toHaveText("CtrlShiftJ");
  await expect(page.getByRole("button", { name: "Reset Search (anywhere)" })).toBeVisible();
});

test("refuses a combo used by another action", async ({ page }) => {
  await openShortcuts(page);
  await change(page, "Search").click();
  await page.keyboard.press("Control+KeyL");
  await expect(page.getByText("Used by Lock")).toBeVisible();
  await expect(change(page, "Search")).toHaveText("CtrlK");
});

test("refuses reserved combos", async ({ page }) => {
  await openShortcuts(page);
  await change(page, "Lock").click();
  await page.keyboard.press("Control+KeyC");
  await expect(page.getByText("Reserved")).toBeVisible();
  await expect(change(page, "Lock")).toHaveText("CtrlL");
});

test("Esc cancels recording", async ({ page }) => {
  await openShortcuts(page);
  await change(page, "Lock").click();
  await page.keyboard.press("Escape");
  await expect(change(page, "Lock")).toHaveText("CtrlL");
  await expect(change(page, "Lock")).toBeFocused();
  await expect(page).toHaveURL(/#\/settings\/shortcuts$/);
});

test("Backspace turns a global shortcut off, Reset all restores", async ({ page }) => {
  await openShortcuts(page);
  await change(page, "Open Drakos (anywhere)").click();
  await page.keyboard.press("Backspace");
  await expect(change(page, "Open Drakos (anywhere)")).toHaveText("Off");
  await change(page, "Lock").click();
  await page.keyboard.press("Backspace");
  await expect(page.getByRole("textbox", { name: "Press keys for Lock" })).toBeVisible();
  await page.keyboard.press("Escape");
  await page.getByRole("button", { name: "Reset all" }).click();
  await expect(change(page, "Open Drakos (anywhere)")).toHaveText("CtrlShiftSpace");
});

test("in-app shortcuts work", async ({ page }) => {
  await unlock(page);
  await page.keyboard.press("Control+KeyK");
  await expect(page.getByRole("dialog", { name: "Search" })).toBeVisible();
  await page.keyboard.press("Escape");
  await page.keyboard.press("Control+Digit2");
  await expect(page).toHaveURL(/#\/logins$/);
  await page.keyboard.press("Control+Digit3");
  await expect(page).toHaveURL(/#\/activity$/);
  await page.keyboard.press("Control+Comma");
  await expect(page).toHaveURL(/#\/settings\/general$/);
  await page.keyboard.press("Control+KeyN");
  await expect(page).toHaveURL(/#\/secrets\/acme\/api$/);
  await expect(page.getByRole("dialog", { name: "Add secrets" })).toBeVisible();
  await page.keyboard.press("Escape");
  await page.keyboard.press("Control+Digit1");
  await expect(page).toHaveURL(/#\/secrets\/acme\/api$/);
  await page.keyboard.press("Control+KeyL");
  await expect(page).toHaveURL(/#\/unlock$/);
  await page.keyboard.press("Control+KeyK");
  await expect(page.getByRole("dialog", { name: "Search" })).toHaveCount(0);
});

test("a rebound shortcut moves", async ({ page }) => {
  await openShortcuts(page);
  await change(page, "Search").click();
  await page.keyboard.press("Control+KeyJ");
  await expect(change(page, "Search")).toHaveText("CtrlJ");
  await expect(page.getByRole("button", { name: "Search", exact: true })).toHaveAttribute("aria-keyshortcuts", "Control+J");
  await page.keyboard.press("Control+KeyK");
  await expect(page.getByRole("dialog", { name: "Search" })).toHaveCount(0);
  await page.keyboard.press("Control+KeyJ");
  await expect(page.getByRole("dialog", { name: "Search" })).toBeVisible();
});

test("mac labels", async ({ page }) => {
  await openShortcuts(page, "?platform=macos");
  await expect(change(page, "Search")).toHaveText("⌘K");
  await expect(change(page, "Open Drakos (anywhere)")).toHaveText("⌘⇧Space");
});
