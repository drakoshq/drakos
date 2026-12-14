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
  const row = page.getByRole("row", { name: /STRIPE_SECRET_KEY/ });
  await expect(row.getByText("Needs you")).toBeVisible();
  await expect(page.getByRole("row", { name: /RESEND_API_KEY/ }).getByText("Running")).toBeVisible();
  await expect(page.getByRole("row", { name: /GOOGLE_CLIENT_ID/ }).getByText("Expired")).toBeVisible();
  await row.hover();
  await shot(page, "10-activity", info);
});

test("activity filters", async ({ page }) => {
  await page.goto("/#/activity/running");
  await expect(page.getByRole("row", { name: /RESEND_API_KEY/ })).toBeVisible();
  await expect(page.getByRole("row", { name: /STRIPE_SECRET_KEY/ })).toHaveCount(0);
  await page.goto("/#/activity/done");
  await expect(page.getByRole("row", { name: /SUPABASE_SERVICE_KEY/ })).toBeVisible();
  await expect(page.getByRole("row", { name: /GOOGLE_CLIENT_ID/ })).toBeVisible();
});

test("11 approval", async ({ page }, info) => {
  await page.getByRole("tab", { name: /Activity/ }).click();
  await page.getByRole("row", { name: /STRIPE_SECRET_KEY/ }).click();
  await expect(page).toHaveURL(/#\/task\/t-stripe$/);
  await expect(page.getByText("Add 1 secret?")).toBeVisible();
  // The program is what the OS reported; the agent's name is only its claim.
  await expect(page.locator(".card").getByText("claude.exe")).toBeVisible();
  await expect(page.getByTitle("The name the agent gave")).toContainText("Claude Code");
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
  await expect(page.getByRole("row", { name: /STRIPE_SECRET_KEY/ }).getByText("Denied")).toBeVisible();
});

const RULE = "stripe.com → harbor / development";

test("always allow adds a rule for that environment, once, and the secret is saved", async ({ page }) => {
  // Start without the fixture's rule for this scope.
  await page.goto("/#/settings/agents");
  await page.getByRole("button", { name: `Remove ${RULE}` }).click();
  await expect(page.getByText(RULE, { exact: true })).toHaveCount(0);

  await page.goto("/#/task/t-stripe");
  await page.getByRole("checkbox", { name: "Always allow stripe.com for harbor / development, for 30 days", exact: true }).click();
  await page.getByRole("button", { name: "Approve" }).click();
  await expect(page.locator(".card", { hasText: "Approved" })).toBeVisible();

  await page.goto("/#/settings/agents");
  await expect(page.getByText(RULE, { exact: true })).toHaveCount(1);
  await expect(page.getByText("Claude Code · claude.exe · until 6 Jan")).toBeVisible();
  // The approved secret is in the vault.
  await page.goto("/#/secrets/harbor");
  await expect(page.getByRole("row", { name: /STRIPE_SECRET_KEY/ }).getByText("Not set")).toHaveCount(0);
});

test("approving with always allow when the rule exists doesn't add another", async ({ page }) => {
  await page.goto("/#/task/t-stripe");
  await page.getByRole("checkbox", { name: /^Always allow stripe\.com/ }).click();
  await page.getByRole("button", { name: "Approve" }).click();
  await expect(page.locator(".card", { hasText: "Approved" })).toBeVisible();
  await page.goto("/#/settings/agents");
  await expect(page.getByText(RULE, { exact: true })).toHaveCount(1);
});

test("a capture request says what it waits for and can be cancelled", async ({ page }) => {
  await page.goto("/#/task/t-resend");
  await expect(page.getByText("Claude says:")).toBeVisible();
  await expect(page.getByText("Needs the browser extension, not released yet")).toBeVisible();
  await expect(page.getByRole("button", { name: "Approve" })).toHaveCount(0);
  await page.getByRole("button", { name: "Cancel request" }).click();
  await expect(page.locator(".card", { hasText: "Denied" })).toBeVisible();
});

test("agent filter", async ({ page }) => {
  await page.goto("/#/activity");
  await page.getByRole("button", { name: "All agents" }).click();
  await page.getByRole("menuitemradio", { name: "Codex" }).click();
  await expect(page.getByRole("row", { name: /CLOUDFLARE_API_TOKEN/ })).toBeVisible();
  await expect(page.getByRole("row", { name: /STRIPE_SECRET_KEY/ })).toHaveCount(0);
});

test("a task list that fails to load says so, with a retry", async ({ page }) => {
  type Stub = { __drakosBackend: { tasks(): Promise<unknown> }; __tasksFail: boolean };
  await page.evaluate(() => {
    const w = window as unknown as Stub;
    const real = w.__drakosBackend.tasks.bind(w.__drakosBackend);
    w.__tasksFail = true;
    w.__drakosBackend.tasks = () => (w.__tasksFail ? Promise.reject(new Error("The app isn't answering")) : real());
  });
  await page.goto("/#/activity");
  const failed = page.getByRole("alert").filter({ hasText: "Couldn't load activity" });
  await expect(failed).toContainText("The app isn't answering");
  await expect(page.getByText("No tasks")).toHaveCount(0);
  await page.evaluate(() => ((window as unknown as Stub).__tasksFail = false));
  await page.getByRole("button", { name: "Try again" }).click();
  await expect(page.getByRole("row", { name: /STRIPE_SECRET_KEY/ })).toBeVisible();
  await expect(failed).toHaveCount(0);
});

test("an agent named All agents is its own filter", async ({ page }) => {
  await page.evaluate(() => {
    const b = (window as unknown as { __drakosBackend: { tasks(): Promise<{ tasks: { agentName: string }[] }> } }).__drakosBackend;
    const real = b.tasks.bind(b);
    b.tasks = async () => {
      const list = await real();
      list.tasks[0]!.agentName = "All agents";
      return list;
    };
  });
  await page.goto("/#/activity");
  const all = await page.getByRole("row").count();
  await page.getByRole("button", { name: "All agents" }).click();
  await expect(page.getByRole("menuitemradio", { name: "All agents" })).toHaveCount(2);
  await page.getByRole("menuitemradio", { name: "All agents" }).nth(1).click();
  // The header and that agent's one task.
  await expect(page.getByRole("row")).toHaveCount(2);
  await page.getByRole("button", { name: "All agents" }).click();
  await page.getByRole("menuitemradio", { name: "All agents" }).first().click();
  await expect(page.getByRole("row")).toHaveCount(all);
});

test("unknown task falls back to activity", async ({ page }) => {
  await page.goto("/#/task/nope");
  await expect(page.getByRole("heading", { name: "Activity" })).toBeVisible();
});
