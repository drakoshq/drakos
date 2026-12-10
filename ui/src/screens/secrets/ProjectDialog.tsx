import { useState, type FormEvent } from "react";
import { Button } from "../../components/Button";
import { Dialog } from "../../components/Dialog";
import { Field } from "../../components/Field";

/** Ask for a project name. `onSubmit` rejects with a short message to show ("Name taken"). */
export function NameDialog({
  title,
  action,
  initial = "",
  onSubmit,
  onClose,
}: {
  title: string;
  action: string;
  initial?: string;
  onSubmit(name: string): Promise<void>;
  onClose(): void;
}) {
  const [name, setName] = useState(initial);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  async function submit(e?: FormEvent) {
    e?.preventDefault();
    const n = name.trim();
    if (!n) return setError("Name needed");
    if (n.includes("/")) return setError("No / in names");
    setBusy(true);
    try {
      await onSubmit(n);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Couldn't save");
    } finally {
      setBusy(false);
    }
  }

  return (
    <Dialog
      title={title}
      onClose={onClose}
      width={400}
      footer={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="primary" disabled={busy} onClick={() => void submit()}>
            {action}
          </Button>
        </>
      }
    >
      <form onSubmit={submit}>
        <Field
          label="Name"
          value={name}
          onChange={(v) => {
            setName(v);
            setError(null);
          }}
          error={error}
          maxLength={64}
        />
      </form>
    </Dialog>
  );
}

/** "Delete X?" with one destructive button. */
export function ConfirmDialog({
  title,
  body,
  action,
  onConfirm,
  onClose,
}: {
  title: string;
  body: string;
  action: string;
  onConfirm(): Promise<void>;
  onClose(): void;
}) {
  const [busy, setBusy] = useState(false);
  return (
    <Dialog
      title={title}
      onClose={onClose}
      width={400}
      footer={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button
            variant="primary"
            disabled={busy}
            data-autofocus
            onClick={async () => {
              setBusy(true);
              await onConfirm().finally(() => setBusy(false));
            }}
          >
            {action}
          </Button>
        </>
      }
    >
      <div className="l14 muted">{body}</div>
    </Dialog>
  );
}
