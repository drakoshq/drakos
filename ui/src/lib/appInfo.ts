import { isPlatform, type Platform } from "./platform";

export interface AppInfo {
  version: string;
  platform: Platform;
}

export const inTauri = (): boolean => typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export async function loadAppInfo(): Promise<AppInfo> {
  if (inTauri()) {
    const { invoke } = await import("@tauri-apps/api/core");
    const info = await invoke<{ version: string; platform: string }>("app_info");
    return { version: info.version, platform: isPlatform(info.platform) ? info.platform : "windows" };
  }
  const p = new URLSearchParams(location.search).get("platform");
  return { version: "0.0.1", platform: isPlatform(p) ? p : "windows" };
}
