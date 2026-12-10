// Real-vault helpers for the e2e specs. The app runs with DRAKOS_DATA_DIR,
// DRAKOS_KDF_FLOOR and a test keychain service (see wdio.conf.ts).
import fs from "node:fs";
import path from "node:path";
import { $, browser, expect } from "@wdio/globals";

export const PASSWORD = "orbit-velvet-lantern-crisp";
export const dataDir = () => process.env.DRAKOS_DATA_DIR!;

/** The Secret Key of the vault this spec created (Linux CI has no keychain to hold it). */
let secretKey: string | null = null;

/** Call an allow-listed app command from the page, as the UI does. */
export async function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  // Right after a session starts the page may not have loaded the app bridge yet.
  await browser.waitUntil(() => browser.execute(() => "__TAURI_INTERNALS__" in window), { timeout: 10_000 });
  return browser.execute(
    async (c: string, a: Record<string, unknown> | undefined) => {
      const internals = (window as unknown as { __TAURI_INTERNALS__: { invoke(cmd: string, args?: unknown): Promise<unknown> } }).__TAURI_INTERNALS__;
      return internals.invoke(c, a);
    },
    cmd,
    args,
  ) as Promise<T>;
}

/** Remove the vault, so the app shows the create screen again. */
export async function freshVault() {
  await invoke("vault_lock");
  for (const f of fs.readdirSync(dataDir())) fs.rmSync(path.join(dataDir(), f), { force: true });
  secretKey = null;
  await browser.refresh();
  await expect($("h1=Create a master password")).toBeDisplayed();
}

/** Get into the vault: create it (keeping its Secret Key) or unlock it. */
export async function enterVault() {
  const { state } = await invoke<{ state: string }>("vault_state");
  if (state === "none") {
    secretKey = (await invoke<{ secretKey: string }>("vault_create", { password: PASSWORD })).secretKey;
    await browser.refresh();
  } else if (state === "locked") {
    await unlockWith(PASSWORD);
  }
  await expect($("a=Settings")).toBeDisplayed();
}

/** Fill the unlock screen. The Secret Key field shows when this device's keychain has no key. */
export async function unlockWith(password: string) {
  await expect($("label=Master password")).toBeDisplayed();
  const field = await $('input[type="password"]');
  await field.setValue(password);
  const keyField = await $('input[placeholder^="A3-"]');
  if (await keyField.isExisting()) {
    if (!secretKey) throw new Error("the unlock screen wants a Secret Key this spec doesn't have");
    await keyField.setValue(secretKey);
  }
  await $("button=Unlock").click();
}

/** Every file in the data folder, as one buffer. */
export function dataBytes(): Buffer {
  return Buffer.concat(fs.readdirSync(dataDir()).map((f) => fs.readFileSync(path.join(dataDir(), f))));
}
