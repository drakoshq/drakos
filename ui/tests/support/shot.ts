import { expect, type Page, type TestInfo } from "@playwright/test";
import path from "node:path";

/** Save a screenshot for side-by-side review and compare it with the CI baseline. */
export async function shot(page: Page, name: string, info: TestInfo) {
  await page.evaluate(() => document.fonts.ready);
  await page.screenshot({ path: path.join("screens-out", info.project.name, `${name}.png`), animations: "disabled" });
  await expect(page).toHaveScreenshot(`${name}.png`, { animations: "disabled" });
}
