import { useState } from "react";
import { Button } from "../../components/Button";
import { Dialog } from "../../components/Dialog";
import { Field } from "../../components/Field";
import { Orb } from "../../components/Orb";
import { useRadioGroup } from "../../components/Radio";
import { Slider } from "../../components/Slider";
import { customTheme } from "../../theme/palette";
import { HEX } from "../../theme/themeFile";

export interface ThemeDraft {
  name: string;
  accent: string;
  tint: number;
}

// No purple: the design rules keep it out of every preset.
/** Longest theme name, in code points (the theme file and prefs.rs agree). */
export const MAX_NAME = 32;

const SWATCHES: { name: string; hex: string }[] = [
  { name: "Blue", hex: "#0071f6" },
  { name: "Green", hex: "#1fae6c" },
  { name: "Teal", hex: "#1ba6c2" },
  { name: "Orange", hex: "#ee6a32" },
  { name: "Pink", hex: "#e44f82" },
  { name: "Gold", hex: "#c9963a" },
];

/** Create or edit a custom theme. `taken` lists names already used (any case). */
export function ThemeDialog({
  mode,
  initial,
  taken,
  onSubmit,
  onClose,
}: {
  mode: "create" | "edit";
  initial: ThemeDraft;
  taken: string[];
  onSubmit(d: ThemeDraft): void;
  onClose(): void;
}) {
  const [name, setName] = useState(initial.name);
  const [hex, setHex] = useState(initial.accent.toUpperCase());
  const [tint, setTint] = useState(initial.tint);
  const trimmed = name.trim();
  // The same rules as the theme file and the app (prefs.rs): 1–32 characters
  // counted as code points, no control characters.
  const nameError = /\p{Cc}/u.test(trimmed)
    ? "No control characters"
    : [...trimmed].length > MAX_NAME
      ? `Up to ${MAX_NAME} characters`
      : taken.some((t) => t.toLowerCase() === trimmed.toLowerCase())
        ? "Name taken"
        : null;
  const hexOk = HEX.test(hex);
  const hexError = hex && !hexOk ? "Use #RRGGBB" : null;
  const ok = trimmed.length > 0 && !nameError && hexOk;
  const accent = hexOk ? hex.toLowerCase() : initial.accent;
  const preview = customTheme("preview", trimmed, accent, tint);
  const swatch = SWATCHES.find((s) => s.hex === hex.toLowerCase())?.hex ?? "";
  const radio = useRadioGroup(
    SWATCHES.map((s) => s.hex),
    swatch,
    (h) => setHex(h.toUpperCase()),
  );
  const submit = () => ok && onSubmit({ name: trimmed, accent, tint });

  return (
    <Dialog
      title={mode === "create" ? "Create theme" : "Edit theme"}
      width={520}
      onClose={onClose}
      footer={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="primary" disabled={!ok} onClick={submit}>
            {mode === "create" ? "Create" : "Save"}
          </Button>
        </>
      }
    >
      <Field label="Name" value={name} onChange={setName} error={nameError} onKeyDown={(e) => e.key === "Enter" && submit()} />
      <div className="flabel" style={{ marginTop: 18 }}>
        Accent
      </div>
      <div className="row" style={{ gap: 12 }}>
        <div className="row" style={{ gap: 12 }} role="radiogroup" aria-label="Accent">
          {SWATCHES.map((s) => (
            <button key={s.hex} className="swatch" aria-label={s.name} title={s.name} style={{ background: s.hex }} {...radio(s.hex)} />
          ))}
        </div>
        <div style={{ width: 130, marginLeft: "auto" }}>
          <div className={`input${hexError ? " err" : ""}`}>
            <span className="chip" style={{ background: accent }} />
            <input className="v" aria-label="Accent hex" value={hex} maxLength={7} spellCheck={false} onChange={(e) => setHex(e.target.value.trim())} />
          </div>
        </div>
      </div>
      {hexError && (
        <div className="ferr" style={{ textAlign: "right" }}>
          {hexError}
        </div>
      )}
      <div className="flabel" style={{ marginTop: 18 }}>
        Background tint
      </div>
      <Slider label="Background tint" min={0} max={100} step={5} value={tint} width={400} format={(v) => `${v}%`} onChange={setTint} />
      <div className="flabel" style={{ marginTop: 18 }}>
        Preview
      </div>
      <div className="row" style={{ gap: 22, height: 64, paddingLeft: 6 }}>
        <Orb theme={preview} scheme="light" />
        <Orb theme={preview} scheme="dark" />
      </div>
    </Dialog>
  );
}
