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
  vaultCreated(secretKey: string): Promise<void>;
  /** Opens the workspace, or the Emergency Kit if a new vault's Kit is still pending. */
  unlocked(): Promise<void>;
  /** Open a secret's panel, switching project if needed (palette Ctrl/⌘+Enter). */
  openSecret(path: string[], name: string): void;
  pendingSecret: { path: string[]; name: string } | null;
  clearPendingSecret(): void;
  /** Open Add secrets on a project (the Add secrets shortcut). */
  requestAdd(path: string[]): void;
  pendingAdd: string[] | null;
  clearPendingAdd(): void;
  /** The global Search shortcut was pressed while locked: open Search once unlocked. */
  searchPending: boolean;
  clearSearchPending(): void;
}

export const AppContext = createContext<AppState | null>(null);

export function useApp(): AppState {
  const ctx = useContext(AppContext);
  if (!ctx) throw new Error("AppContext missing");
  return ctx;
}

export interface Loaded<T> {
  /** `null` while loading, after a failure, or while the inputs have changed and the new load isn't back. */
  data: T | null;
  error: string | null;
}

/**
 * Load from the backend; reloads when deps or the app's data version change.
 * A result belongs to the deps it was loaded for: after they change, the old
 * result isn't returned (no acting on secret A while B is selected). A version
 * bump keeps showing the current result until the refresh arrives.
 */
export function useLoaded<T>(load: () => Promise<T>, deps: unknown[]): Loaded<T> {
  const { version } = useApp();
  const id = JSON.stringify(deps);
  const [got, setGot] = useState<{ id: string; data: T | null; error: string | null } | null>(null);
  useEffect(() => {
    let live = true;
    load().then(
      (data) => {
        if (live) setGot({ id, data, error: null });
      },
      (e: unknown) => {
        if (live) setGot({ id, data: null, error: e instanceof Error ? e.message : "Something went wrong" });
      },
    );
    return () => {
      live = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [version, id]);
  return got && got.id === id ? { data: got.data, error: got.error } : { data: null, error: null };
}

/** `useLoaded`, data only. */
export function useData<T>(load: () => Promise<T>, deps: unknown[]): T | null {
  return useLoaded(load, deps).data;
}
