import { expect, test, type Page } from "@playwright/test";
import { shot } from "./support/shot";
import { unlock } from "./support/unlock";

const cssVar = (page: Page, name: string) =>
  page.evaluate((n) => getComputedStyle(document.documentElement).getPropertyValue(n).trim(), name);

async function openAppearance(page: Page, query = "?scheme=dark") {
  await unlock(page, query);
  await page.goto(`/${query}#/settings/appearance`);
  await expect(page.getByRole("heading", { name: "Appearance" })).toBeVisible();
}

async function duplicateJade(page: Page) {
  await page.getByRole("button", { name: "Duplicate Jade" }).click();
  const dialog = page.getByRole("dialog", { name: "Create theme" });
  await expect(dialog).toBeVisible();
  return dialog;
}

const file = (text: string) => ({ name: "theme.json", mimeType: "application/json", buffer: Buffer.from(text) });

test("18 create theme", async ({ page }, info) => {
  await openAppearance(page);
  await page.getByRole("radio", { name: "Jade" }).click();
  const dialog = await duplicateJade(page);
  await expect(dialog.getByLabel("Name")).toHaveValue("Jade copy");
  await expect(dialog.getByRole("radio", { name: "Green" })).toHaveAttribute("aria-checked", "true");
  await expect(dialog.getByLabel("Accent hex")).toHaveValue("#1FAE6C");
  await expect(dialog.getByText("50%")).toBeVisible();
  await page.mouse.move(0, 0);
  await shot(page, "18-create-theme", info);
  await dialog.getByRole("button", { name: "Create" }).click();
  await expect(dialog).toHaveCount(0);
  await expect(page.getByRole("radio", { name: "Jade copy" })).toHaveAttribute("aria-checked", "true");
  expect(await cssVar(page, "--acc")).toBe("#1fae6c");
});

test("a new accent recolours the app", async ({ page }) => {
  await openAppearance(page);
  await page.getByRole("button", { name: "Create theme" }).click();
  const dialog = page.getByRole("dialog", { name: "Create theme" });
  await dialog.getByLabel("Name").fill("Mine");
  await dialog.getByLabel("Accent hex").fill("#3f8f4a");
  await dialog.getByRole("button", { name: "Create" }).click();
  expect(await cssVar(page, "--acc")).toBe("#3f8f4a");
});

test("validates name and hex", async ({ page }) => {
  await openAppearance(page);
  const dialog = await duplicateJade(page);
  const create = dialog.getByRole("button", { name: "Create" });
  await dialog.getByLabel("Name").fill("");
  await expect(create).toBeDisabled();
  await dialog.getByLabel("Name").fill("jade");
  await expect(dialog.getByText("Name taken")).toBeVisible();
  await expect(create).toBeDisabled();
  await dialog.getByLabel("Name").fill("Fern");
  await dialog.getByLabel("Accent hex").fill("#12");
  await expect(dialog.getByText("Use #RRGGBB")).toBeVisible();
  await expect(create).toBeDisabled();
  await dialog.getByLabel("Accent hex").fill("#123456");
  await expect(create).toBeEnabled();
});

test("edit, export and delete", async ({ page }) => {
  await openAppearance(page);
  await (await duplicateJade(page)).getByRole("button", { name: "Create" }).click();
  await page.getByRole("button", { name: "Jade copy options" }).click();
  await page.getByRole("menuitem", { name: "Edit" }).click();
  const edit = page.getByRole("dialog", { name: "Edit theme" });
  await edit.getByLabel("Name").fill("Fern");
  await edit.getByRole("button", { name: "Save" }).click();
  await expect(page.getByRole("radio", { name: "Fern" })).toBeVisible();

  await page.getByRole("button", { name: "Fern options" }).click();
  await page.getByRole("menuitem", { name: "Export" }).click();
  await expect(page.getByText("Exported Fern")).toBeVisible();
  const exported = await page.evaluate(() => (window as unknown as { __drakosPrefs: { lastExport: string } }).__drakosPrefs.lastExport);
  expect(JSON.parse(exported)).toEqual({ drakosTheme: 1, name: "Fern", accent: "#1fae6c", tint: 50 });

  await page.getByRole("button", { name: "Fern options" }).click();
  await page.getByRole("menuitem", { name: "Delete" }).click();
  await expect(page.getByRole("radio", { name: "Fern" })).toHaveCount(0);
});

test("built-in themes have no options menu", async ({ page }) => {
  await openAppearance(page);
  await expect(page.getByRole("button", { name: /options$/ })).toHaveCount(0);
});

test("deleting the active theme selects Drakos", async ({ page }) => {
  await openAppearance(page);
  await (await duplicateJade(page)).getByRole("button", { name: "Create" }).click();
  await expect(page.getByRole("radio", { name: "Jade copy" })).toHaveAttribute("aria-checked", "true");
  await page.getByRole("button", { name: "Jade copy options" }).click();
  await page.getByRole("menuitem", { name: "Delete" }).click();
  await expect(page.getByRole("radio", { name: "Drakos" })).toHaveAttribute("aria-checked", "true");
  expect(await cssVar(page, "--acc")).toBe("#0071f6");
});

test("import", async ({ page }) => {
  await openAppearance(page);
  await page.getByTestId("theme-file").setInputFiles(file('{"drakosTheme":1,"name":"Moss","accent":"#3f8f4a","tint":40}'));
  await expect(page.getByRole("radio", { name: "Moss" })).toBeVisible();
  await page.getByTestId("theme-file").setInputFiles(file('{"name":"nope"}'));
  await expect(page.getByText("Not a Drakos theme")).toBeVisible();
});

test("an imported name that's taken gets a number", async ({ page }) => {
  await openAppearance(page);
  await page.getByTestId("theme-file").setInputFiles(file('{"drakosTheme":1,"name":"Jade","accent":"#3f8f4a","tint":40}'));
  await expect(page.getByRole("radio", { name: "Jade 2" })).toBeVisible();
});

test("limit of 20", async ({ page }) => {
  await openAppearance(page);
  await page.evaluate(async () => {
    const store = (window as unknown as { __drakosPrefs: { prefs: Record<string, unknown>; set(p: unknown): Promise<unknown> } }).__drakosPrefs;
    const customThemes = Array.from({ length: 20 }, (_, k) => ({ id: (0x10000000 + k).toString(16), name: `T${k}`, accent: "#445566", tint: 50 }));
    await store.set({ ...store.prefs, customThemes });
  });
  await page.reload();
  await unlock(page, "?scheme=dark");
  await page.goto("/?scheme=dark#/settings/appearance");
  await expect(page.getByRole("radio", { name: "T19" })).toBeVisible();
  for (const name of ["Create theme", "Import"]) {
    const b = page.getByRole("button", { name, exact: true });
    await expect(b).toBeDisabled();
    await expect(b).toHaveAttribute("title", "Up to 20 themes");
  }
  await expect(page.getByRole("button", { name: "Duplicate Jade" })).toBeDisabled();
});

test("a failed theme add isn't saved along with the next one", async ({ page }) => {
  await openAppearance(page);
  // The first save is slow and then refused; later saves go through.
  await page.evaluate(() => {
    const store = (window as unknown as { __drakosPrefs: { set(p: unknown): Promise<unknown> } }).__drakosPrefs;
    const real = store.set.bind(store);
    let calls = 0;
    store.set = async (p) => {
      calls += 1;
      if (calls > 1) return real(p);
      await new Promise((r) => setTimeout(r, 300));
      throw new Error("refused");
    };
  });
  await page.getByTestId("theme-file").setInputFiles(file('{"drakosTheme":1,"name":"Moss","accent":"#3f8f4a","tint":40}'));
  await expect(page.getByRole("radio", { name: "Moss" })).toBeVisible();
  await page.getByTestId("theme-file").setInputFiles(file('{"drakosTheme":1,"name":"Fern","accent":"#3f6f8a","tint":30}'));
  await expect(page.getByText("Couldn't save")).toBeVisible();
  await expect(page.getByRole("radio", { name: "Fern" })).toBeVisible();
  await expect(page.getByRole("radio", { name: "Moss" })).toHaveCount(0);
  const saved = await page.evaluate(
    () => (window as unknown as { __drakosPrefs: { prefs: { customThemes: { name: string }[] } } }).__drakosPrefs.prefs.customThemes.map((t) => t.name),
  );
  expect(saved).toEqual(["Fern"]);
});
