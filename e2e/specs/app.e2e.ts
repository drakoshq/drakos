import { spawnSync } from "node:child_process";
import { $, $$, browser, expect } from "@wdio/globals";
import { cliPath } from "../wdio.conf";
import { freshVault } from "../support/vault";

const PASSWORD = "orbit-velvet-lantern-crisp";

describe("Drakos app", () => {
  before(async () => {
    await freshVault();
  });

  it("opens on the create-vault screen", async () => {
    await expect($("h1=Create a master password")).toBeDisplayed();
    expect(await browser.getTitle()).toBe("Drakos");
  });

  it("answers drakos status while running", () => {
    const r = spawnSync(cliPath, ["status"], { encoding: "utf8" });
    expect(r.status).toBe(0);
    expect(r.stdout).toMatch(/^Drakos 0\.0\.1 · running · no vault/);
  });

  it("loads no remote content", async () => {
    const remote = await browser.execute(() =>
      performance
        .getEntriesByType("resource")
        .map((e) => e.name)
        // Bundled UI, Tauri's sandboxed isolation frame and the IPC bridge are all local.
        .filter((n) => !/^(tauri:|https?:\/\/tauri\.localhost|https?:\/\/isolation-[a-z0-9-]+\.localhost|ipc:|https?:\/\/ipc\.localhost|asset:|data:)/.test(n)),
    );
    expect(remote).toEqual([]);
  });

  it("walks create → kit → secrets", async () => {
    const [password, confirm] = await $$("input");
    await password!.setValue(PASSWORD);
    await confirm!.setValue(PASSWORD);
    // The strength score comes from the app: Continue enables when it arrives.
    await expect($("button=Continue")).toBeEnabled();
    await $("button=Continue").click();
    await expect($("h1=Save your Emergency Kit")).toBeDisplayed();
    await $('button[role="checkbox"]').click();
    await $("button=Open vault").click();
    // A new vault is empty.
    await expect($("h1=No projects yet")).toBeDisplayed();
  });
});
