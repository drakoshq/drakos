import { browser, expect } from "@wdio/globals";
import { freshVault } from "../support/vault";

// Argon2id takes seconds. Commands that need the vault wait for it, but they
// must wait off the main thread, or the whole window freezes meanwhile.
describe("While the vault key is derived", () => {
  it("the window keeps answering", async () => {
    await freshVault();
    const ms = await browser.execute(async () => {
      const ipc = (window as unknown as { __TAURI_INTERNALS__: { invoke(c: string, a?: unknown): Promise<unknown> } }).__TAURI_INTERNALS__;
      const create = ipc.invoke("vault_create", { password: "orbit-velvet-lantern-crisp" });
      await new Promise((r) => setTimeout(r, 200));
      // A command on the window's thread that doesn't touch the vault.
      const t0 = performance.now();
      const state = ipc.invoke("vault_state");
      await ipc.invoke("ui_ready");
      const ready = performance.now() - t0;
      await Promise.all([state, create]);
      return Math.round(ready);
    });
    expect(ms).toBeLessThan(300);
  });
});
