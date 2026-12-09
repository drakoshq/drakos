import { useState, type FormEvent, type ReactNode } from "react";
import { useApp, useData } from "../app/AppContext";
import { useToast } from "../app/toast";
import { useAppInfo, useBackend } from "../backend/context";
import { Button } from "../components/Button";
import { Field } from "../components/Field";
import { Mark } from "../components/Mark";
import { labels } from "../lib/platform";
import { formatAge } from "../lib/time";

export function Center({ width, children }: { width: number; children: ReactNode }) {
  return (
    <div className="app" style={{ alignItems: "center", justifyContent: "center" }}>
      <div style={{ width }}>{children}</div>
    </div>
  );
}

export function Unlock() {
  const backend = useBackend();
  const { unlocked } = useApp();
  const toast = useToast();
  const info = useAppInfo();
  const ws = useData(() => backend.workspace(), []);
  const [password, setPassword] = useState("");
  const [error, setError] = useState<string | null>(null);
  const biometric = labels(info.platform).biometric;

  async function submit(e: FormEvent) {
    e.preventDefault();
    const result = await backend.unlock(password);
    if (result.ok) unlocked();
    else setError("Wrong password");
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
        <Button type="submit" variant="primary" full style={{ marginTop: 20 }}>
          Unlock
        </Button>
        {biometric && (
          <Button variant="ghost" full icon="finger" style={{ marginTop: 8 }} onClick={() => toast("Not in this build")}>
            {`Use ${biometric}`}
          </Button>
        )}
      </form>
    </Center>
  );
}
