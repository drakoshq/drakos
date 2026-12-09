import { useEffect, useState } from "react";
import { useApp, useData } from "../../app/AppContext";
import { useToast } from "../../app/toast";
import { useBackend } from "../../backend/context";
import { Toggle } from "../../components/Toggle";
import { usePrefs } from "../../prefs/AppearanceProvider";
import { SetRow } from "./SetRow";

export function General() {
  const backend = useBackend();
  const { invalidate } = useApp();
  const toast = useToast();
  const { prefs, update } = usePrefs();
  const ws = useData(() => backend.workspace(), []);
  const [name, setName] = useState("");
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    if (ws) setName(ws.vaultName);
  }, [ws]);

  const rename = async () => {
    const next = name.trim();
    if (!ws || next === ws.vaultName) return setError(null);
    if (!next) return setError("Name needed");
    setError(null);
    await backend.renameVault(next);
    invalidate();
    toast("Renamed");
  };
  const save = (patch: Parameters<typeof update>[0]) => void update(patch).catch(() => toast("Couldn't save"));

  return (
    <>
      <h1 className="h24" style={{ marginBottom: 8 }}>
        General
      </h1>
      <SetRow title="Vault name" sub="Shown on the unlock screen">
        <div style={{ width: 220 }}>
          <div className={`input${error ? " err" : ""}`}>
            <input
              className="v"
              aria-label="Vault name"
              value={name}
              maxLength={64}
              spellCheck={false}
              onChange={(e) => setName(e.target.value)}
              onBlur={() => void rename()}
              onKeyDown={(e) => e.key === "Enter" && void rename()}
            />
          </div>
          {error && <div className="ferr">{error}</div>}
        </div>
      </SetRow>
      <div className="sec-h">
        <span className="l12 dim">Startup</span>
      </div>
      <SetRow title="Start Drakos when you sign in">
        <Toggle label="Start Drakos when you sign in" checked={prefs.startAtLogin} onChange={(startAtLogin) => save({ startAtLogin })} />
      </SetRow>
      <SetRow title="Keep running when the window closes" sub="Agents and the CLI need Drakos running">
        <Toggle label="Keep running when the window closes" checked={prefs.keepRunning} onChange={(keepRunning) => save({ keepRunning })} />
      </SetRow>
    </>
  );
}
