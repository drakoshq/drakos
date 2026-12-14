// Where preferences come from: Rust in the app, memory in the browser build.
import { themeFileText } from "../theme/themeFile";
import { DEFAULT_PREFS, type Prefs, type PrefsView, type ShortcutError, type ShortcutId } from "./types";

/** "lock": the user asked to lock (tray, before step 2). "locked": the app locked the vault. "tasks-changed": an agent task arrived. */
export type AppEvent = "open-search" | "lock" | "locked" | "kit-required" | "tasks-changed";

export interface PrefsStore {
  get(): Promise<PrefsView>;
  set(prefs: Prefs): Promise<PrefsView>;
  /** The UI has painted: the app may show its window. */
  uiReady(): Promise<void>;
  exportTheme(id: string): Promise<"saved" | "cancelled">;
  onEvent(name: AppEvent, cb: () => void): () => void;
}

export class TauriPrefs implements PrefsStore {
  private async invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<T>(cmd, args);
  }
  get() {
    return this.invoke<PrefsView>("prefs_get");
  }
  set(prefs: Prefs) {
    return this.invoke<PrefsView>("prefs_set", { prefs });
  }
  uiReady() {
    return this.invoke<void>("ui_ready");
  }
  exportTheme(id: string) {
    return this.invoke<"saved" | "cancelled">("theme_export", { id });
  }
  onEvent(name: AppEvent, cb: () => void) {
    let stop: (() => void) | null = null;
    let stopped = false;
    void import("@tauri-apps/api/event").then(({ listen }) =>
      listen(name, cb).then((un) => {
        if (stopped) un();
        else stop = un;
      }),
    );
    return () => {
      stopped = true;
      stop?.();
    };
  }
}

const KEY = "drakos.prefs";
const SCHEMES = ["system", "light", "dark"] as const;

/** In-memory preferences for the browser build and tests. Survives a reload via sessionStorage. */
export class MemoryPrefs implements PrefsStore {
  prefs: Prefs;
  errors: PrefsView["shortcutErrors"] = {};
  lastExport: string | null = null;
  private listeners = new Map<AppEvent, Set<() => void>>();

  constructor(params: URLSearchParams) {
    let saved: Prefs | null = null;
    try {
      const raw = sessionStorage.getItem(KEY);
      if (raw) saved = JSON.parse(raw) as Prefs;
    } catch {
      saved = null;
    }
    const scheme = params.get("scheme");
    const contrast = Number(params.get("contrast"));
    this.prefs = saved ?? {
      ...DEFAULT_PREFS,
      ...(SCHEMES.includes(scheme as never) ? { scheme: scheme as Prefs["scheme"] } : {}),
      ...(params.get("theme") ? { theme: params.get("theme")! } : {}),
      ...(contrast >= 50 && contrast <= 150 ? { contrast } : {}),
    };
    for (const pair of (params.get("shortcutErrors") ?? "").split(",").filter(Boolean)) {
      const [id, err] = pair.split(":");
      this.errors[id as ShortcutId] = err as ShortcutError;
    }
  }

  private view(): PrefsView {
    return { prefs: structuredClone(this.prefs), shortcutErrors: { ...this.errors } };
  }
  async get() {
    return this.view();
  }
  async set(prefs: Prefs) {
    this.prefs = structuredClone(prefs);
    try {
      sessionStorage.setItem(KEY, JSON.stringify(this.prefs));
    } catch {
      /* private mode: memory only */
    }
    return this.view();
  }
  readyCalls = 0;
  async uiReady() {
    this.readyCalls += 1;
  }
  async exportTheme(id: string) {
    const t = this.prefs.customThemes.find((c) => `custom:${c.id}` === id || c.id === id);
    if (!t) return "cancelled" as const;
    this.lastExport = themeFileText(t);
    return "saved" as const;
  }
  onEvent(name: AppEvent, cb: () => void) {
    const set = this.listeners.get(name) ?? new Set();
    set.add(cb);
    this.listeners.set(name, set);
    return () => set.delete(cb);
  }
  /** Test hook: pretend the app sent an event (tray Lock, global Search). */
  emit(name: AppEvent) {
    this.listeners.get(name)?.forEach((cb) => cb());
  }
}
