export type Platform = "windows" | "macos" | "linux";

export interface PlatformLabels {
  mod: "Ctrl" | "⌘";
  biometric: "Windows Hello" | "Touch ID" | null;
  sleep: "Lock when the PC sleeps" | "Lock when the Mac sleeps" | "Lock when the computer sleeps";
  trafficLights: boolean;
}

export function labels(p: Platform): PlatformLabels {
  switch (p) {
    case "windows":
      return { mod: "Ctrl", biometric: "Windows Hello", sleep: "Lock when the PC sleeps", trafficLights: false };
    case "macos":
      return { mod: "⌘", biometric: "Touch ID", sleep: "Lock when the Mac sleeps", trafficLights: true };
    case "linux":
      return { mod: "Ctrl", biometric: null, sleep: "Lock when the computer sleeps", trafficLights: false };
  }
}

export function isPlatform(v: unknown): v is Platform {
  return v === "windows" || v === "macos" || v === "linux";
}
