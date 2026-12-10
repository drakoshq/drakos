// Drives the real built Drakos app through tauri-driver (WebDriver).
// Windows uses EdgeDriver for WebView2 (pass its path in NATIVE_DRIVER); Linux uses WebKitWebDriver.
import { spawn, spawnSync, type ChildProcess } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const root = path.resolve(import.meta.dirname, "..");
const exe = process.platform === "win32" ? ".exe" : "";
export const appPath = path.join(root, "target", "debug", `drakos-app${exe}`);
export const cliPath = path.join(root, "target", "debug", `drakos${exe}`);
const tauriDriver = path.join(os.homedir(), ".cargo", "bin", `tauri-driver${exe}`);
/** Debug builds keep test Secret Keys under this keychain service, never the real one. */
const KEYCHAIN_SERVICE = "drakos-e2e";

/** Windows: remove the Credential Manager entries this run left (`secret-key:<id>.drakos-e2e`). */
function clearTestKeychain() {
  if (process.platform !== "win32") return;
  const script = `cmdkey /list | Select-String 'target=(secret-key:[0-9a-f]+\\.${KEYCHAIN_SERVICE})' | ForEach-Object { cmdkey /delete:$($_.Matches[0].Groups[1].Value) | Out-Null }`;
  spawnSync("powershell", ["-NoProfile", "-Command", script], { stdio: "ignore" });
}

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
    // Fresh preferences and data folders per run; the app (started by tauri-driver)
    // inherits them, plus the quick test KDF and the test keychain service.
    process.env.DRAKOS_PREFS_DIR = fs.mkdtempSync(path.join(os.tmpdir(), "drakos-e2e-"));
    process.env.DRAKOS_DATA_DIR = fs.mkdtempSync(path.join(os.tmpdir(), "drakos-e2e-data-"));
    process.env.DRAKOS_KDF_FLOOR = "1";
    process.env.DRAKOS_KEYCHAIN_SERVICE = KEYCHAIN_SERVICE;
    const args = process.env.NATIVE_DRIVER ? ["--native-driver", process.env.NATIVE_DRIVER] : [];
    driver = spawn(tauriDriver, args, { stdio: [null, process.stdout, process.stderr] });
    await new Promise((r) => setTimeout(r, 1500));
  },
  onComplete: () => {
    driver?.kill();
    clearTestKeychain();
  },
};
