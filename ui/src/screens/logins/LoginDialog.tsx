import { useRef, useState } from "react";
import { useApp } from "../../app/AppContext";
import { useToast } from "../../app/toast";
import { useBackend } from "../../backend/context";
import type { LoginDetail, LoginInput, LoginUrl, MatchRule, PasswordOptions } from "../../backend/types";
import { Button, IconButton } from "../../components/Button";
import { Checkbox } from "../../components/Checkbox";
import { Select } from "../../components/Controls";
import { Dialog } from "../../components/Dialog";
import { Field } from "../../components/Field";
import { Slider } from "../../components/Slider";
import type { LoginFilter } from "../../lib/routes";

const RULES: Record<MatchRule, string> = { domain: "Domain", host: "Exact host" };
const NO_FOLDER = "No folder";
const KINDS: [keyof Omit<PasswordOptions, "length">, string][] = [
  ["lowercase", "a–z"],
  ["uppercase", "A–Z"],
  ["digits", "0–9"],
  ["symbols", "Symbols"],
];

type FieldKey = "title" | "urls" | "username" | "password" | "otp" | "notes";

/** Which field a vault error belongs under; anything else is a toast. */
function fieldFor(message: string): FieldKey | null {
  if (message.startsWith("Use a web address") || message.startsWith("Up to 16")) return "urls";
  if (message === "Use 1–64 characters") return "title";
  if (message.startsWith("Username")) return "username";
  if (message === "Value too long" || message.startsWith("Pick at least") || message.startsWith("Use 8–128")) return "password";
  if (message.includes("one-time code") || message.includes("otpauth")) return "otp";
  if (message.startsWith("Notes")) return "notes";
  return null;
}

/** Add a login, or edit one. Editing never shows the stored password or one-time-code key. */
export function LoginDialog({
  login,
  folders,
  initialFolder = null,
  filter,
  onClose,
}: {
  login?: LoginDetail;
  folders: string[];
  initialFolder?: string | null;
  filter?: LoginFilter;
  onClose(): void;
}) {
  const backend = useBackend();
  const toast = useToast();
  const { invalidate, navigate } = useApp();
  const [title, setTitle] = useState(login?.title ?? "");
  const [urls, setUrls] = useState<LoginUrl[]>(login?.urls.length ? login.urls : [{ url: "", rule: "domain" }]);
  const [username, setUsername] = useState(login?.username ?? "");
  const [password, setPassword] = useState("");
  const [gen, setGen] = useState<PasswordOptions | null>(null);
  const [hasOtp, setHasOtp] = useState(!!login?.otp);
  const [otpKey, setOtpKey] = useState("");
  const [folder, setFolder] = useState<string | null>(login ? login.folder : initialFolder);
  const [notes, setNotes] = useState(login?.notes ?? "");
  const [errors, setErrors] = useState<Partial<Record<FieldKey, string>>>({});
  const [saving, setSaving] = useState(false);
  const saving_ = useRef(false);
  // Generator results arrive in order of asking; only the newest one counts.
  const genSeq = useRef(0);

  const clear = (k: FieldKey) => setErrors((e) => ({ ...e, [k]: undefined }));

  async function generate(o: PasswordOptions) {
    setGen(o);
    const seq = ++genSeq.current;
    try {
      const p = await backend.generatePassword(o);
      if (seq === genSeq.current) {
        setPassword(p);
        clear("password");
      }
    } catch (e) {
      if (seq === genSeq.current) setErrors((x) => ({ ...x, password: e instanceof Error ? e.message : "Couldn't generate" }));
    }
  }

  function setUrl(i: number, patch: Partial<LoginUrl>) {
    setUrls(urls.map((u, j) => (j === i ? { ...u, ...patch } : u)));
    clear("urls");
  }

  async function submit() {
    if (saving_.current) return;
    saving_.current = true;
    setSaving(true);
    const input: LoginInput = {
      title,
      urls,
      username,
      password: password || null,
      totp: otpKey.trim() ? { kind: "set", key: otpKey } : login?.otp && !hasOtp ? { kind: "remove" } : { kind: "keep" },
      notes,
      folder,
    };
    try {
      if (login) {
        await backend.updateLogin(login.id, input);
        invalidate();
        onClose();
        toast(`Saved ${title.trim() || "login"}`);
      } else {
        const id = await backend.createLogin(input);
        invalidate();
        onClose();
        navigate({ name: "logins", filter, loginId: id });
      }
    } catch (e) {
      const message = e instanceof Error ? e.message : "Couldn't save";
      const k = fieldFor(message);
      if (k) setErrors({ [k]: message });
      else toast.error(message);
    } finally {
      saving_.current = false;
      setSaving(false);
    }
  }

  const gap = { marginTop: 14 };
  return (
    <Dialog
      title={login ? "Edit login" : "Add login"}
      onClose={onClose}
      width={560}
      footer={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="primary" disabled={saving} onClick={() => void submit()}>
            {login ? "Save" : "Add login"}
          </Button>
        </>
      }
    >
      <form
        onSubmit={(e) => {
          e.preventDefault();
          void submit();
        }}
      >
        <Field label="Title" value={title} onChange={(v) => (setTitle(v), clear("title"))} error={errors.title} maxLength={64} placeholder="GitHub" />

        <span className="flabel" style={gap}>
          Websites
        </span>
        {urls.map((u, i) => (
          <div className="row gap8" key={i} style={{ marginTop: i ? 8 : 0 }}>
            <div className={`input grow${errors.urls ? " err" : ""}`}>
              <input
                className="v"
                aria-label={i === 0 ? "Website" : `Website ${i + 1}`}
                value={u.url}
                placeholder="github.com"
                spellCheck={false}
                autoComplete="off"
                onChange={(e) => setUrl(i, { url: e.target.value })}
              />
            </div>
            <Select<string>
              label="Match"
              value={RULES[u.rule]}
              options={Object.values(RULES)}
              onChange={(v) => setUrl(i, { rule: v === RULES.host ? "host" : "domain" })}
              menuStyle={{ width: 160, right: 0 }}
            />
            {urls.length > 1 && <IconButton small icon="x" label={i === 0 ? "Remove website" : `Remove website ${i + 1}`} onClick={() => setUrls(urls.filter((_, j) => j !== i))} />}
          </div>
        ))}
        {errors.urls && <div className="ferr">{errors.urls}</div>}
        {urls.length < 16 && (
          <Button small variant="ghost" icon="plus" style={{ marginTop: 6 }} onClick={() => setUrls([...urls, { url: "", rule: "domain" }])}>
            Add website
          </Button>
        )}

        <Field label="Username" labelStyle={gap} value={username} onChange={(v) => (setUsername(v), clear("username"))} error={errors.username} />

        <Field
          label="Password"
          labelStyle={gap}
          value={password}
          onChange={(v) => {
            // Typing wins over a password still being generated.
            genSeq.current += 1;
            setPassword(v);
            clear("password");
          }}
          error={errors.password}
          secret
          initiallyVisible={false}
          placeholder={login?.hasPassword ? "Unchanged" : undefined}
          trailing={<IconButton small icon="dice" label="Generate password" onClick={() => void generate(gen ?? { length: 20, lowercase: true, uppercase: true, digits: true, symbols: true })} />}
        />
        {gen && (
          <div className="row gap12" style={{ marginTop: 10, flexWrap: "wrap" }}>
            <Slider label="Length" value={gen.length} min={8} max={64} step={1} format={(v) => String(v)} width={140} onChange={(length) => void generate({ ...gen, length })} />
            {KINDS.map(([k, label]) => (
              <Checkbox key={k} label={label} checked={gen[k]} onChange={(on) => void generate({ ...gen, [k]: on })} />
            ))}
          </div>
        )}

        {hasOtp ? (
          <>
            <span className="flabel" style={gap}>
              One-time code
            </span>
            <div className="row gap8 l14">
              <span className="grow muted">Set up</span>
              <IconButton small icon="trash" label="Remove one-time code" onClick={() => setHasOtp(false)} />
            </div>
          </>
        ) : (
          <Field
            label="One-time code key"
            labelStyle={gap}
            value={otpKey}
            onChange={(v) => (setOtpKey(v), clear("otp"))}
            error={errors.otp}
            secret
            placeholder="Setup key or otpauth:// link"
          />
        )}

        <span className="flabel" style={gap}>
          Folder
        </span>
        {/* "No folder" is a label, not a value: a folder may have that name. */}
        <Select
          label="Folder"
          icon="folder"
          value={folder ?? NO_FOLDER}
          items={[
            { label: NO_FOLDER, checked: folder === null, onSelect: () => setFolder(null) },
            ...folders.map((f) => ({ label: f, checked: folder === f, onSelect: () => setFolder(f) })),
          ]}
          menuStyle={{ width: 200 }}
        />

        <label className="flabel" htmlFor="login-notes" style={{ ...gap, display: "block" }}>
          Notes
        </label>
        <div className={`input${errors.notes ? " err" : ""}`} style={{ height: "auto", display: "block", padding: "8px 12px" }}>
          <textarea id="login-notes" className="paste" rows={3} value={notes} maxLength={10_000} onChange={(e) => (setNotes(e.target.value), clear("notes"))} />
        </div>
        {errors.notes && <div className="ferr">{errors.notes}</div>}
      </form>
    </Dialog>
  );
}
