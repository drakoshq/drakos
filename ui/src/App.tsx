import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { AppContext, type AppState } from "./app/AppContext";
import { LayerProvider } from "./app/layers";
import { ToastProvider } from "./app/toast";
import { useBackend } from "./backend/context";
import type { VaultState } from "./backend/types";
import { parseRoute, toHash, type Route } from "./lib/routes";
import { CreateVault } from "./screens/CreateVault";
import { EmergencyKit } from "./screens/EmergencyKit";
import { GateBar, Unlock } from "./screens/Unlock";
import { SecretsPage } from "./screens/secrets/SecretsPage";
import { LoginsPage } from "./screens/logins/LoginsPage";
import { ActivityPage } from "./screens/activity/ActivityPage";
import { TaskDetail } from "./screens/activity/TaskDetail";
import { SettingsPage } from "./screens/settings/SettingsPage";
import { useLastProject } from "./shell/Shell";
import { usePrefs } from "./prefs/AppearanceProvider";

const home = (): Route => ({ name: "secrets", project: useLastProject().lastProject });
/** Activity postpones auto-lock; tell the app at most this often. */
const TOUCH_MS = 15_000;

/** Where a requested route actually lands, given the vault state. */
export function resolve(route: Route | null, vault: VaultState, hasSecretKey: boolean): Route {
  if (vault === "none") return route?.name === "kit" && hasSecretKey ? route : { name: "create" };
  if (vault === "locked") return { name: "unlock" };
  if (!route || route.name === "unlock" || route.name === "create") return home();
  if (route.name === "kit" && !hasSecretKey) return home();
  return route;
}

export function App() {
  const backend = useBackend();
  const [vault, setVault] = useState<VaultState | null>(null);
  const [hash, setHash] = useState(location.hash);
  const [version, setVersion] = useState(0);
  // Bumped on lock: remounts every screen so panels, menus and revealed values are dropped.
  const [session, setSession] = useState(0);
  const [secretKey, setSecretKey] = useState<string | null>(null);
  const [pendingSecret, setPendingSecret] = useState<{ path: string[]; name: string } | null>(null);
  const [pendingAdd, setPendingAdd] = useState<string[] | null>(null);
  const [searchPending, setSearchPending] = useState(false);

  useEffect(() => {
    backend.vaultState().then(setVault);
    const onHash = () => setHash(location.hash);
    window.addEventListener("hashchange", onHash);
    return () => window.removeEventListener("hashchange", onHash);
  }, [backend]);

  const route = vault ? resolve(parseRoute(hash), vault, secretKey !== null) : null;
  const target = route ? toHash(route) : null;

  useEffect(() => {
    if (target && target !== hash) {
      history.replaceState(null, "", target);
      setHash(target);
    }
  }, [target, hash]);

  const navigate = useCallback((r: Route) => {
    const next = toHash(r);
    if (location.hash !== next) location.hash = next;
    setHash(next);
  }, []);

  // Drop everything on screen: panels, menus and revealed values go with the remount.
  // Once per lock: the Lock button's reply and the app's "locked" event both land
  // here, and a second remount would replace the unlock screen just after it appeared.
  const isLocked = useRef(false);
  useEffect(() => {
    isLocked.current = vault === "locked";
  }, [vault]);
  const lockedUi = useCallback(() => {
    if (isLocked.current) return;
    isLocked.current = true;
    setVault("locked");
    setSecretKey(null);
    setSession((s) => s + 1);
    navigate({ name: "unlock" });
  }, [navigate]);

  const lock = useCallback(async () => {
    await backend.lock();
    lockedUi();
  }, [backend, lockedUi]);

  // The tray's Lock item, auto-lock and lock on sleep: the app has already locked.
  const { store } = usePrefs();
  useEffect(() => store.onEvent("lock", () => vault === "unlocked" && void lock()), [store, lock, vault]);
  // Global Search while locked: the shell isn't there to open it yet. Keep
  // the request until it is (the shell handles it itself when unlocked).
  useEffect(() => store.onEvent("open-search", () => vault !== "unlocked" && setSearchPending(true)), [store, vault]);

  // Bumped by every confirmed lock, so an unlock still finishing (its Kit
  // lookup) knows the vault locked under it and stops.
  const lockGen = useRef(0);
  // The event can be stale: a lock that released the session before emitting,
  // with the user already back in. Apply it only if the app is still locked.
  useEffect(
    () =>
      store.onEvent("locked", () => {
        void backend
          .vaultState()
          .catch(() => "locked" as const)
          .then((now) => {
            if (now === "unlocked") return;
            lockGen.current += 1;
            if (vault === "unlocked") lockedUi();
          });
      }),
    [store, lockedUi, vault, backend],
  );

  // After an unlock or create reply, match what the app really has: a lock from
  // the tray or sleep can land while the request runs, and its event may arrive first.
  const stillUnlocked = useCallback(async () => {
    const now = await backend.vaultState().catch(() => "locked" as const);
    if (now !== "unlocked") lockedUi();
    return now === "unlocked";
  }, [backend, lockedUi]);

  // A new vault's Emergency Kit that wasn't confirmed: back to it.
  const showKit = useCallback(
    (key: string) => {
      setSecretKey(key);
      setVault("unlocked");
      navigate({ name: "kit" });
    },
    [navigate],
  );

  // Quit or close while the only copy of a new Secret Key is in memory.
  useEffect(
    () =>
      store.onEvent("kit-required", () => {
        if (vault !== "unlocked") return;
        void backend
          .kitKey()
          .then((key) => key && showKit(key))
          .catch(() => {});
      }),
    [store, backend, showKit, vault],
  );
  // An agent's task arrived: Activity and its count re-read.
  useEffect(() => store.onEvent("tasks-changed", () => vault === "unlocked" && setVersion((v) => v + 1)), [store, vault]);

  // Pointer and key activity keeps the vault open (throttled).
  const lastTouch = useRef(0);
  useEffect(() => {
    if (vault !== "unlocked") return;
    const onActivity = () => {
      const now = Date.now();
      if (now - lastTouch.current < TOUCH_MS) return;
      lastTouch.current = now;
      void backend.touch().catch(() => {});
    };
    window.addEventListener("pointerdown", onActivity, true);
    window.addEventListener("keydown", onActivity, true);
    return () => {
      window.removeEventListener("pointerdown", onActivity, true);
      window.removeEventListener("keydown", onActivity, true);
    };
  }, [backend, vault]);

  const state = useMemo<AppState | null>(
    () =>
      route && {
        route,
        navigate,
        lock,
        version,
        invalidate: () => setVersion((v) => v + 1),
        secretKey,
        vaultCreated: async (key) => {
          if (!(await stillUnlocked())) return;
          setSecretKey(key);
          setVault("unlocked");
          navigate({ name: "kit" });
        },
        unlocked: async () => {
          const gen = lockGen.current;
          if (!(await stillUnlocked())) return;
          // A failed lookup isn't "no Kit pending": opening the workspace
          // could hide the only copy of a new Secret Key, or land on a vault
          // that locked meanwhile.
          let key: string | null;
          try {
            key = await backend.kitKey();
          } catch (e) {
            if (lockGen.current !== gen || !(await stillUnlocked())) return;
            throw e;
          }
          if (lockGen.current !== gen) return;
          if (key) return showKit(key);
          setVault("unlocked");
          navigate(home());
        },
        openSecret: (path, name) => {
          setPendingSecret({ path, name });
          navigate({ name: "secrets", project: path });
        },
        pendingSecret,
        clearPendingSecret: () => setPendingSecret(null),
        requestAdd: (path) => {
          setPendingAdd(path);
          navigate({ name: "secrets", project: path });
        },
        pendingAdd,
        clearPendingAdd: () => setPendingAdd(null),
        searchPending,
        clearSearchPending: () => setSearchPending(false),
      },
    [route, navigate, lock, version, secretKey, pendingSecret, pendingAdd, searchPending, stillUnlocked, showKit, backend],
  );

  // Still asking the app what state the vault is in: the window can already be moved and closed.
  if (!state || !route)
    return (
      <div className="app">
        <GateBar />
      </div>
    );

  return (
    <AppContext.Provider value={state}>
      <LayerProvider key={session}>
        <ToastProvider>
          <Screen route={route} />
        </ToastProvider>
      </LayerProvider>
    </AppContext.Provider>
  );
}

function Screen({ route }: { route: Route }) {
  switch (route.name) {
    case "unlock":
      return <Unlock />;
    case "create":
      return <CreateVault />;
    case "kit":
      return <EmergencyKit />;
    case "secrets":
      return <SecretsPage project={route.project} />;
    case "logins":
      return <LoginsPage filter={route.filter} loginId={route.loginId} />;
    case "activity":
      return <ActivityPage filter={route.filter} />;
    case "task":
      return <TaskDetail taskId={route.taskId} />;
    case "settings":
      return <SettingsPage page={route.page} />;
  }
}
