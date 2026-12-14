import { expect, test, type Page } from "@playwright/test";
import { FAKE_PASSWORD, FAKE_SECRET_KEY } from "../src/backend/fake";
import { FAKE_NOW, unlock } from "./support/unlock";

const side = (page: Page) => page.getByRole("complementary", { name: "Navigation" });

async function projectMenu(page: Page, name: string) {
  const row = page.locator(".ni", { has: page.getByRole("link", { name: new RegExp(`^${name}(?![a-z-])`) }) }).first();
  await row.hover();
  await row.getByRole("button", { name: `${name} actions` }).click();
}

async function nameDialog(page: Page, title: string, name: string, action = "Create") {
  const dialog = page.getByRole("dialog", { name: title });
  await dialog.getByLabel("Name").fill(name);
  await dialog.getByRole("button", { name: action, exact: true }).click();
}

test("new project and subfolder", async ({ page }) => {
  await unlock(page);
  await page.getByRole("button", { name: "New project" }).click();
  await nameDialog(page, "New project", "orbit");
  await expect(page).toHaveURL(/#\/secrets\/orbit$/);
  await expect(page.getByRole("heading", { name: "orbit", exact: true })).toBeVisible();
  await expect(page.getByText("No secrets yet")).toBeVisible();

  await projectMenu(page, "orbit");
  await page.getByRole("menuitem", { name: "New subfolder" }).click();
  await nameDialog(page, "New subfolder", "web");
  await expect(page).toHaveURL(/#\/secrets\/orbit\/web$/);
  await expect(page.getByRole("heading", { name: "web", exact: true })).toBeVisible();
  await expect(side(page).locator('a[href="#/secrets/orbit/web"]')).toBeVisible();

  // Names are unique among siblings, ignoring case.
  await page.getByRole("button", { name: "New project" }).click();
  await nameDialog(page, "New project", "ORBIT");
  await expect(page.getByRole("dialog").getByText("Name taken")).toBeVisible();
});

test("rename and delete a project", async ({ page }) => {
  await unlock(page);
  await projectMenu(page, "ledger");
  await page.getByRole("menuitem", { name: "Rename" }).click();
  const dialog = page.getByRole("dialog", { name: "Rename project" });
  await expect(dialog.getByLabel("Name")).toHaveValue("ledger");
  await dialog.getByLabel("Name").fill("books");
  await dialog.getByRole("button", { name: "Rename" }).click();
  await expect(side(page).getByRole("link", { name: /^books/ })).toBeVisible();
  await expect(side(page).getByRole("link", { name: /^ledger/ })).toHaveCount(0);

  await projectMenu(page, "books");
  await page.getByRole("menuitem", { name: "Delete" }).click();
  const confirm = page.getByRole("dialog", { name: "Delete books?" });
  await expect(confirm.getByText("Its secrets are deleted too.")).toBeVisible();
  await confirm.getByRole("button", { name: "Delete" }).click();
  await expect(side(page).getByRole("link", { name: /^books/ })).toHaveCount(0);
  await expect(page.getByText("Deleted books")).toBeVisible();
});

test("delete refuses a project with subfolders", async ({ page }) => {
  await unlock(page);
  await projectMenu(page, "harbor");
  await page.getByRole("menuitem", { name: "Delete" }).click();
  await page.getByRole("dialog", { name: "Delete harbor?" }).getByRole("button", { name: "Delete" }).click();
  await expect(page.getByText("Delete its subfolders first")).toBeVisible();
  await expect(side(page).getByRole("link", { name: /^harbor/ })).toBeVisible();
});

async function openSecret(page: Page, name: string) {
  await page.getByRole("row", { name: new RegExp(name) }).first().click();
  await expect(page.getByRole("complementary", { name })).toBeVisible();
  return page.getByRole("complementary", { name });
}

test("set a value and see history", async ({ page }) => {
  await unlock(page);
  const panel = await openSecret(page, "DATABASE_URL");
  await panel.getByRole("button", { name: "More" }).click();
  await page.getByRole("menuitem", { name: "Set value" }).click();
  const dialog = page.getByRole("dialog", { name: "Add secrets" });
  await expect(dialog.getByLabel("Name")).toHaveValue("DATABASE_URL");
  await dialog.getByLabel("Value").fill("postgres://new");
  await dialog.getByRole("button", { name: "Add secret" }).click();
  await expect(panel.getByText("Edited by you")).toBeVisible();
});

test("restore an old version", async ({ page }) => {
  await unlock(page);
  const panel = await openSecret(page, "RESEND_API_KEY");
  // The newest row is the current value: nothing to restore there.
  const rows = panel.locator(".hist");
  await expect(rows.first().getByRole("button", { name: "Restore" })).toHaveCount(0);
  await rows.nth(1).hover();
  await rows.nth(1).getByRole("button", { name: "Restore" }).click();
  await expect(page.getByText("Restored")).toBeVisible();
  await expect(rows.first()).toContainText("Edited by you");
  await expect(rows).toHaveCount(4);
});

test("delete a secret", async ({ page }) => {
  await unlock(page);
  const panel = await openSecret(page, "JWT_SIGNING_SECRET");
  await panel.getByRole("button", { name: "More" }).click();
  await page.getByRole("menuitem", { name: "Delete secret" }).click();
  await page.getByRole("dialog", { name: "Delete JWT_SIGNING_SECRET?" }).getByRole("button", { name: "Delete" }).click();
  await expect(page.getByRole("complementary", { name: "JWT_SIGNING_SECRET" })).toHaveCount(0);
  await expect(page.getByRole("row", { name: /JWT_SIGNING_SECRET/ })).toHaveCount(0);
  await expect(page.getByText("Deleted JWT_SIGNING_SECRET")).toBeVisible();
});

test("unlock asks for the Secret Key when the keychain has none", async ({ page }) => {
  await page.clock.setFixedTime(FAKE_NOW);
  await page.goto("/?needsSecretKey#/unlock");
  await expect(page.getByLabel("Secret Key")).toBeVisible();
  await page.getByLabel("Master password").fill(FAKE_PASSWORD);
  await page.getByLabel("Secret Key").fill(FAKE_SECRET_KEY.toLowerCase());
  await page.getByRole("button", { name: "Unlock", exact: true }).click();
  await expect(page).toHaveURL(/#\/secrets\/acme\/api$/);
});

test("wrong secret key message", async ({ page }) => {
  await page.clock.setFixedTime(FAKE_NOW);
  await page.goto("/?needsSecretKey#/unlock");
  await page.getByLabel("Master password").fill(FAKE_PASSWORD);
  // Not a Secret Key at all (too short): the key is what's wrong.
  await page.getByLabel("Secret Key").fill("A3-AAAAAA-AAAA");
  await page.getByRole("button", { name: "Unlock", exact: true }).click();
  await expect(page.getByText("Wrong Secret Key")).toBeVisible();
  await page.getByLabel("Master password").fill("nope");
  await page.getByLabel("Secret Key").fill(FAKE_SECRET_KEY);
  await page.getByRole("button", { name: "Unlock", exact: true }).click();
  await expect(page.getByText("Wrong password")).toBeVisible();
  await expect(page.getByText("Wrong Secret Key")).toHaveCount(0);
});

test("without the flag there is no Secret Key field", async ({ page }) => {
  await page.clock.setFixedTime(FAKE_NOW);
  await page.goto("/#/unlock");
  await expect(page.getByLabel("Master password")).toBeVisible();
  await expect(page.getByLabel("Secret Key")).toHaveCount(0);
});

test("empty vault shows Create a project", async ({ page }) => {
  await page.clock.setFixedTime(FAKE_NOW);
  await page.goto("/?empty#/unlock");
  await page.getByLabel("Master password").fill(FAKE_PASSWORD);
  await page.getByRole("button", { name: "Unlock", exact: true }).click();
  await expect(page.getByRole("heading", { name: "No projects yet" })).toBeVisible();
  await page.getByRole("button", { name: "Create a project" }).click();
  await nameDialog(page, "New project", "first");
  await expect(page).toHaveURL(/#\/secrets\/first$/);
  await expect(page.getByText("No secrets yet")).toBeVisible();
});

test("General shows the vault file and Back up", async ({ page }) => {
  await unlock(page);
  await page.goto("/#/settings/general");
  await expect(page.getByText("~/Drakos/vault.drakos")).toBeVisible();
  await page.getByRole("button", { name: "Show" }).click();
  await page.getByRole("button", { name: "Back up" }).click();
  await expect(page.getByText("Backed up")).toBeVisible();
});

test("biometric rows are hidden", async ({ page }) => {
  await unlock(page);
  await page.goto("/#/settings/security");
  await expect(page.getByRole("heading", { name: "Security" })).toBeVisible();
  await expect(page.getByText("Unlock with face or fingerprint")).toHaveCount(0);
  await expect(page.getByText("Reveal values")).toHaveCount(0);
  await page.getByRole("button", { name: "Download" }).click();
  await expect(page.getByText("Saved Emergency Kit")).toBeVisible();
});

test("paste .env goes through the app's parser", async ({ page }) => {
  await unlock(page);
  await page.getByRole("button", { name: "Add" }).click();
  await page.getByRole("menuitem", { name: "Paste .env" }).click();
  const dialog = page.getByRole("dialog", { name: "Add secrets" });
  await dialog.getByLabel(".env contents").fill("NEW_ONE=1\nNEW_TWO=2");
  await dialog.getByRole("button", { name: "Add 2 secrets" }).click();
  await expect(page.getByText("Added 2 secrets")).toBeVisible();
  await expect(page.getByRole("row", { name: /NEW_ONE/ })).toBeVisible();
});

test("a well-formed but wrong Secret Key doesn't blame the password", async ({ page }) => {
  // The app can't tell which half was wrong when both were typed.
  await page.clock.setFixedTime(FAKE_NOW);
  await page.goto("/?needsSecretKey#/unlock");
  await page.getByLabel("Master password").fill(FAKE_PASSWORD);
  await page.getByLabel("Secret Key").fill("A3-222222-222222-222222-222222-222222");
  await page.getByRole("button", { name: "Unlock", exact: true }).click();
  await expect(page.getByText("Wrong password or Secret Key")).toBeVisible();
});

type Hook = { __drakosPrefs: { emit(name: string): void }; __drakosBackend: { lock(): Promise<void> } };
/** The app locks (tray, auto-lock, sleep), then tells the window. */
const emitLocked = (page: Page) =>
  page.evaluate(async () => {
    const w = window as unknown as Hook;
    await w.__drakosBackend.lock();
    w.__drakosPrefs.emit("locked");
  });

test("a stale locked event doesn't close a vault that's open", async ({ page }) => {
  await unlock(page);
  // A lock from an earlier session, announced after the user was back in.
  await page.evaluate(() => (window as unknown as Hook).__drakosPrefs.emit("locked"));
  // Long enough for the window to ask the app and act on the answer.
  await page.waitForTimeout(500);
  await expect(page.getByRole("button", { name: "Add" })).toBeVisible();
  await expect(page.getByLabel("Master password")).toHaveCount(0);
});

test("the app locking clears a revealed value and an open dialog", async ({ page }) => {
  await unlock(page);
  const panel = await openSecret(page, "RESEND_API_KEY");
  await panel.getByRole("button", { name: "Reveal Production" }).click();
  await expect(panel.getByText("resend_api_key_production_example")).toBeVisible();
  await emitLocked(page);
  await expect(page.getByLabel("Master password")).toBeVisible();
  await expect(page.getByText("resend_api_key_production_example")).toHaveCount(0);

  await page.getByLabel("Master password").fill(FAKE_PASSWORD);
  await page.getByRole("button", { name: "Unlock", exact: true }).click();
  await page.getByRole("button", { name: "Add" }).click();
  await page.getByRole("menuitem", { name: "One secret" }).click();
  await page.getByRole("dialog", { name: "Add secrets" }).getByLabel("Value").fill("typed-but-not-saved");
  await emitLocked(page);
  await expect(page.getByLabel("Master password")).toBeVisible();
  await expect(page.getByRole("dialog")).toHaveCount(0);
});

type Emit = { __drakosPrefs: { emit(name: string): void } };

test("a failed Kit lookup keeps the unlock screen instead of opening the vault", async ({ page }) => {
  await page.clock.setFixedTime(FAKE_NOW);
  await page.goto("/#/unlock");
  await page.evaluate(() => {
    const b = (window as unknown as { __drakosBackend: { kitKey(): Promise<string | null> } }).__drakosBackend;
    b.kitKey = () => Promise.reject(new Error("Couldn't read the vault"));
  });
  await page.getByLabel("Master password").fill(FAKE_PASSWORD);
  await page.getByRole("button", { name: "Unlock", exact: true }).click();
  await expect(page.getByText("Couldn't read the vault")).toBeVisible();
  await expect(page.getByLabel("Master password")).toBeVisible();
  await expect(page.getByRole("button", { name: "Add" })).toHaveCount(0);
});

test("a pending Emergency Kit comes back after a lock and unlock", async ({ page }) => {
  await page.goto("/?fresh=1");
  await page.getByLabel("Password", { exact: true }).fill(FAKE_PASSWORD);
  await page.getByLabel("Confirm password").fill(FAKE_PASSWORD);
  await page.getByRole("button", { name: "Continue" }).click();
  await expect(page).toHaveURL(/#\/kit$/);
  // Locked from the tray before the Kit was confirmed.
  await page.evaluate(() => (window as unknown as Emit).__drakosPrefs.emit("lock"));
  await expect(page).toHaveURL(/#\/unlock$/);
  await page.getByLabel("Master password").fill(FAKE_PASSWORD);
  await page.getByRole("button", { name: "Unlock", exact: true }).click();
  await expect(page).toHaveURL(/#\/kit$/);
  await expect(page.getByText("A3-7KQ2PX-9WMD4R-")).toBeVisible();
});

test("a field's error is its description", async ({ page }) => {
  await page.goto("/#/unlock");
  await page.getByLabel("Master password").fill("wrong");
  await page.getByRole("button", { name: "Unlock", exact: true }).click();
  await expect(page.getByLabel("Master password")).toHaveAccessibleDescription("Wrong password");
});

test("a long paste keeps the Add button on screen", async ({ page }) => {
  await page.setViewportSize({ width: 1024, height: 640 });
  await unlock(page);
  await page.getByRole("button", { name: "Add" }).click();
  await page.getByRole("menuitem", { name: "Paste .env" }).click();
  const dialog = page.getByRole("dialog", { name: "Add secrets" });
  const lines = Array.from({ length: 30 }, (_, i) => `KEY_${i}=v${i}`).join("\n");
  await dialog.getByLabel(".env contents").fill(lines);
  await expect(dialog.getByRole("button", { name: "Add 30 secrets" })).toBeInViewport();
});

test("a chosen option says it's chosen", async ({ page }) => {
  await unlock(page);
  await page.getByRole("button", { name: "Add" }).click();
  await page.getByRole("menuitem", { name: "Paste .env" }).click();
  const dialog = page.getByRole("dialog", { name: "Add secrets" });
  await dialog.getByTitle("Environment").click();
  await expect(page.getByRole("menuitemradio", { name: "Production" })).toHaveAttribute("aria-checked", "true");
  await expect(page.getByRole("menuitemradio", { name: "Staging" })).toHaveAttribute("aria-checked", "false");
});

const row = (page: Page, name: string) => side(page).locator(".ni", { has: page.getByRole("link", { name: new RegExp(`^${name}(?![a-z-])`) }) }).first();
const left = async (l: ReturnType<Page["locator"]>) => (await l.boundingBox())!.x;

test("rows line up with their heading", async ({ page }) => {
  await unlock(page);
  const head = side(page).getByText("Projects", { exact: true });
  const headText = await head.evaluate((el) => {
    const r = document.createRange();
    r.selectNodeContents(el.firstChild!);
    return r.getBoundingClientRect().x;
  });
  expect(Math.abs((await left(row(page, "ledger").locator("svg").first())) - headText)).toBeLessThanOrEqual(1);
});

test("chevron only with subfolders, at the end", async ({ page }) => {
  await unlock(page);
  const harbor = row(page, "harbor");
  const chev = harbor.getByRole("button", { name: /^(Expand|Collapse) harbor$/ });
  await expect(chev).toHaveCount(1);
  expect(await left(chev)).toBeGreaterThan(await left(harbor.locator(".n")));
  await expect(row(page, "ledger").getByRole("button", { name: /^(Expand|Collapse)/ })).toHaveCount(0);
});

test("subfolder labels line up with the parent's label", async ({ page }) => {
  await unlock(page);
  const harbor = row(page, "harbor");
  await harbor.getByRole("button", { name: "Expand harbor" }).click();
  const parent = await left(harbor.locator(".nilabel"));
  expect(Math.abs((await left(row(page, "mobile").locator(".nilabel"))) - parent)).toBeLessThanOrEqual(1);
});

test("row menu and chevron don't overlap", async ({ page }) => {
  await unlock(page);
  const harbor = row(page, "harbor");
  await harbor.hover();
  const menu = (await harbor.getByRole("button", { name: "harbor actions" }).boundingBox())!;
  const chev = (await harbor.getByRole("button", { name: /^(Expand|Collapse) harbor$/ }).boundingBox())!;
  expect(menu.x + menu.width <= chev.x || chev.x + chev.width <= menu.x).toBe(true);
});

test("title shown once", async ({ page }) => {
  await unlock(page);
  const head = page.locator("main .phead");
  await expect(head.locator("h1")).toHaveText("api");
  await expect(head.getByText("acme / api")).toHaveCount(0);
  await page.getByRole("link", { name: /portfolio/ }).click();
  await expect(page.getByText("No secrets yet")).toBeVisible();
  await expect(page.locator("main .phead").getByText("No secrets", { exact: true })).toHaveCount(0);
});
