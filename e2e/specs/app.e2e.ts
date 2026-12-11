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
        // Bundled UI, Tauri's sandboxed isolation frame and the IPC bridge are all
        // local. Whole origins are compared, so `tauri.localhost.example` isn't local.
        .filter((n) => {
          const u = new URL(n);
          if (["tauri:", "ipc:", "asset:", "data:"].includes(u.protocol)) return false;
          const localHost = /^(tauri|ipc|isolation-[a-z0-9-]+)\.localhost$/.test(u.hostname);
          return !(localHost && (u.protocol === "http:" || u.protocol === "https:") && u.port === "");
        }),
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
    // Open vault needs the Kit saved or the key copied (copy: no file dialog).
    await $('button[aria-label="Copy Secret Key"]').click();
    await expect($("button=Open vault")).toBeEnabled();
    await $("button=Open vault").click();
    // A new vault is empty.
    await expect($("h1=No projects yet")).toBeDisplayed();
  });
});
