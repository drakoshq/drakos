// Drives the real built Drakos app through tauri-driver (WebDriver).
// Windows uses EdgeDriver for WebView2 (pass its path in NATIVE_DRIVER); Linux uses WebKitWebDriver.
import { spawn, type ChildProcess } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const root = path.resolve(import.meta.dirname, "..");
const exe = process.platform === "win32" ? ".exe" : "";
export const appPath = path.join(root, "target", "debug", `drakos-app${exe}`);
export const cliPath = path.join(root, "target", "debug", `drakos${exe}`);
const tauriDriver = path.join(os.homedir(), ".cargo", "bin", `tauri-driver${exe}`);

let driver: ChildProcess | undefined;

export const config: WebdriverIO.Config = {
  runner: "local",
  specs: ["./specs/**/*.e2e.ts"],
  maxInstances: 1,
  hostname: "127.0.0.1",
  port: 4444,
  capabilities: [
    {
      maxInstances: 1,
      // tauri-driver speaks classic WebDriver only.
      "wdio:enforceWebDriverClassic": true,
      "tauri:options": { application: appPath },
    } as WebdriverIO.Capabilities,
  ],
  logLevel: "warn",
  framework: "mocha",
  reporters: ["spec"],
  mochaOpts: { ui: "bdd", timeout: 60_000 },
  onPrepare: async () => {
    // A fresh preferences folder per run; the app (started by tauri-driver) inherits it.
    process.env.DRAKOS_PREFS_DIR = fs.mkdtempSync(path.join(os.tmpdir(), "drakos-e2e-"));
    const args = process.env.NATIVE_DRIVER ? ["--native-driver", process.env.NATIVE_DRIVER] : [];
    driver = spawn(tauriDriver, args, { stdio: [null, process.stdout, process.stderr] });
    await new Promise((r) => setTimeout(r, 1500));
  },
  onComplete: () => {
    driver?.kill();
  },
};
