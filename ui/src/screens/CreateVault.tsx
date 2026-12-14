import { useEffect, useState, type FormEvent } from "react";
import { useApp } from "../app/AppContext";
import { useBackend } from "../backend/context";
import { Button } from "../components/Button";
import { Field } from "../components/Field";
import { Icon } from "../components/Icon";
import { Center } from "./Unlock";

const STRENGTH_LABEL = ["Too short", "Weak", "Weak", "Strong", "Strong"] as const;

export function CreateVault() {
  const backend = useBackend();
  const { vaultCreated } = useApp();
  const [password, setPassword] = useState("");
  const [confirm, setConfirm] = useState("");
  const [strength, setStrength] = useState<0 | 1 | 2 | 3 | 4>(0);

  useEffect(() => {
    let live = true;
    backend.passwordStrength(password).then((s) => {
      if (live) setStrength(s);
    });
    return () => {
      live = false;
    };
  }, [backend, password]);

  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const matches = confirm.length > 0 && confirm === password;
  const ready = strength >= 3 && matches;
  const barColor = strength >= 3 ? "var(--ok)" : "var(--warn)";

  async function submit(e: FormEvent) {
    e.preventDefault();
    if (!ready || busy) return;
    setBusy(true);
    setError(null);
    try {
      const { secretKey } = await backend.createVault(password);
      vaultCreated(secretKey);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Couldn't create the vault");
    } finally {
      setBusy(false);
    }
  }

  return (
    <Center width={400}>
      <form onSubmit={submit}>
        <div className="l13 dim" style={{ marginBottom: 8 }}>
          Step 1 of 2
        </div>
        <h1 className="h24">Create a master password</h1>
        <div className="l14 muted" style={{ margin: "6px 0 24px" }}>
          It can't be reset. Use four or more random words.
        </div>
        <Field
          label="Password"
          value={password}
          onChange={(v) => {
            setPassword(v);
            setError(null);
          }}
          secret
          initiallyVisible
          autoFocus
        />
        <div className="row gap4" style={{ marginTop: 8 }} aria-hidden="true">
          {[0, 1, 2, 3].map((i) => (
            <span key={i} style={{ flex: 1, height: 3, borderRadius: 2, background: i < strength ? barColor : "var(--line2)" }} />
          ))}
        </div>
        <div className="l13 dim" style={{ marginTop: 6, minHeight: 16 }}>
          {password ? STRENGTH_LABEL[strength] : ""}
        </div>
        <Field
          label="Confirm password"
          labelStyle={{ marginTop: 18 }}
          value={confirm}
          onChange={(v) => {
            setConfirm(v);
            setError(null);
          }}
          type="password"
          trailing={
            matches ? (
              <span className="ok" aria-label="Passwords match" role="img">
                <Icon name="check" size={14} />
              </span>
            ) : null
          }
        />
        <Button type="submit" variant="primary" full disabled={!ready || busy} style={{ marginTop: 24 }}>
          Continue
        </Button>
        {error && <div className="ferr">{error}</div>}
      </form>
    </Center>
  );
}
