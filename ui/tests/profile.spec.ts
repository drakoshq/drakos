import { expect, test, type Page } from "@playwright/test";
import { FAKE_PASSWORD } from "../src/backend/fake";
import { FAKE_NOW, unlock } from "./support/unlock";

const footer = (page: Page) => page.locator(".side .me");
const avatarSrc = (page: Page) => footer(page).locator("img").getAttribute("src");

/** A fresh vault, through create and the Emergency Kit, so it has no profile yet. */
async function freshVault(page: Page) {
  await page.clock.setFixedTime(FAKE_NOW);
  await page.goto("/?fresh=1");
  await page.getByLabel("Password", { exact: true }).fill(FAKE_PASSWORD);
  await page.getByLabel("Confirm password").fill(FAKE_PASSWORD);
  await page.getByRole("button", { name: "Continue" }).click();
  await page.getByRole("checkbox", { name: "I've saved it somewhere safe" }).click();
  await page.getByRole("button", { name: "Copy Secret Key" }).click();
  await page.getByRole("button", { name: "Open vault" }).click();
  await expect(page).toHaveURL(/#\/secrets\/acme\/api$/);
}

/** Builds an image file in the page, so no binary fixtures live in the repo. */
async function makeImage(page: Page, w: number, h: number, type: string, noise: boolean) {
  const bytes = await page.evaluate(
    async ({ w, h, type, noise }) => {
      const c = document.createElement("canvas");
      c.width = w;
      c.height = h;
      const g = c.getContext("2d")!;
      const grad = g.createLinearGradient(0, 0, w, h);
      grad.addColorStop(0, "#333");
      grad.addColorStop(1, "#ccc");
      g.fillStyle = grad;
      g.fillRect(0, 0, w, h);
      if (noise) {
        const img = g.getImageData(0, 0, w, h);
        for (let i = 0; i < img.data.length; i += 4) img.data[i] = (img.data[i]! + Math.random() * 120) % 256;
        g.putImageData(img, 0, 0);
      }
      const blob = await new Promise<Blob>((done) => c.toBlob((b) => done(b!), type, 0.95));
      return [...new Uint8Array(await blob.arrayBuffer())];
    },
    { w, h, type, noise },
  );
  return Buffer.from(bytes);
}

const SVG = Buffer.from('<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40"><rect width="40" height="40" fill="#888"/></svg>');

async function openProfile(page: Page) {
  await footer(page).click();
  await expect(page.getByRole("heading", { name: "Profile", level: 1 })).toBeVisible();
}

/** Decodes a data URL in the page: its byte size and pixel size. */
const measure = (page: Page, url: string) =>
  page.evaluate(async (url) => {
    const b64 = url.slice(url.indexOf(",") + 1);
    const img = new Image();
    img.src = url;
    await img.decode();
    return { bytes: atob(b64).length, w: img.naturalWidth, h: img.naturalHeight, type: url.slice(5, url.indexOf(";")) };
  }, url);

test("footer shows the profile and opens Settings → Profile", async ({ page }) => {
  await unlock(page);
  await expect(footer(page)).toContainText("Alex Morgan");
  await expect(footer(page)).toContainText("@alex");
  await expect(footer(page)).toHaveAttribute("href", "#/settings/profile");
  await openProfile(page);
  const items = page.getByRole("complementary", { name: "Navigation" }).locator(".nilabel");
  await expect(items.first()).toHaveText("Profile");
  await page.getByRole("tab", { name: "Settings" }).click();
  await expect(page.getByRole("heading", { name: "General", level: 1 })).toBeVisible();
});

test("footer empty state", async ({ page }) => {
  await freshVault(page);
  await expect(footer(page)).toHaveText("Set up profile");
});

test("long names truncate", async ({ page }) => {
  await unlock(page);
  await openProfile(page);
  const name = "Wolfeschlegelsteinhausenbergerdorff Maximiliana Alexandrina Cha";
  await page.getByLabel("Full name").fill(name);
  await page.getByLabel("Full name").press("Enter");
  await page.getByLabel("Username").fill("a".repeat(32));
  await page.getByLabel("Username").press("Enter");
  await expect(footer(page)).toContainText("@" + "a".repeat(32));
  const side = (await page.locator(".side").boundingBox())!;
  expect((await footer(page).boundingBox())!.width).toBeLessThanOrEqual(side.width);
  for (const sel of [".me-name", ".me-user"]) {
    const t = footer(page).locator(sel);
    expect(await t.evaluate((el) => el.scrollWidth > el.clientWidth && getComputedStyle(el).textOverflow === "ellipsis")).toBe(true);
  }
});

test("first save needs both fields", async ({ page }) => {
  await freshVault(page);
  await openProfile(page);
  await page.getByLabel("Full name").fill("Sam Lee");
  await page.getByLabel("Full name").blur();
  await expect(footer(page)).toHaveText("Set up profile");
  await page.locator("input[type=file]").setInputFiles({ name: "me.png", mimeType: "image/png", buffer: await makeImage(page, 40, 40, "image/png", false) });
  await expect(page.locator("main .av img")).toBeVisible();
  await expect(footer(page)).toHaveText("Set up profile");
  await page.getByLabel("Username").fill("sam");
  await page.getByLabel("Username").blur();
  await expect(footer(page)).toContainText("Sam Lee");
  await expect(footer(page)).toContainText("@sam");
  expect(await avatarSrc(page)).toMatch(/^data:image\/(webp|jpeg);base64,/);
});

test("fields save on blur after the first save", async ({ page }) => {
  await unlock(page);
  await openProfile(page);
  await page.getByLabel("Full name").fill("Alex M");
  await page.getByLabel("Full name").blur();
  await expect(footer(page)).toContainText("Alex M");
  await page.getByLabel("Username").fill("a");
  await page.getByLabel("Username").blur();
  await expect(page.getByText("Use 2–32 characters: a–z, 0–9, dots and dashes")).toBeVisible();
  await expect(page.getByLabel("Username")).toHaveAccessibleDescription(/Use 2–32 characters/);
  await expect(footer(page)).toContainText("@alex");
});

test("username as typed", async ({ page }) => {
  await unlock(page);
  await openProfile(page);
  await page.getByLabel("Username").fill("@Alex.M");
  await page.getByLabel("Username").blur();
  await expect(footer(page)).toContainText("@alex.m");
  await expect(page.getByLabel("Username")).toHaveValue("alex.m");
});

test("picture files", async ({ page }) => {
  await unlock(page);
  await openProfile(page);
  const input = page.locator("input[type=file]");

  await input.setInputFiles({ name: "photo.jpg", mimeType: "image/jpeg", buffer: await makeImage(page, 2000, 1500, "image/jpeg", true) });
  await expect(footer(page).locator("img")).toBeVisible();
  const big = await measure(page, (await avatarSrc(page))!);
  expect(big.bytes).toBeLessThanOrEqual(65_536);
  expect([256, 128]).toContain(big.w);
  expect(big.h).toBe(big.w);
  expect(["image/webp", "image/jpeg"]).toContain(big.type);

  await page.getByRole("button", { name: "Remove" }).click();
  await expect(footer(page).locator("img")).toHaveCount(0);
  await input.setInputFiles({ name: "not-an-image.png", mimeType: "image/png", buffer: Buffer.from("just some text") });
  await expect(page.getByText("That file isn't an image")).toBeVisible();
  await expect(footer(page).locator("img")).toHaveCount(0);

  await input.setInputFiles({ name: "logo.svg", mimeType: "image/svg+xml", buffer: SVG });
  await expect(footer(page).locator("img")).toBeVisible();
  expect(await avatarSrc(page)).toMatch(/^data:image\/(webp|jpeg);base64,/);

  // The SVG's avatar is also 256 px: measure only once the tiny one replaced it.
  const before = await avatarSrc(page);
  await input.setInputFiles({ name: "tiny.png", mimeType: "image/png", buffer: await makeImage(page, 1, 1, "image/png", false) });
  await expect(footer(page).locator("img")).not.toHaveAttribute("src", before!);
  await expect(page.getByText("That file isn't an image")).toHaveCount(0);
  expect((await measure(page, (await avatarSrc(page))!)).w).toBe(256);
});

test("remove picture falls back to initials", async ({ page }) => {
  await unlock(page);
  await openProfile(page);
  await expect(page.getByRole("button", { name: "Remove" })).toHaveCount(0);
  await expect(footer(page).locator(".av")).toHaveText("AM");
  await page.locator("input[type=file]").setInputFiles({ name: "me.png", mimeType: "image/png", buffer: await makeImage(page, 40, 40, "image/png", false) });
  await expect(footer(page).locator("img")).toBeVisible();
  await page.getByRole("button", { name: "Remove" }).click();
  await expect(footer(page).locator(".av")).toHaveText("AM");
  await expect(page.getByRole("button", { name: "Remove" })).toHaveCount(0);
});

test("one invalid field doesn't block saving the other", async ({ page }) => {
  await unlock(page);
  await openProfile(page);
  await page.getByLabel("Username").fill("a");
  await page.getByLabel("Username").blur();
  await expect(page.getByText("Use 2–32 characters: a–z, 0–9, dots and dashes")).toBeVisible();
  await page.getByLabel("Full name").fill("Sam Lee");
  await page.getByLabel("Full name").blur();
  await expect(footer(page)).toContainText("Sam Lee");
  await expect(footer(page)).toContainText("@alex");
});
