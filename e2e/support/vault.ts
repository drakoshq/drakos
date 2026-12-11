// Real-vault helpers for the e2e specs. The app runs with DRAKOS_DATA_DIR,
// DRAKOS_KDF_FLOOR and a test keychain service (see wdio.conf.ts).
import { spawnSync } from "node:child_process";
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
  return (await browser.execute(
    async (c: string, a: Record<string, unknown> | undefined) => {
      const internals = (window as unknown as { __TAURI_INTERNALS__: { invoke(cmd: string, args?: unknown): Promise<unknown> } }).__TAURI_INTERNALS__;
      return internals.invoke(c, a);
    },
    cmd,
    args,
  )) as T;
}

/**
 * Delete a file, waiting while Windows still has it open: the previous spec's
 * app may still be exiting (it clears the clipboard on quit) with the vault open.
 */
async function removeWhenFree(file: string) {
  const end = Date.now() + 15_000;
  for (;;) {
    try {
      return fs.rmSync(file, { force: true });
    } catch (e) {
      const code = (e as NodeJS.ErrnoException).code;
      if ((code !== "EPERM" && code !== "EBUSY") || Date.now() > end) throw e;
      await new Promise((r) => setTimeout(r, 250));
    }
  }
}

/** Remove the vault, so the app shows the create screen again. */
export async function freshVault() {
  await invoke("vault_lock");
  for (const f of fs.readdirSync(dataDir())) await removeWhenFree(path.join(dataDir(), f));
  secretKey = null;
  await browser.refresh();
  await expect($("h1=Create a master password")).toBeDisplayed();
}

/** Get into the vault: create it (keeping its Secret Key) or unlock it. */
export async function enterVault() {
  const { state } = await invoke<{ state: string }>("vault_state");
  if (state === "none") {
    secretKey = (await invoke<{ secretKey: string }>("vault_create", { password: PASSWORD })).secretKey;
    // Confirm the Emergency Kit as a user would (copy the key, then confirm), so
    // auto-lock and quitting behave as for any saved vault.
    await invoke("copy_secret_key");
    await invoke("kit_saved");
    await browser.refresh();
  } else if (state === "locked") {
    await unlockWith(PASSWORD);
  }
  // Unlock runs Argon2id: about 3 s in a debug build, more on a busy runner.
  await expect($("a=Settings")).toBeDisplayed({ wait: 20_000 });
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

const running = (cli: string) => spawnSync(cli, ["status"], { encoding: "utf8" }).status === 0;

/**
 * Restart the app. Ending a session closes the window, but "keep running"
 * hides it instead, so the old app lingers; a new launch would hand over to it
 * (single instance) and exit. Stop it first, then start a new session.
 */
export async function restartApp(cli: string) {
  if (process.platform === "win32") spawnSync("taskkill", ["/IM", "drakos-app.exe", "/F"], { stdio: "ignore" });
  else spawnSync("pkill", ["-x", "drakos-app"], { stdio: "ignore" });
  const end = Date.now() + 10_000;
  while (running(cli) && Date.now() < end) await new Promise((r) => setTimeout(r, 200));
  await browser.reloadSession();
}
