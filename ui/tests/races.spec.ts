import { expect, test, type Page } from "@playwright/test";
import { unlock } from "./support/unlock";

// Late, failed and overlapping backend answers: each test slows or refuses one
// fake backend call and checks the screen keeps telling the truth.

type Backend = Record<string, (...a: unknown[]) => Promise<unknown>>;
type Hooked = { __drakosBackend: Backend; __calls: Record<string, number> };

/** Wrap a backend call: count it, delay it by `ms`, or make it fail. */
const stub = (page: Page, name: string, opts: { ms?: number; fail?: string }) =>
  page.evaluate(
    ([name, ms, fail]) => {
      const w = window as unknown as Hooked;
      const b = w.__drakosBackend;
      const real = b[name]!.bind(b);
      w.__calls = w.__calls ?? {};
      w.__calls[name] = 0;
      b[name] = async (...a: unknown[]) => {
        w.__calls[name]! += 1;
        if (ms) await new Promise((r) => setTimeout(r, ms));
        if (fail) throw new Error(fail);
        return real(...a);
      };
    },
    [name, opts.ms ?? 0, opts.fail ?? ""] as const,
  );
const calls = (page: Page, name: string) => page.evaluate((n) => (window as unknown as Hooked).__calls[n], name);

test("Enter twice in a name dialog creates the project once", async ({ page }) => {
  await unlock(page);
  await stub(page, "createProject", { ms: 400 });
  await page.getByRole("button", { name: "New project" }).click();
  const dialog = page.getByRole("dialog", { name: "New project" });
  await dialog.getByLabel("Name").fill("orbit");
  await dialog.getByLabel("Name").press("Enter");
  await dialog.getByLabel("Name").press("Enter");
  await expect(page).toHaveURL(/#\/secrets\/orbit$/);
  expect(await calls(page, "createProject")).toBe(1);
});

test("a row's copy that fails says so", async ({ page }) => {
  await unlock(page);
  await stub(page, "copySecret", { fail: "The clipboard isn't available" });
  const row = page.getByRole("row", { name: /RESEND_API_KEY/ });
  await row.hover();
  await row.getByRole("button", { name: "Copy value" }).click();
  await expect(page.getByText("The clipboard isn't available")).toBeVisible();
  await expect(page.getByText("Copied RESEND_API_KEY")).toHaveCount(0);
});

test("a vault name typed before it loads is kept", async ({ page }) => {
  await unlock(page);
  await stub(page, "workspace", { ms: 500 });
  await page.goto("/#/settings/general");
  const field = page.getByLabel("Vault name");
  await field.fill("Typed early");
  await page.waitForTimeout(800);
  await expect(field).toHaveValue("Typed early");
});

test("a slow picture save doesn't undo a name saved meanwhile", async ({ page }) => {
  await unlock(page);
  await page.goto("/#/settings/profile");
  await expect(page.getByLabel("Full name")).toHaveValue("Alex Morgan");
  // The first save (the picture) is slow; the name's save comes after it.
  await page.evaluate(() => {
    const b = (window as unknown as Hooked).__drakosBackend;
    const real = b.setProfile!.bind(b);
    let first = true;
    b.setProfile = async (...a: unknown[]) => {
      if (first) {
        first = false;
        await new Promise((r) => setTimeout(r, 400));
      }
      return real(...a);
    };
  });
  const svg = '<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40"><rect width="40" height="40" fill="#888"/></svg>';
  await page.locator("input[type=file]").setInputFiles({ name: "me.svg", mimeType: "image/svg+xml", buffer: Buffer.from(svg) });
  await expect(page.locator("main .av img")).toBeVisible();
  await page.getByLabel("Full name").fill("Sam Lee");
  await page.getByLabel("Full name").press("Enter");
  await page.waitForTimeout(800);
  const saved = (await page.evaluate(() => (window as unknown as Hooked).__drakosBackend.profile!())) as { fullName: string; picture: string | null };
  expect(saved.fullName).toBe("Sam Lee");
  expect(saved.picture).toMatch(/^data:image\//);
});

test("Remove wins over a picture still being read", async ({ page }) => {
  await unlock(page);
  await page.goto("/#/settings/profile");
  const svg = (fill: string) =>
    Buffer.from(`<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40"><rect width="40" height="40" fill="${fill}"/></svg>`);
  const input = page.locator("input[type=file]");
  await input.setInputFiles({ name: "a.svg", mimeType: "image/svg+xml", buffer: svg("#888") });
  await expect(page.getByRole("button", { name: "Remove" })).toBeVisible();
  // Decoding the next file takes a while.
  await page.evaluate(() => {
    const real = HTMLImageElement.prototype.decode;
    HTMLImageElement.prototype.decode = async function () {
      await new Promise((r) => setTimeout(r, 400));
      return real.call(this);
    };
  });
  await input.setInputFiles({ name: "b.svg", mimeType: "image/svg+xml", buffer: svg("#246") });
  await page.getByRole("button", { name: "Remove" }).click();
  await page.waitForTimeout(800);
  await expect(page.locator("main .av img")).toHaveCount(0);
  const saved = (await page.evaluate(() => (window as unknown as Hooked).__drakosBackend.profile!())) as { picture: string | null };
  expect(saved.picture).toBeNull();
});

test("a refused setting says so and shows what's saved", async ({ page }) => {
  await unlock(page);
  await page.goto("/#/settings/security");
  const sleep = page.getByRole("switch", { name: "Lock when the PC sleeps" });
  await expect(sleep).toBeChecked();
  await stub(page, "updateSetting", { fail: "The vault changed on disk. Try again" });
  await sleep.click();
  await expect(page.getByText("The vault changed on disk. Try again")).toBeVisible();
  await expect(sleep).toBeChecked();
});

test("Add on an empty vault doesn't open a dialog for a project that isn't there", async ({ page }) => {
  await unlock(page, "?empty");
  await expect(page.getByRole("heading", { name: "No projects yet" })).toBeVisible();
  await page.keyboard.press("Control+KeyN");
  await page.waitForTimeout(300);
  await expect(page.getByRole("dialog", { name: "Add secrets" })).toHaveCount(0);
  // Nor later, for the first project made.
  await page.getByRole("button", { name: "Create a project" }).click();
  const dialog = page.getByRole("dialog", { name: "New project" });
  await dialog.getByLabel("Name").fill("first");
  await dialog.getByRole("button", { name: "Create", exact: true }).click();
  await expect(page).toHaveURL(/#\/secrets\/first$/);
  await page.waitForTimeout(300);
  await expect(page.getByRole("dialog", { name: "Add secrets" })).toHaveCount(0);
});

test("a reveal that lands after the window lost focus isn't shown", async ({ page }) => {
  await unlock(page);
  await stub(page, "reveal", { ms: 400 });
  await page.getByRole("row", { name: /RESEND_API_KEY/ }).first().click();
  const panel = page.getByRole("complementary", { name: "RESEND_API_KEY" });
  await panel.getByRole("button", { name: "Reveal Production" }).click();
  await page.evaluate(() => window.dispatchEvent(new Event("blur")));
  await page.waitForTimeout(700);
  await expect(panel.getByText("resend_api_key_production_example")).toHaveCount(0);
});
