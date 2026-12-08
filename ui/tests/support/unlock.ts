import { expect, type Page } from "@playwright/test";
import { FAKE_PASSWORD } from "../../src/backend/fake";

export const FAKE_NOW = new Date("2026-12-07T12:00:00Z");

/** Open the app at the unlock screen and unlock with the fake password. */
export async function unlock(page: Page, query = "") {
  await page.clock.setFixedTime(FAKE_NOW);
  await page.goto(`/${query}#/unlock`);
  await page.getByLabel("Master password").fill(FAKE_PASSWORD);
  await page.getByRole("button", { name: "Unlock", exact: true }).click();
  await expect(page).toHaveURL(/#\/secrets\/acme\/api$/);
}
