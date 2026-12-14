import { useEffect, useState, type FormEvent, type ReactNode } from "react";
import { useApp, useData } from "../app/AppContext";
import { useAppInfo, useBackend } from "../backend/context";
import { Button } from "../components/Button";
import { Field } from "../components/Field";
import { Mark } from "../components/Mark";
import { WindowControls } from "../shell/WindowControls";
import { barDrag } from "../shell/barDrag";
import { labels } from "../lib/platform";
import { formatAge } from "../lib/time";

/** The top strip of screens without the top bar: the window buttons, and the window drags from it. */
export function GateBar() {
  const backend = useBackend();
  const mac = labels(useAppInfo().platform).trafficLights;
  return (
    <div className="gatebar" {...(mac ? { "data-tauri-drag-region": "deep" } : barDrag(backend.window))}>
      <WindowControls />
    </div>
  );
}

export function Center({ width, children }: { width: number; children: ReactNode }) {
  return (
    <div className="app">
      <GateBar />
      <div className="gate">
        <div style={{ width }}>{children}</div>
      </div>
    </div>
  );
}

export function Unlock() {
  const backend = useBackend();
  const { unlocked } = useApp();
  const ws = useData(() => backend.workspace(), []);
  const [password, setPassword] = useState("");
  const [secretKey, setSecretKey] = useState("");
  // This device's keychain has no Secret Key: ask for it (Emergency Kit).
  const [needsKey, setNeedsKey] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [keyError, setKeyError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    void backend.needsSecretKey().then(setNeedsKey);
  }, [backend]);

  async function submit(e: FormEvent) {
    e.preventDefault();
    if (busy) return;
    setBusy(true);
    let result;
    try {
      result = await backend.unlock(password, needsKey ? secretKey : undefined);
    } catch (err) {
      return setError(err instanceof Error ? err.message : "Couldn't unlock");
    } finally {
      setBusy(false);
    }
    if (result.ok) {
      return unlocked().catch((err) => setError(err instanceof Error ? err.message : "Couldn't open the vault. Try again"));
    }
    if (result.error === "bad-secret-key") {
      setNeedsKey(true);
      setKeyError("Wrong Secret Key");
    } else setError(needsKey ? "Wrong password or Secret Key" : "Wrong password");
  }

  return (
    <Center width={380}>
      <div style={{ textAlign: "center", marginBottom: 28 }}>
        <span className="mark" style={{ width: 52, height: 52, margin: "0 auto 16px" }}>
          <Mark />
        </span>
        <h1 className="h24">{ws?.vaultName ?? " "}</h1>
        <div className="l13 dim" style={{ marginTop: 4 }}>
          {ws ? `Locked ${formatAge(ws.lockedAt, new Date(), "long")} ago` : " "}
        </div>
      </div>
      <form onSubmit={submit}>
        <Field
          label="Master password"
          value={password}
          onChange={(v) => {
            setPassword(v);
            setError(null);
          }}
          error={error}
          secret
          autoFocus
        />
        {needsKey && (
          <Field
            label="Secret Key"
            labelStyle={{ marginTop: 14 }}
            value={secretKey}
            onChange={(v) => {
              setSecretKey(v);
              setKeyError(null);
            }}
            error={keyError}
            placeholder="A3-XXXXXX-XXXXXX-XXXXXX-XXXXXX-XXXXXX"
          />
        )}
        <Button type="submit" variant="primary" full style={{ marginTop: 20 }} disabled={busy}>
          Unlock
        </Button>
      </form>
    </Center>
  );
}
