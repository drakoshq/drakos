// The frameless window, driven with real OS input where WebDriver can't reach.
import { spawnSync } from "node:child_process";
import { $, browser, expect } from "@wdio/globals";
import { doubleClick, drag, probe, restore, windowRect, windowState, type Point, type Rect } from "../support/osInput";
import { enterVault, freshVault, invoke, restartApp, unlockWith, PASSWORD } from "../support/vault";
import { cliPath } from "../wdio.conf";

const status = () => spawnSync(cliPath, ["status"], { encoding: "utf8" }).status;
const button = (name: string) => $(`.wc button[aria-label="${name}"]`);

async function waitFor(check: () => boolean | Promise<boolean>, ms: number) {
  const end = Date.now() + ms;
  while (Date.now() < end) {
    if (await check()) return true;
    await new Promise((r) => setTimeout(r, 250));
  }
  return check();
}

/** A point inside a page element, in screen pixels. */
async function screenPoint(selector: string, dx = 0.5, dy = 0.5): Promise<Point> {
  const { x, y, dpr } = await browser.execute(
    (sel: string, fx: number, fy: number) => {
      const r = document.querySelector(sel)!.getBoundingClientRect();
      return { x: r.left + r.width * fx, y: r.top + r.height * fy, dpr: window.devicePixelRatio };
    },
    selector,
    dx,
    dy,
  );
  const w = windowRect();
  return { x: Math.round(w.x + x * dpr), y: Math.round(w.y + y * dpr) };
}

const near = (a: number, b: number, by = 4) => Math.abs(a - b) <= by;

/** Wait for the window's rect to pass `ok`; on failure, say where it was and where it went. */
async function expectRect(before: Rect, ok: (r: Rect) => boolean, detail = "") {
  let last = windowRect();
  const passed = await waitFor(() => ok((last = windowRect())), 5000);
  if (!passed) throw new Error(`window went from ${JSON.stringify(before)} to ${JSON.stringify(last)}
${detail}`);
}
const win = process.platform === "win32";

/** A text field by its label (labels point at their input with `for`). */
async function field(label: string) {
  const id = await $(`label=${label}`).getAttribute("for");
  return $(`[id="${id}"]`);
}

/** The sidebar profile's text, read from the page (WebKitWebDriver's getText can come back empty here). */
const footerText = () => browser.execute(() => document.querySelector(".side .me")?.textContent ?? "");

/** Turn "keep running when the window closes" on or off, through the app's own preferences command. */
async function keepRunning(on: boolean) {
  const { prefs } = await invoke<{ prefs: Record<string, unknown> }>("prefs_get");
  await invoke("prefs_set", { prefs: { ...prefs, keepRunning: on } });
}

describe("The window frame", () => {
  before(async () => {
    await freshVault();
    await enterVault();
    // Start from a normal, unmaximised window.
    if (windowState().maximized) await button("Restore").click();
  });

  it("draws the three buttons and no system frame", async () => {
    await expect(button("Close")).toBeDisplayed();
    await expect(button("Minimise")).toBeDisplayed();
    await expect(button("Maximise")).toBeDisplayed();
  });

  it("minimises", async () => {
    await button("Minimise").click();
    expect(await waitFor(() => windowState().minimized, 5000)).toBe(true);
    restore();
    expect(await waitFor(() => !windowState().minimized, 5000)).toBe(true);
  });

  it("maximises and restores, and the button says which", async () => {
    await button("Maximise").click();
    expect(await waitFor(() => invoke<boolean>("plugin:window|is_maximized", { label: "main" }), 5000)).toBe(true);
    await expect(button("Restore")).toBeDisplayed();
    await button("Restore").click();
    expect(await waitFor(async () => !(await invoke<boolean>("plugin:window|is_maximized", { label: "main" })), 5000)).toBe(true);
    await expect(button("Maximise")).toBeDisplayed();
  });

  it("double-clicking the bar maximises, and the button follows", async () => {
    doubleClick(await screenPoint(".top > .grow"));
    await expect(button("Restore")).toBeDisplayed({ wait: 5000 });
    expect(windowState().maximized).toBe(true);
    await button("Restore").click();
    await expect(button("Maximise")).toBeDisplayed({ wait: 5000 });
  });

  it("dragging the bar moves the window", async () => {
    const before = windowRect();
    const from = await screenPoint(".top > .grow");
    drag(from, { x: from.x - 120, y: from.y + 80 });
    // The drag starts once the pointer has moved 4 px, so the window may trail by that much.
    await expectRect(before, (r) => near(r.x, before.x - 120, 8) && near(r.y, before.y + 80, 8));
  });

  it("dragging the right edge resizes the window", async () => {
    const before = windowRect();
    // Linux: the resize border is inside the window's edge. Windows: with the window
    // shadow on, it's in the invisible border just outside, as on any Windows 11 window.
    // Halfway down the edge: the bottom corner can sit under the Windows taskbar.
    const edge = { x: before.x + before.width + (win ? 3 : -2), y: before.y + Math.round(before.height / 2) };
    const seen = probe([-2, 1, 3, 5].map((k) => ({ x: before.x + before.width + k, y: edge.y })));
    drag(edge, { x: edge.x - 120, y: edge.y });
    await expectRect(before, (r) => near(r.width, before.width - 120) && near(r.height, before.height) && near(r.x, before.x), seen);
  });

  it("the bar's own controls still click", async () => {
    await $('.top button[aria-label^="Lock now"]').click();
    await expect($("label=Master password")).toBeDisplayed();
    await unlockWith(PASSWORD);
    await expect($("a=Settings")).toBeDisplayed({ wait: 20_000 });
  });

  it("the profile survives a lock", async () => {
    await $(".side .me").click();
    await expect($("h1=Profile")).toBeDisplayed();
    await (await field("Full name")).setValue("Sam Lee");
    await (await field("Username")).setValue("sam");
    await browser.keys(["Enter"]);
    expect(await waitFor(async () => (await footerText()).includes("@sam"), 5000)).toBe(true);
    await $('.top button[aria-label^="Lock now"]').click();
    await unlockWith(PASSWORD);
    await expect($("a=Settings")).toBeDisplayed({ wait: 20_000 });
    expect(await waitFor(async () => (await footerText()).includes("Sam Lee"), 5000)).toBe(true);
  });

  // Windows keeps the new key in the system keychain too, so closing there loses
  // nothing and is allowed (vault.rs key_at_risk). Linux CI has no keychain.
  (win ? it.skip : it)("close is held while a new Secret Key exists only in memory", async () => {
    await freshVault();
    await invoke("vault_create", { password: PASSWORD });
    await keepRunning(false);
    await browser.refresh();
    await expect(button("Close")).toBeDisplayed({ wait: 10_000 });
    // Closing brings the Emergency Kit up instead of quitting. Right after a reload the
    // page may not be listening for that yet, so press again until it shows; every
    // press must leave the app running.
    const kit = $("h1=Save your Emergency Kit");
    const shown = await waitFor(async () => {
      if (await kit.isDisplayed()) return true;
      await button("Close").click();
      await new Promise((r) => setTimeout(r, 1000));
      expect(status()).toBe(0);
      return kit.isDisplayed();
    }, 10_000);
    if (!shown) {
      // Never the key itself: only whether one is pending.
      const pending = (await invoke<string | null>("kit_key")) !== null;
      const { state } = await invoke<{ state: string }>("vault_state");
      const page = await browser.execute(() => ({ hash: location.hash, h1: document.querySelector("h1")?.textContent ?? null }));
      throw new Error(`Kit never showed: ${JSON.stringify({ ...page, state, pending })}`);
    }
  });

  it("close quits once the key is safe", async () => {
    if (win) {
      await freshVault();
      await invoke("vault_create", { password: PASSWORD });
      await keepRunning(false);
    }
    await invoke("copy_secret_key");
    await invoke("kit_saved");
    await browser.refresh();
    await expect(button("Close")).toBeDisplayed({ wait: 10_000 });
    await button("Close").click();
    expect(await waitFor(() => status() === 3, 5000)).toBe(true);
    await restartApp(cliPath);
  });
});
