import { createContext, useContext, useEffect, useState } from "react";
import type { Route } from "../lib/routes";

export interface AppState {
  route: Route;
  navigate(route: Route): void;
  lock(): Promise<void>;
  /** Bumped after any change, so screens re-read the backend. */
  version: number;
  invalidate(): void;
  secretKey: string | null;
  vaultCreated(secretKey: string): void;
  unlocked(): void;
  /** Open a secret's panel, switching project if needed (palette Ctrl/⌘+Enter). */
  openSecret(path: string[], name: string): void;
  pendingSecret: { path: string[]; name: string } | null;
  clearPendingSecret(): void;
  /** Open Add secrets on a project (the Add secrets shortcut). */
  requestAdd(path: string[]): void;
  pendingAdd: string[] | null;
  clearPendingAdd(): void;
}

export const AppContext = createContext<AppState | null>(null);

export function useApp(): AppState {
  const ctx = useContext(AppContext);
  if (!ctx) throw new Error("AppContext missing");
  return ctx;
}

/** Load from the backend; reloads when deps or the app's data version change. */
export function useData<T>(load: () => Promise<T>, deps: unknown[]): T | null {
  const { version } = useApp();
  const [data, setData] = useState<T | null>(null);
  useEffect(() => {
    let live = true;
    load().then((d) => {
      if (live) setData(d);
    });
    return () => {
      live = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [version, ...deps]);
  return data;
}
