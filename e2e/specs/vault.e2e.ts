import { spawnSync } from "node:child_process";
import { $, browser, expect } from "@wdio/globals";
import { cliPath } from "../wdio.conf";
import { PASSWORD, dataBytes, enterVault, freshVault, invoke, restartApp, unlockWith } from "../support/vault";

const win = process.platform === "win32";
const NAME = "STRIPE_KEY";
const VALUE = "sk_test_e2e_value_51";
const PROJECT = "harborlights";

const status = () => spawnSync(cliPath, ["status"], { encoding: "utf8" }).stdout;
const clipboard = () => spawnSync("powershell", ["-NoProfile", "-Command", "Get-Clipboard -Raw"], { encoding: "utf8" }).stdout.trim();

async function waitFor(check: () => boolean, ms: number) {
  const end = Date.now() + ms;
  while (Date.now() < end) {
    if (check()) return true;
    await new Promise((r) => setTimeout(r, 250));
  }
  return check();
}

describe("The real vault", () => {
  before(async () => {
    await freshVault();
  });

  it("creates a project and a secret through the screens", async () => {
    await enterVault();
    await expect($("h1=No projects yet")).toBeDisplayed();
    expect(status()).toMatch(/· unlocked/);
    await $("button=Create a project").click();
    await $('div[role="dialog"] input').setValue(PROJECT);
    await $('div[role="dialog"]').$("button=Create").click();
    await expect($(`h1=${PROJECT}`)).toBeDisplayed();
    await $("button=Add secret").click();
    const [name, value] = await $('div[role="dialog"]').$$("input");
    await name!.setValue(NAME);
    await value!.setValue(VALUE);
    await $('div[role="dialog"]').$("button=Add secret").click();
    await expect($(`td=${NAME}`)).toBeDisplayed();
  });

  it("a secret survives a restart; the keychain means the password is enough", async () => {
    await restartApp(cliPath);
    await expect($("h1=My vault")).toBeDisplayed();
    // Windows and macOS keep the Secret Key in the keychain; Linux CI has no
    // Secret Service, so there the screen asks for it.
    expect(await $('input[placeholder^="A3-"]').isExisting()).toBe(process.platform === "linux");
    await unlockWith(PASSWORD);
    await expect($(`td=${NAME}`)).toBeDisplayed();
  });

  it("wrong password says so", async () => {
    await $('button[aria-label^="Lock"]').click();
    await expect($("label=Master password")).toBeDisplayed();
    // With the Secret Key typed too (no keychain), either half could be wrong.
    const typedKey = await $('input[placeholder^="A3-"]').isExisting();
    await unlockWith("orbit-velvet-lantern-crust");
    await expect($(`div=${typedKey ? "Wrong password or Secret Key" : "Wrong password"}`)).toBeDisplayed();
    await unlockWith(PASSWORD);
    await expect($(`td=${NAME}`)).toBeDisplayed();
  });

  it("the app locking clears a revealed value; drakos status says locked", async () => {
    await $(`td=${NAME}`).click();
    const panel = await $(`aside[aria-label="${NAME}"]`);
    await expect(panel).toBeDisplayed();
    await panel.$('button[aria-label="Reveal Production"]').click();
    await expect(panel.$(`span=${VALUE}`)).toBeDisplayed();
    // Locked by the app (as auto-lock, sleep and the tray do), not the button.
    await invoke("vault_lock");
    await expect($("label=Master password")).toBeDisplayed();
    expect(await $(`td=${NAME}`).isExisting()).toBe(false);
    expect(await $(`aside[aria-label="${NAME}"]`).isExisting()).toBe(false);
    expect(await browser.execute((v: string) => document.body.innerText.includes(v), VALUE)).toBe(false);
    expect(status()).toMatch(/· locked/);
    // Locked, the commands refuse.
    const refused = await browser.execute(async () => {
      const internals = (window as unknown as { __TAURI_INTERNALS__: { invoke(cmd: string, args?: unknown): Promise<unknown> } }).__TAURI_INTERNALS__;
      return internals.invoke("search_index").then(
        () => "answered",
        (e: unknown) => String(e),
      );
    });
    expect(refused).toBe("locked");
    await unlockWith(PASSWORD);
    await expect($(`td=${NAME}`)).toBeDisplayed();
  });

  (win ? it : it.skip)("copy puts the value on the clipboard and clears it", async () => {
    await invoke("update_setting", { key: "clipboardClearSeconds", value: 10 });
    const row = await $(`tr*=${NAME}`);
    await row.moveTo(); // row actions show on hover
    await row.$('button[aria-label="Copy value"]').click();
    expect(await waitFor(() => clipboard() === VALUE, 3000)).toBe(true);
    // Locking doesn't cancel the clear.
    await invoke("vault_lock");
    await expect($("label=Master password")).toBeDisplayed();
    expect(await waitFor(() => clipboard() === "", 15_000)).toBe(true);
    await unlockWith(PASSWORD);
    await expect($(`td=${NAME}`)).toBeDisplayed();
  });

  it("the vault file contains no secret names, values or projects", async () => {
    await $('button[aria-label^="Lock"]').click();
    await expect($("label=Master password")).toBeDisplayed();
    const bytes = dataBytes();
    expect(bytes.length).toBeGreaterThan(4096);
    for (const needle of [NAME, VALUE, PROJECT]) expect(bytes.includes(needle)).toBe(false);
  });
});
