import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { $, $$, browser, expect } from "@wdio/globals";
import { cliPath } from "../wdio.conf";

const PASSWORD = "orbit-velvet-lantern-crisp";
const win = process.platform === "win32";

/** Fresh app session: the fake vault starts empty, so walk through creation. */
async function openVault() {
  await expect($("h1=Create a master password")).toBeDisplayed();
  const [password, confirm] = await $$("input");
  await password!.setValue(PASSWORD);
  await confirm!.setValue(PASSWORD);
  await $("button=Continue").click();
  await $('button[role="checkbox"]').click();
  await $("button=Open vault").click();
  await expect($("td=RESEND_API_KEY")).toBeDisplayed();
}

async function settings(page: "General" | "Appearance") {
  await $("a=Settings").click();
  await $(`a=${page}`).click();
  await expect($(`h1=${page}`)).toBeDisplayed();
}

const bg = () => browser.execute(() => getComputedStyle(document.documentElement).getPropertyValue("--bg100").trim());
/** WebDriver clicks return before the app has re-rendered; wait for the colour. */
async function expectBg(want: string) {
  let last = "";
  await browser.waitUntil(async () => (last = await bg()) === want, { timeout: 5000 }).catch(() => {
    throw new Error(`--bg100 is ${last}, wanted ${want}`);
  });
}
/** The colour changes at once; the file is saved a moment later. Wait for the save. */
const savedScheme = (want: string) =>
  browser.waitUntil(
    async () =>
      (await browser.execute(async () => {
        const internals = (window as unknown as { __TAURI_INTERNALS__: { invoke(cmd: string): Promise<{ prefs: { scheme: string } }> } }).__TAURI_INTERNALS__;
        return (await internals.invoke("prefs_get")).prefs.scheme;
      })) === want,
    { timeout: 5000 },
  );
const status = () => spawnSync(cliPath, ["status"], { encoding: "utf8" }).status;

async function waitFor(check: () => boolean, ms: number) {
  const end = Date.now() + ms;
  while (Date.now() < end) {
    if (check()) return true;
    await new Promise((r) => setTimeout(r, 250));
  }
  return check();
}

/** Ask the OS to close the app window, as the title-bar X does (WM_CLOSE). */
function closeWindow() {
  spawnSync("powershell", ["-NoProfile", "-Command", "Get-Process drakos-app | ForEach-Object { $_.CloseMainWindow() | Out-Null }"]);
}

function autostartEntry(): boolean {
  if (win) {
    const r = spawnSync("reg", ["query", "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run"], { encoding: "utf8" });
    return /drakos-app/i.test(r.stdout);
  }
  const dir = path.join(os.homedir(), ".config", "autostart");
  return fs.existsSync(dir) && fs.readdirSync(dir).some((f) => /drakos/i.test(f));
}

describe("Settings in the real app", () => {
  it("light scheme survives a restart", async () => {
    await openVault();
    await settings("Appearance");
    await $("button=Light").click();
    await expectBg("#ffffff");
    await savedScheme("light");
    await browser.reloadSession();
    await expect($("h1=Create a master password")).toBeDisplayed();
    await expectBg("#ffffff");
    await openVault();
    await settings("Appearance");
    await $("button=Dark").click();
    await expectBg("#0a0a0a");
  });

  it("start at sign-in toggles the OS entry", async () => {
    await browser.reloadSession();
    await openVault();
    await settings("General");
    const toggle = $('button[aria-label="Start Drakos when you sign in"]');
    expect(await toggle.getAttribute("aria-checked")).toBe("true");
    await toggle.click(); // off: debug builds never registered, so nothing to remove
    expect(await waitFor(() => !autostartEntry(), 3000)).toBe(true);
    await toggle.click(); // on
    expect(await waitFor(autostartEntry, 3000)).toBe(true);
    await toggle.click(); // off again
    expect(await waitFor(() => !autostartEntry(), 3000)).toBe(true);
  });

  // Closing is driven through WM_CLOSE, which only Windows offers from a test.
  (win ? it : it.skip)("close keeps running in the tray, and quits when that's off", async () => {
    await browser.reloadSession();
    await openVault();
    closeWindow();
    await new Promise((r) => setTimeout(r, 1500));
    expect(status()).toBe(0);

    await browser.reloadSession();
    await openVault();
    await settings("General");
    await $('button[aria-label="Keep running when the window closes"]').click();
    closeWindow();
    expect(await waitFor(() => status() === 3, 5000)).toBe(true);
    await browser.reloadSession();
  });
});
