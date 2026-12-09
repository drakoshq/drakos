import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "./styles/tokens.css";
import "./styles/components.css";
import { App } from "./App";
import { FakeBackend } from "./backend/fake";
import { FAKE_NOW } from "./backend/fixtures";
import { BackendProvider } from "./backend/context";
import { inTauri, loadAppInfo } from "./lib/appInfo";
import { AppearanceProvider } from "./prefs/AppearanceProvider";
import { MemoryPrefs, TauriPrefs, type PrefsStore } from "./prefs/store";

const params = new URLSearchParams(location.search);
// Step 0: the desktop app always starts with no vault; the browser build can ask for it.
const fresh = inTauri() || params.has("fresh");
const backend = new FakeBackend({ fresh, now: new Date(FAKE_NOW) });

let prefs: PrefsStore;
if (inTauri()) {
  prefs = new TauriPrefs();
} else {
  const memory = new MemoryPrefs(params);
  (window as unknown as { __drakosPrefs: MemoryPrefs }).__drakosPrefs = memory;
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
