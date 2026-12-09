import { useCallback, useEffect, useMemo, useState } from "react";
import { AppContext, type AppState } from "./app/AppContext";
import { LayerProvider } from "./app/layers";
import { ToastProvider } from "./app/toast";
import { useBackend } from "./backend/context";
import type { VaultState } from "./backend/types";
import { parseRoute, toHash, type Route } from "./lib/routes";
import { CreateVault } from "./screens/CreateVault";
import { EmergencyKit } from "./screens/EmergencyKit";
import { Unlock } from "./screens/Unlock";
import { SecretsPage } from "./screens/secrets/SecretsPage";
import { Logins } from "./screens/Logins";
import { ActivityPage } from "./screens/activity/ActivityPage";
import { TaskDetail } from "./screens/activity/TaskDetail";
import { SettingsPage } from "./screens/settings/SettingsPage";
import { useLastProject } from "./shell/Shell";
import { usePrefs } from "./prefs/AppearanceProvider";

const home = (): Route => ({ name: "secrets", project: useLastProject().lastProject });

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

  const lock = useCallback(async () => {
    await backend.lock();
    setVault("locked");
    setSecretKey(null);
    setSession((s) => s + 1);
    navigate({ name: "unlock" });
  }, [backend, navigate]);

  // The tray's Lock item.
  const { store } = usePrefs();
  useEffect(() => store.onEvent("lock", () => vault === "unlocked" && void lock()), [store, lock, vault]);

  const state = useMemo<AppState | null>(
    () =>
      route && {
        route,
        navigate,
        lock,
        version,
        invalidate: () => setVersion((v) => v + 1),
        secretKey,
        vaultCreated: (key) => {
          setSecretKey(key);
          setVault("unlocked");
          navigate({ name: "kit" });
        },
        unlocked: () => {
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
      },
    [route, navigate, lock, version, secretKey, pendingSecret, pendingAdd],
  );

  if (!state || !route) return <div className="app" />;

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
      return <Logins loginId={route.loginId} />;
    case "activity":
      return <ActivityPage filter={route.filter} />;
    case "task":
      return <TaskDetail taskId={route.taskId} />;
    case "settings":
      return <SettingsPage page={route.page} />;
  }
}
