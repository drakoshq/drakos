import { useEffect, useRef, useState, type FormEvent } from "react";
import { useApp, useData } from "../../app/AppContext";
import { useToast } from "../../app/toast";
import { useBackend } from "../../backend/context";
import { ENVS, type EnvName, type EnvPreview, type ProjectNode } from "../../backend/types";
import { Button } from "../../components/Button";
import { Seg, Select } from "../../components/Controls";
import { Dialog } from "../../components/Dialog";
import { Field } from "../../components/Field";

export type AddMode = "one" | "paste";
const MODES = { one: "One secret", paste: "Paste .env" } as const;
const NAME = /^[A-Z][A-Z0-9_]*$/;

const flatten = (nodes: ProjectNode[], parent: string[] = []): string[][] =>
  nodes.flatMap((n) => [[...parent, n.name], ...flatten(n.children, [...parent, n.name])]);

/** The value after `=` on a given 1-based line, for building the entries to add. */
interface Props {
  project: string[];
  initialEnv: EnvName;
  initialMode: AddMode;
  initialName?: string;
  onClose(): void;
}

export function AddSecretsDialog({ project: initialProject, initialEnv, initialMode, initialName, onClose }: Props) {
  const backend = useBackend();
  const { invalidate } = useApp();
  const toast = useToast();
  const ws = useData(() => backend.workspace(), []);
  const [mode, setMode] = useState<AddMode>(initialMode);
  const [project, setProject] = useState(initialProject);
  const [env, setEnv] = useState(initialEnv);
  const [name, setName] = useState(initialName ?? "");
  const [value, setValue] = useState("");
  const [text, setText] = useState("");
  const [editing, setEditing] = useState(true);
  // A preview is for the text, project and environment it was asked about;
  // saving waits until the one on screen matches what would be saved.
  const previewKey = JSON.stringify([text, project, env]);
  const [previewed, setPreviewed] = useState<{ key: string; preview: EnvPreview | null; error: string | null }>({
    key: "",
    preview: null,
    error: null,
  });
  const preview = previewed.preview ?? { entries: [], errors: [] };
  const previewFresh = previewed.key === previewKey && previewed.preview !== null;
  // One save at a time: a double click must not add the same value twice.
  const [saving, setSaving] = useState(false);
  const saving_ = useRef(false);

  useEffect(() => {
    let live = true;
    const key = JSON.stringify([text, project, env]);
    backend.previewEnv(text, project, env).then(
      (p) => {
        if (live) setPreviewed({ key, preview: p, error: null });
      },
      (e: unknown) => {
        if (live) setPreviewed({ key, preview: null, error: e instanceof Error ? e.message : "Couldn't read the text" });
      },
    );
    return () => {
      live = false;
    };
  }, [backend, text, project, env]);

  const nameError = mode === "one" && name && !NAME.test(name) ? "Use A–Z, 0–9 and _" : null;
  const count = mode === "one" ? (name && value && !nameError ? 1 : 0) : preview.entries.length;
  const blocked = mode === "one" ? count === 0 : !previewFresh || count === 0 || preview.errors.length > 0;
  const submitLabel = mode === "one" || count === 1 ? "Add secret" : count === 0 ? "Add secrets" : `Add ${count} secrets`;

  async function submit(e?: FormEvent) {
    e?.preventDefault();
    if (blocked || saving_.current) return;
    saving_.current = true;
    setSaving(true);
    let added: number;
    try {
      if (mode === "paste") {
        // The app parses .env (quotes, comments): one parser for preview and save.
        added = await backend.addEnv(project, env, text);
      } else if (initialName && name === initialName) {
        // Set value on an existing secret: a new version, the old one kept.
        await backend.setSecret(project, name, env, value).catch(async (e: Error) => {
          if (e.message !== "Not found") throw e;
          // Inherited: defining it here hides the parent's.
          await backend.addSecrets(project, env, [{ name, value }]);
        });
        added = 1;
      } else {
        await backend.addSecrets(project, env, [{ name, value }]);
        added = 1;
      }
    } catch (e) {
      toast.error(e instanceof Error ? e.message : "Couldn't save");
      return;
    } finally {
      // Cleared on failure too, so the user can try again.
      saving_.current = false;
      setSaving(false);
    }
    invalidate();
    onClose();
    toast(added === 1 ? "Added 1 secret" : `Added ${added} secrets`);
  }

  const projectOptions = ws ? flatten(ws.projects).map((p) => p.join(" / ")) : [project.join(" / ")];

  return (
    <Dialog
      title="Add secrets"
      onClose={onClose}
      footer={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button type="submit" form="add-secrets" variant="primary" disabled={blocked || saving}>
            {submitLabel}
          </Button>
        </>
      }
    >
      {/* A form, so Enter in Name or Value adds the secret. */}
      <form id="add-secrets" onSubmit={submit}>
        <div className="row gap12" style={{ marginBottom: 16 }}>
          <Seg label="How to add" options={[MODES.one, MODES.paste]} value={MODES[mode]} onChange={(v) => setMode(v === MODES.one ? "one" : "paste")} />
          <span className="grow" />
          <span className="l13 dim">to</span>
          <Select label="Project" icon="folder" value={project.join(" / ")} options={projectOptions} onChange={(v) => setProject(v.split(" / "))} />
          <Select<EnvName> label="Environment" value={env} options={ENVS} onChange={setEnv} />
        </div>
        {mode === "one" ? (
          <>
            <Field label="Name" value={name} onChange={(v) => setName(v.trim())} error={nameError} placeholder="RESEND_API_KEY" />
            <Field label="Value" labelStyle={{ marginTop: 14 }} value={value} onChange={setValue} secret />
          </>
        ) : (
          <>
            <PasteBox text={text} onChange={setText} editing={editing || !text} setEditing={setEditing} errorLines={new Set(preview.errors.map((e) => e.line))} />
            {preview.errors[0] && <div className="ferr">{preview.errors[0].message}</div>}
            {previewed.key === previewKey && previewed.error && (
              <div className="ferr" role="alert">
                {previewed.error}
              </div>
            )}
            {preview.entries.length > 0 && (
              <div style={{ marginTop: 18 }}>
                <span className="lab">{preview.entries.length === 1 ? "1 secret" : `${preview.entries.length} secrets`}</span>
                {preview.entries.map((e) => (
                  <div className="row l14" style={{ height: 32 }} key={e.line}>
                    <span className="grow">{e.name}</span>
                    {e.status === "new" ? <span className="l13 dim">New</span> : <span className="l13 warn">Replaces current value</span>}
                  </div>
                ))}
              </div>
            )}
          </>
        )}
      </form>
    </Dialog>
  );
}

/** Edit as plain text; once focus leaves, show numbered lines with values masked. */
function PasteBox({ text, onChange, editing, setEditing, errorLines }: { text: string; onChange(v: string): void; editing: boolean; setEditing(v: boolean): void; errorLines: Set<number> }) {
  const hasError = errorLines.size > 0;
  if (editing) {
    return (
      <div className={`input${hasError ? " err" : ""}`} style={{ height: "auto", display: "block", padding: "10px 12px" }}>
        <textarea
          aria-label=".env contents"
          className="paste"
          rows={5}
          value={text}
          spellCheck={false}
          placeholder="Paste a .env file"
          onFocus={() => setEditing(true)}
          onChange={(e) => onChange(e.target.value)}
          onBlur={() => setEditing(false)}
        />
      </div>
    );
  }
  const lines = text.split(/\r?\n/);
  return (
    <button type="button" className={`input${hasError ? " err" : ""} pasted`} aria-label="Edit pasted .env" title="Edit pasted .env" onClick={() => setEditing(true)}>
      {lines.map((raw, i) => {
        const n = i + 1;
        const s = raw.trim();
        const eq = s.indexOf("=");
        const comment = s.startsWith("#");
        const bad = errorLines.has(n);
        return (
          <div className="row gap12" style={{ height: 24 }} key={i}>
            <span className="faint" style={{ width: 14, textAlign: "right" }}>
              {n}
            </span>
            <span className={comment ? "dim" : bad ? "bad" : ""} style={bad ? { textDecoration: "underline wavy var(--bad)", textUnderlineOffset: 4 } : undefined}>
              {eq < 0 || comment ? s : s.slice(0, eq)}
              {eq >= 0 && !comment && <span className="mask">=••••••••••••</span>}
            </span>
          </div>
        );
      })}
    </button>
  );
}
