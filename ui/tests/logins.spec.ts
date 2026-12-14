import { expect, test, type Page } from "@playwright/test";
import { unlock } from "./support/unlock";

test.beforeEach(async ({ page }) => {
  await unlock(page);
  await page.getByRole("tab", { name: "Logins" }).click();
  await expect(page.getByRole("heading", { name: "GitHub" })).toBeVisible();
});

const list = (page: Page) => page.getByRole("list", { name: "Logins" });
const side = (page: Page) => page.getByRole("navigation", { name: "Logins and folders" });

test("sidebar counts and filters", async ({ page }) => {
  await expect(side(page).getByRole("link", { name: /All logins/ })).toContainText("8");
  await side(page).getByRole("link", { name: /Favorites/ }).click();
  await expect(page).toHaveURL(/#\/logins\/favorites$/);
  await expect(list(page).getByRole("link")).toHaveCount(1);
  await side(page).getByRole("link", { name: /Weak passwords/ }).click();
  await expect(page).toHaveURL(/#\/logins\/weak$/);
  await expect(list(page).getByRole("link", { name: /Old forum/ })).toBeVisible();
  await expect(page.getByRole("heading", { name: "Old forum" })).toBeVisible();
  await side(page).getByRole("link", { name: /^Work/ }).click();
  await expect(page).toHaveURL(/#\/logins\/folder\/Work$/);
  await expect(list(page).getByRole("link")).toHaveCount(4);
  await expect(page.getByText("Work", { exact: true }).first()).toBeVisible();
});

test("reveal shows the password until hidden", async ({ page }) => {
  await expect(page.getByText("harbor-quartz-lantern-6")).toHaveCount(0);
  await page.getByRole("button", { name: "Reveal password" }).click();
  await expect(page.getByText("harbor-quartz-lantern-6")).toBeVisible();
  await page.getByRole("button", { name: "Hide password" }).click();
  await expect(page.getByText("harbor-quartz-lantern-6")).toHaveCount(0);
});

test("copy password says when it clears", async ({ page }) => {
  await page.getByRole("button", { name: "Copy password" }).click();
  await expect(page.getByText("Copied password")).toBeVisible();
  await expect(page.getByText("clears in 30s")).toBeVisible();
  await page.getByRole("button", { name: "Copy one-time code" }).click();
  await expect(page.getByText("Copied one-time code")).toBeVisible();
});

test("add a login with a generated password and a one-time code", async ({ page }) => {
  await page.getByRole("button", { name: "Add", exact: true }).click();
  const dialog = page.getByRole("dialog", { name: "Add login" });
  await dialog.getByLabel("Title").fill("Acme");
  await dialog.getByLabel("Website", { exact: true }).fill("acme.dev/login");
  await dialog.getByLabel("Username").fill("alex");
  await dialog.getByRole("button", { name: "Generate password" }).click();
  const password = dialog.getByLabel("Password", { exact: true });
  await expect(password).toHaveValue(/^.{20}$/);
  await dialog.getByRole("slider", { name: "Length" }).fill("32");
  await expect(password).toHaveValue(/^.{32}$/);
  await dialog.getByRole("checkbox", { name: "Symbols" }).click();
  await expect(password).toHaveValue(/^[A-Za-z0-9]{32}$/);
  await dialog.getByLabel("One-time code key").fill("JBSWY3DPEHPK3PXP");
  await dialog.getByRole("button", { name: "No folder" }).click();
  await page.getByRole("menuitemradio", { name: "Work" }).click();
  await dialog.getByRole("button", { name: "Add login" }).click();
  await expect(dialog).toHaveCount(0);
  await expect(page.getByRole("heading", { name: "Acme" })).toBeVisible();
  await expect(page).toHaveURL(/#\/logins\/login-1$/);
  await expect(page.getByText("135 790")).toBeVisible();
  await expect(page.getByText("acme.dev/login")).toBeVisible();
  await expect(side(page).getByRole("link", { name: /^Work/ })).toContainText("5");
});

test("a bad website is refused under its field", async ({ page }) => {
  await page.getByRole("button", { name: "Add", exact: true }).click();
  const dialog = page.getByRole("dialog", { name: "Add login" });
  await dialog.getByLabel("Title").fill("Phish");
  await dialog.getByLabel("Website", { exact: true }).fill("https://github.com@evil.com");
  await dialog.getByRole("button", { name: "Add login" }).click();
  await expect(dialog.getByText("Use a web address like github.com")).toBeVisible();
});

test("edit never shows the password; a new one goes into history", async ({ page }) => {
  await page.getByRole("button", { name: "Edit" }).click();
  const dialog = page.getByRole("dialog", { name: "Edit login" });
  await expect(dialog.getByLabel("Title")).toHaveValue("GitHub");
  const password = dialog.getByLabel("Password", { exact: true });
  await expect(password).toHaveValue("");
  await expect(password).toHaveAttribute("placeholder", "Unchanged");
  await expect(dialog.getByText("Set up")).toBeVisible();
  await password.fill("a-brand-new-long-password");
  await dialog.getByRole("button", { name: "Save" }).click();
  await expect(dialog).toHaveCount(0);
  await expect(page.getByText("Password history")).toBeVisible();
  await page.getByRole("button", { name: "Restore" }).click();
  await expect(page.getByText("Restored")).toBeVisible();
  await page.getByRole("button", { name: "Reveal password" }).click();
  await expect(page.getByText("harbor-quartz-lantern-6")).toBeVisible();
});

test("remove the one-time code", async ({ page }) => {
  await page.getByRole("button", { name: "Edit" }).click();
  const dialog = page.getByRole("dialog", { name: "Edit login" });
  await dialog.getByRole("button", { name: "Remove one-time code" }).click();
  await expect(dialog.getByLabel("One-time code key")).toBeVisible();
  await dialog.getByRole("button", { name: "Save" }).click();
  await expect(page.getByText("One-time code")).toHaveCount(0);
});

test("favourite and delete from More", async ({ page }) => {
  await page.getByRole("link", { name: /Google/ }).click();
  await page.getByRole("button", { name: "More" }).click();
  await page.getByRole("menuitem", { name: "Add to favorites" }).click();
  await expect(side(page).getByRole("link", { name: /Favorites/ })).toContainText("2");
  await page.getByRole("button", { name: "More" }).click();
  await page.getByRole("menuitem", { name: "Delete login" }).click();
  await page.getByRole("dialog", { name: "Delete Google?" }).getByRole("button", { name: "Delete" }).click();
  await expect(page.getByText("Deleted Google")).toBeVisible();
  await expect(list(page).getByRole("link", { name: /Google/ })).toHaveCount(0);
  await expect(side(page).getByRole("link", { name: /All logins/ })).toContainText("7");
});

test("folders: add, rename, delete keeps the logins", async ({ page }) => {
  await side(page).getByRole("button", { name: "New folder" }).click();
  await page.getByRole("dialog", { name: "New folder" }).getByLabel("Name").fill("Clients");
  await page.getByRole("dialog", { name: "New folder" }).getByRole("button", { name: "Create" }).click();
  await expect(side(page).getByRole("link", { name: /^Clients/ })).toBeVisible();
  await side(page).getByRole("button", { name: "Work actions" }).click();
  await page.getByRole("menuitem", { name: "Rename" }).click();
  await page.getByRole("dialog", { name: "Rename folder" }).getByLabel("Name").fill("Job");
  await page.getByRole("dialog", { name: "Rename folder" }).getByRole("button", { name: "Rename" }).click();
  await expect(side(page).getByRole("link", { name: /^Job/ })).toContainText("4");
  await side(page).getByRole("button", { name: "Job actions" }).click();
  await page.getByRole("menuitem", { name: "Delete" }).click();
  await page.getByRole("dialog", { name: "Delete Job?" }).getByRole("button", { name: "Delete" }).click();
  await expect(side(page).getByRole("link", { name: /^Job/ })).toHaveCount(0);
  await expect(side(page).getByRole("link", { name: /All logins/ })).toContainText("8");
});

test("open a website in the browser", async ({ page }) => {
  await page.getByRole("button", { name: "Open github.com" }).click();
  expect(await page.evaluate(() => (globalThis as unknown as { __drakosOpened?: string[] }).__drakosOpened)).toEqual(["https://github.com"]);
});

test("search finds a login by username", async ({ page }) => {
  await page.keyboard.press("Control+K");
  await page.getByRole("combobox", { name: "Search secrets, logins and actions" }).fill("devuser2019");
  await expect(page.getByRole("option", { name: /forum\.example\.com/ })).toBeVisible();
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL(/#\/logins\/oldforum$/);
  await expect(page.getByRole("heading", { name: "Old forum" })).toBeVisible();
});

type Stub = { __drakosBackend: Record<string, (...a: unknown[]) => Promise<unknown>> };
/** Make one backend call answer after `ms`. */
const slow = (page: Page, name: string, ms: number) =>
  page.evaluate(
    ([name, ms]) => {
      const b = (window as unknown as Stub).__drakosBackend;
      const real = b[name]!.bind(b);
      b[name] = async (...a: unknown[]) => {
        const v = await real(...a);
        await new Promise((r) => setTimeout(r, ms));
        return v;
      };
    },
    [name, ms] as const,
  );

test("typing a password wins over one still being generated", async ({ page }) => {
  await slow(page, "generatePassword", 400);
  await page.getByRole("button", { name: "Add", exact: true }).click();
  const dialog = page.getByRole("dialog", { name: "Add login" });
  await dialog.getByRole("button", { name: "Generate password" }).click();
  const password = dialog.getByLabel("Password", { exact: true });
  await password.fill("typed-by-hand-123");
  await page.waitForTimeout(700);
  await expect(password).toHaveValue("typed-by-hand-123");
});

test("a folder called No folder is a folder", async ({ page }) => {
  await page.evaluate(() => (window as unknown as Stub).__drakosBackend.createLoginFolder!("No folder"));
  await page.getByRole("tab", { name: "Settings" }).click();
  await page.getByRole("tab", { name: "Logins" }).click();
  await page.getByRole("button", { name: "Add", exact: true }).click();
  const dialog = page.getByRole("dialog", { name: "Add login" });
  await dialog.getByLabel("Title").fill("Filed");
  await dialog.getByRole("button", { name: "No folder" }).click();
  const options = page.getByRole("menuitemradio", { name: "No folder" });
  await expect(options).toHaveCount(2);
  await options.nth(1).click();
  await dialog.getByRole("button", { name: "Add login" }).click();
  await expect(dialog).toHaveCount(0);
  await expect(side(page).getByRole("link", { name: /^No folder/ })).toContainText("1");
});

test("a revealed password hides when a new one is saved", async ({ page }) => {
  await page.getByRole("button", { name: "Reveal password" }).click();
  await expect(page.getByText("harbor-quartz-lantern-6")).toBeVisible();
  await page.getByRole("button", { name: "Edit" }).click();
  const dialog = page.getByRole("dialog", { name: "Edit login" });
  await dialog.getByLabel("Password", { exact: true }).fill("a-brand-new-long-password");
  await dialog.getByRole("button", { name: "Save" }).click();
  await expect(dialog).toHaveCount(0);
  await expect(page.getByText("harbor-quartz-lantern-6")).toHaveCount(0);
  await expect(page.getByRole("button", { name: "Reveal password" })).toBeVisible();
});

test("a reveal that lands after the window lost focus isn't shown", async ({ page }) => {
  await slow(page, "revealLogin", 400);
  await page.getByRole("button", { name: "Reveal password" }).click();
  await page.evaluate(() => window.dispatchEvent(new Event("blur")));
  await page.waitForTimeout(700);
  await expect(page.getByText("harbor-quartz-lantern-6")).toHaveCount(0);
});
