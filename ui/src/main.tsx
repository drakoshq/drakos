import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "./styles/tokens.css";
import "./styles/components.css";
import { App } from "./App";
import { FakeBackend } from "./backend/fake";
import { FAKE_NOW } from "./backend/fixtures";
import { TauriBackend } from "./backend/tauri";
import type { Backend } from "./backend/types";
import { BackendProvider } from "./backend/context";
import { inTauri, loadAppInfo } from "./lib/appInfo";
import { AppearanceProvider } from "./prefs/AppearanceProvider";
import { MemoryPrefs, TauriPrefs, type PrefsStore } from "./prefs/store";

const params = new URLSearchParams(location.search);
// The desktop app runs on the real vault. The browser build (and the screen
// tests) use the fake, shaped by URL flags.
const backend: Backend = inTauri()
  ? new TauriBackend()
  : new FakeBackend({
      fresh: params.has("fresh"),
      needsSecretKey: params.has("needsSecretKey"),
      empty: params.has("empty"),
      hang: params.has("hang"),
      now: new Date(FAKE_NOW),
    });

let prefs: PrefsStore;
if (inTauri()) {
  prefs = new TauriPrefs();
} else {
  const memory = new MemoryPrefs(params);
  (window as unknown as { __drakosPrefs: MemoryPrefs }).__drakosPrefs = memory;
  // Tests drive the fake app side (for example locking it, as the tray does).
  (window as unknown as { __drakosBackend: Backend }).__drakosBackend = backend;
  prefs = memory;
}

Promise.all([loadAppInfo(), prefs.get()]).then(([info, initial]) => {
  createRoot(document.getElementById("root")!).render(
    <StrictMode>
      <AppearanceProvider store={prefs} initial={initial}>
        <BackendProvider backend={backend} info={info}>
          <App />
        </BackendProvider>
      </AppearanceProvider>
    </StrictMode>,
  );
});
