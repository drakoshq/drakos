import { expect, test } from "@playwright/test";
import { shot } from "./support/shot";
import { unlock } from "./support/unlock";

const PASTE = "STRIPE_SECRET_KEY=a\nSTRIPE_WEBHOOK_SECRET=b\n# payments\nDATABASE_URL=c\nFEATURE_FLAGS";

test.beforeEach(async ({ page }) => {
  await unlock(page);
});

test("04 copy shows toast", async ({ page }, info) => {
  const row = page.getByRole("row", { name: /JWT_SIGNING_SECRET/ });
  await row.hover();
  await row.getByRole("button", { name: "Copy value" }).click();
  await expect(page.getByText("Copied JWT_SIGNING_SECRET")).toBeVisible();
  await expect(page.getByText("· clears in 30s")).toBeVisible();
  await expect(page.getByRole("row", { name: /NEXT_PUBLIC_URL/ })).toBeVisible();
  await expect(page.getByText("Inherited from acme")).toBeVisible();
  await row.hover();
  await shot(page, "04-secrets", info);
});

test("05 detail panel", async ({ page }, info) => {
  await page.getByRole("row", { name: /RESEND_API_KEY/ }).click();
  const panel = page.getByRole("complementary", { name: "RESEND_API_KEY" });
  await expect(panel).toBeVisible();
  await expect(panel.getByText("acme / api · last used 2h ago")).toBeVisible();
  await expect(panel.getByText("Rotated by Claude")).toBeVisible();
  await expect(panel.getByText("20 Nov")).toBeVisible();
  await expect(page.getByRole("columnheader", { name: "Value" })).toHaveCount(0);
  await page.mouse.move(0, 0);
  await shot(page, "05-secret-detail", info);
  await page.keyboard.press("Escape");
  await expect(panel).toHaveCount(0);
  await expect(page.getByRole("columnheader", { name: "Value" })).toHaveCount(1);
});

test("05 Set opens the dialog for that environment", async ({ page }) => {
  await page.getByRole("row", { name: /RESEND_API_KEY/ }).click();
  await page.getByRole("complementary", { name: "RESEND_API_KEY" }).getByRole("button", { name: "Set" }).click();
  const dialog = page.getByRole("dialog", { name: "Add secrets" });
  await expect(dialog.getByRole("button", { name: "Staging" })).toBeVisible();
  await expect(dialog.getByLabel("Name")).toHaveValue("RESEND_API_KEY");
});

test("an inherited secret says where it lives, and its owner's panel can delete it", async ({ page }) => {
  await page.getByRole("row", { name: /NEXT_PUBLIC_URL/ }).click();
  const panel = page.getByRole("complementary", { name: "NEXT_PUBLIC_URL" });
  await expect(panel.getByText("Inherited from acme", { exact: true })).toBeVisible();
  // Delete and Restore only work where the secret lives.
  await expect(panel.getByRole("button", { name: "Restore" })).toHaveCount(0);
  await panel.getByRole("button", { name: "More" }).click();
  await expect(page.getByRole("menuitem", { name: "Delete secret" })).toHaveCount(0);
  await expect(page.getByRole("menuitem", { name: "Override in api" })).toBeVisible();
  await page.getByRole("menuitem", { name: "Open in acme" }).click();
  await expect(page).toHaveURL(/#\/secrets\/acme$/);
  const owner = page.getByRole("complementary", { name: "NEXT_PUBLIC_URL" });
  await expect(owner.getByText("Inherited from acme")).toHaveCount(0);
  await owner.getByRole("button", { name: "More" }).click();
  await page.getByRole("menuitem", { name: "Delete secret" }).click();
  await page.getByRole("dialog").getByRole("button", { name: "Delete" }).click();
  await expect(page.getByText("Deleted NEXT_PUBLIC_URL")).toBeVisible();
});

test("a delete confirmation belongs to the secret it was opened for", async ({ page }) => {
  await page.getByRole("row", { name: /RESEND_API_KEY/ }).click();
  await page.getByRole("complementary", { name: "RESEND_API_KEY" }).getByRole("button", { name: "More" }).click();
  await page.getByRole("menuitem", { name: "Delete secret" }).click();
  await expect(page.getByRole("dialog", { name: "Delete RESEND_API_KEY?" })).toBeVisible();
  // Another secret is picked while the confirmation is open (the dialog doesn't trap clicks on rows).
  await page.getByRole("row", { name: /JWT_SIGNING_SECRET/ }).dispatchEvent("click");
  await expect(page.getByRole("complementary", { name: "JWT_SIGNING_SECRET" })).toBeVisible();
  await expect(page.getByRole("dialog")).toHaveCount(0);
});

test("overriding an inherited secret goes through the Add dialog", async ({ page }) => {
  await page.getByRole("row", { name: /NEXT_PUBLIC_URL/ }).click();
  await page.getByRole("complementary", { name: "NEXT_PUBLIC_URL" }).getByRole("button", { name: "More" }).click();
  await page.getByRole("menuitem", { name: "Override in api" }).click();
  const dialog = page.getByRole("dialog", { name: "Add secrets" });
  await expect(dialog.getByLabel("Name")).toHaveValue("NEXT_PUBLIC_URL");
});

test("06 paste .env", async ({ page }, info) => {
  await page.getByRole("button", { name: "Add", exact: true }).click();
  await page.getByRole("menuitem", { name: "Paste .env" }).click();
  const dialog = page.getByRole("dialog", { name: "Add secrets" });
  await dialog.getByRole("textbox").fill(PASTE);
  await dialog.getByRole("textbox").blur();
  await expect(dialog.getByText("Line 5 has no value")).toBeVisible();
  await expect(dialog.getByText("Replaces current value")).toBeVisible();
  await expect(dialog.getByRole("button", { name: "Add 3 secrets" })).toBeDisabled();
  await page.mouse.move(0, 0);
  await shot(page, "06-add-secrets", info);
});

test("06 submit adds rows", async ({ page }) => {
  await page.getByRole("button", { name: "Add", exact: true }).click();
  await page.getByRole("menuitem", { name: "Paste .env" }).click();
  const dialog = page.getByRole("dialog", { name: "Add secrets" });
  await dialog.getByRole("textbox").fill("NEW_ONE=1\nNEW_TWO=2");
  await dialog.getByRole("button", { name: "Add 2 secrets" }).click();
  await expect(dialog).toHaveCount(0);
  await expect(page.getByText("Added 2 secrets")).toBeVisible();
  await expect(page.getByRole("row", { name: /NEW_ONE/ })).toBeVisible();
  await expect(page.getByRole("row", { name: /NEW_TWO/ })).toBeVisible();
});

test("saving waits for the preview of what's typed now", async ({ page }) => {
  // Previews answer slowly; the Add button mustn't act on the last one.
  await page.evaluate(() => {
    const b = (window as unknown as { __drakosBackend: Record<string, (...a: unknown[]) => Promise<unknown>> }).__drakosBackend;
    const real = b.previewEnv!.bind(b);
    b.previewEnv = async (...a: unknown[]) => {
      const v = await real(...a);
      await new Promise((r) => setTimeout(r, 400));
      return v;
    };
  });
  await page.getByRole("button", { name: "Add", exact: true }).click();
  await page.getByRole("menuitem", { name: "Paste .env" }).click();
  const dialog = page.getByRole("dialog", { name: "Add secrets" });
  const box = dialog.getByRole("textbox");
  await box.fill("NEW_ONE=1");
  await expect(dialog.getByRole("button", { name: "Add secret" })).toBeEnabled();
  await box.fill("NEW_ONE=1\nNEW_TWO=2");
  await expect(dialog.getByRole("button", { name: /^Add/ })).toBeDisabled();
  await expect(dialog.getByRole("button", { name: "Add 2 secrets" })).toBeEnabled();
});

test("a preview that fails says so and blocks saving", async ({ page }) => {
  await page.evaluate(() => {
    const b = (window as unknown as { __drakosBackend: Record<string, (...a: unknown[]) => Promise<unknown>> }).__drakosBackend;
    b.previewEnv = () => Promise.reject(new Error("The app isn't answering"));
  });
  await page.getByRole("button", { name: "Add", exact: true }).click();
  await page.getByRole("menuitem", { name: "Paste .env" }).click();
  const dialog = page.getByRole("dialog", { name: "Add secrets" });
  await dialog.getByRole("textbox").fill("NEW_ONE=1");
  await expect(dialog.getByText("The app isn't answering")).toBeVisible();
  await expect(dialog.getByRole("button", { name: /^Add/ })).toBeDisabled();
});

test("Enter in the value adds one secret", async ({ page }) => {
  await page.getByRole("button", { name: "Add", exact: true }).click();
  await page.getByRole("menuitem", { name: "One secret" }).click();
  const dialog = page.getByRole("dialog", { name: "Add secrets" });
  await dialog.getByLabel("Name").fill("ENTER_KEY");
  await dialog.getByLabel("Value").fill("v");
  await dialog.getByLabel("Value").press("Enter");
  await expect(dialog).toHaveCount(0);
  await expect(page.getByText("Added 1 secret")).toBeVisible();
  await expect(page.getByRole("row", { name: /ENTER_KEY/ })).toBeVisible();
});

test("Tab closes a menu and moves on instead of walking its items", async ({ page }) => {
  const add = page.getByRole("button", { name: "Add", exact: true });
  await add.click();
  await expect(page.getByRole("menu")).toBeVisible();
  await page.keyboard.press("Tab");
  await expect(page.getByRole("menu")).toHaveCount(0);
  // Focus went on to the next control, and closing didn't pull it back.
  await expect(add).not.toBeFocused();
  await expect(page.locator(":focus")).toHaveCount(1);
  await add.click();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("menu")).toHaveCount(0);
  await expect(add).toBeFocused();
});

test("06 one secret validates the name", async ({ page }) => {
  await page.getByRole("button", { name: "Add", exact: true }).click();
  await page.getByRole("menuitem", { name: "One secret" }).click();
  const dialog = page.getByRole("dialog", { name: "Add secrets" });
  await dialog.getByLabel("Name").fill("lower-case");
  await dialog.getByLabel("Value").fill("x");
  await expect(dialog.getByText("Use A–Z, 0–9 and _")).toBeVisible();
  await expect(dialog.getByRole("button", { name: "Add secret" })).toBeDisabled();
  await dialog.getByLabel("Name").fill("GOOD_NAME");
  await dialog.getByRole("button", { name: "Add secret" }).click();
  await expect(page.getByText("Added 1 secret")).toBeVisible();
});

test("Esc closes the dialog and returns focus to Add", async ({ page }) => {
  await page.getByRole("button", { name: "Add", exact: true }).click();
  await page.getByRole("menuitem", { name: "One secret" }).click();
  await expect(page.getByRole("dialog")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(page.getByRole("button", { name: "Add", exact: true })).toBeFocused();
});

test("07 empty project", async ({ page }, info) => {
  await page.getByRole("link", { name: /portfolio/ }).click();
  await expect(page).toHaveURL(/#\/secrets\/portfolio$/);
  await expect(page.getByText("No secrets yet")).toBeVisible();
  await page.mouse.move(0, 0);
  await shot(page, "07-empty-project", info);
});

test("tree collapses and expands", async ({ page }) => {
  await page.getByRole("button", { name: "Collapse acme", exact: true }).click();
  await expect(page.getByRole("link", { name: /^web/ })).toHaveCount(0);
  await page.getByRole("button", { name: "Expand acme", exact: true }).click();
  await expect(page.getByRole("link", { name: /^web/ })).toBeVisible();
});

test("reveal hides after 20 s", async ({ page }) => {
  await page.clock.install({ time: new Date("2026-12-07T12:00:00Z") });
  await page.reload();
  await page.getByLabel("Master password").fill("orbit-velvet-lantern-crisp");
  await page.getByRole("button", { name: "Unlock", exact: true }).click();
  await page.getByRole("row", { name: /DATABASE_URL/ }).click();
  const panel = page.getByRole("complementary", { name: "DATABASE_URL" });
  await panel.getByRole("button", { name: "Reveal Production" }).click();
  await expect(panel.getByText("database_url_production_example")).toBeVisible();
  await page.clock.runFor(20_000);
  await expect(panel.getByText("database_url_production_example")).toHaveCount(0);
});

test("keyboard: open panel and close with Esc returns focus", async ({ page }) => {
  const row = page.getByRole("row", { name: /RESEND_API_KEY/ });
  await row.focus();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("complementary", { name: "RESEND_API_KEY" })).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("complementary", { name: "RESEND_API_KEY" })).toHaveCount(0);
  await expect(row).toBeFocused();
});

test("lock drops the open panel", async ({ page }) => {
  await page.getByRole("row", { name: /RESEND_API_KEY/ }).click();
  await page.getByRole("button", { name: /Lock now/ }).click();
  await page.getByLabel("Master password").fill("orbit-velvet-lantern-crisp");
  await page.getByRole("button", { name: "Unlock", exact: true }).click();
  await expect(page.getByRole("complementary", { name: "RESEND_API_KEY" })).toHaveCount(0);
});
