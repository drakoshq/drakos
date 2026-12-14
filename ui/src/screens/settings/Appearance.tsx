import { useRef, useState } from "react";
import { useToast } from "../../app/toast";
import { Button, IconButton } from "../../components/Button";
import { Menu } from "../../components/Menu";
import { Select } from "../../components/Controls";
import { Orb } from "../../components/Orb";
import { useRadioGroup } from "../../components/Radio";
import { Slider } from "../../components/Slider";
import { usePrefs, type PrefsChange } from "../../prefs/AppearanceProvider";
import { MAX_CUSTOM_THEMES, type CustomThemePref, type Prefs, type TextSize } from "../../prefs/types";
import type { SchemePref, ThemeDef } from "../../theme/palette";
import { MAX_THEME_FILE, parseThemeFile } from "../../theme/themeFile";
import { SchemePreview } from "./SchemePreview";
import { SetRow } from "./SetRow";
import { MAX_NAME, ThemeDialog, type ThemeDraft } from "./ThemeDialog";

const SCHEMES: { value: SchemePref; label: string }[] = [
  { value: "system", label: "System" },
  { value: "light", label: "Light" },
  { value: "dark", label: "Dark" },
];
const SIZES: { value: TextSize; label: string }[] = [
  { value: "small", label: "Small" },
  { value: "default", label: "Default" },
  { value: "large", label: "Large" },
];

const newId = () => [...crypto.getRandomValues(new Uint8Array(4))].map((b) => b.toString(16).padStart(2, "0")).join("");
const bareId = (themeId: string) => themeId.replace(/^custom:/, "");

/** Cut to `max` code points (never splitting one), without trailing spaces. */
const fit = (s: string, max: number) => [...s].slice(0, max).join("").trimEnd();

/** "Jade copy", or "Jade copy 2" when that is taken; the base is shortened so the result stays within the name limit. */
export function freeName(base: string, taken: string[]): string {
  const used = new Set(taken.map((t) => t.toLowerCase()));
  const first = fit(base, MAX_NAME);
  if (!used.has(first.toLowerCase())) return first;
  for (let n = 2; ; n++) {
    const suffix = ` ${n}`;
    const name = fit(base, MAX_NAME - suffix.length) + suffix;
    if (!used.has(name.toLowerCase())) return name;
  }
}

type Editing = { mode: "create"; draft: ThemeDraft } | { mode: "edit"; id: string; draft: ThemeDraft };

export function Appearance() {
  const { prefs, update, themes, store } = usePrefs();
  const toast = useToast();
  const save = (change: PrefsChange) => update(change).catch(() => toast.error("Couldn't save"));
  const [editing, setEditing] = useState<Editing | null>(null);
  const [menuFor, setMenuFor] = useState<string | null>(null);
  const fileRef = useRef<HTMLInputElement>(null);
  const full = prefs.customThemes.length >= MAX_CUSTOM_THEMES;
  const names = themes.map((t) => t.name);
  // An import reads its file first: by then themes may have been added or
  // removed, so it uses what's current then, not what was on screen at the start.
  const latest = useRef({ prefs, names });
  latest.current = { prefs, names };

  const duplicate = (t: ThemeDef) =>
    setEditing({ mode: "create", draft: { name: freeName(`${t.name} copy`, names), accent: t.dark.accent, tint: Math.round(t.strength * 50) } });

  const addTheme = (d: ThemeDraft) => {
    const now = latest.current.prefs;
    if (now.customThemes.length >= MAX_CUSTOM_THEMES) return toast.error(`Up to ${MAX_CUSTOM_THEMES} themes`);
    const c: CustomThemePref = { id: newId(), name: d.name, accent: d.accent, tint: d.tint };
    // Built on the saved list when it runs: an earlier add that fails isn't
    // carried along by this one.
    void save((p) =>
      p.customThemes.length >= MAX_CUSTOM_THEMES ? {} : { customThemes: [...p.customThemes, c], theme: `custom:${c.id}` },
    );
  };

  const submit = (d: ThemeDraft) => {
    if (editing?.mode === "edit") {
      const id = editing.id;
      void save((p) => ({ customThemes: p.customThemes.map((c) => (`custom:${c.id}` === id ? { ...c, ...d } : c)) }));
    } else addTheme(d);
    setEditing(null);
  };

  const remove = (id: string) =>
    void save((p) => ({
      customThemes: p.customThemes.filter((c) => `custom:${c.id}` !== id),
      ...(p.theme === id ? { theme: "drakos" } : {}),
    }));

  const exportTheme = async (t: ThemeDef) => {
    try {
      if ((await store.exportTheme(t.id)) === "saved") toast(`Exported ${t.name}`);
    } catch {
      toast.error("Couldn't export");
    }
  };

  const importFile = async (f: File | undefined) => {
    if (fileRef.current) fileRef.current.value = "";
    if (!f) return;
    const parsed = f.size > MAX_THEME_FILE ? ({ ok: false } as const) : parseThemeFile(await f.text());
    if (!parsed.ok) return toast.error("Not a Drakos theme");
    addTheme({ name: freeName(parsed.name, latest.current.names), accent: parsed.accent, tint: parsed.tint });
  };
  const schemeRadio = useRadioGroup(
    SCHEMES.map((s) => s.value),
    prefs.scheme,
    (scheme) => void save({ scheme }),
  );
  const themeRadio = useRadioGroup(
    themes.map((t) => t.id),
    prefs.theme,
    (theme) => void save({ theme }),
  );

  return (
    <div style={{ maxWidth: 880 }}>
      <h1 className="h24" style={{ marginBottom: 20 }}>
        Appearance
      </h1>
      <h2 className="l14s" style={{ marginBottom: 10 }}>
        Colour scheme
      </h2>
      <div className="schemes" role="radiogroup" aria-label="Colour scheme">
        {SCHEMES.map((s) => (
          <button key={s.value} className="scard" {...schemeRadio(s.value)}>
            <SchemePreview scheme={s.value} />
            <span className="l13">{s.label}</span>
          </button>
        ))}
      </div>
      <div className="row" style={{ margin: "28px 0 10px", minHeight: 28 }}>
        <h2 className="l14s grow">Theme</h2>
        <span className="row gap8">
          <Button
            small
            icon="brush"
            disabled={full}
            title={full ? "Up to 20 themes" : undefined}
            onClick={() => setEditing({ mode: "create", draft: { name: freeName("My theme", names), accent: "#0071f6", tint: 50 } })}
          >
            Create theme
          </Button>
          <Button small icon="upload" disabled={full} title={full ? "Up to 20 themes" : undefined} onClick={() => fileRef.current?.click()}>
            Import
          </Button>
          <input
            ref={fileRef}
            type="file"
            accept=".json,application/json"
            hidden
            data-testid="theme-file"
            onChange={(e) => void importFile(e.target.files?.[0])}
          />
        </span>
      </div>
      <div className="themes" role="radiogroup" aria-label="Theme">
        {themes.map((t) => {
          const on = t.id === prefs.theme;
          return (
            <div key={t.id} className="tcard">
              <button className="tpick" aria-label={t.name} {...themeRadio(t.id)}>
                <span className="orbs">
                  <Orb theme={t} scheme="light" on={on} />
                  <Orb theme={t} scheme="dark" on={on} />
                </span>
                <span className="l14s ellipsis">{t.name}</span>
              </button>
              <span className="tacts">
                <IconButton small icon="copy" label={`Duplicate ${t.name}`} disabled={full} onClick={() => duplicate(t)} />
                {t.id.startsWith("custom:") && (
                  <span style={{ position: "relative", display: "inline-flex" }}>
                    <IconButton small icon="more" label={`${t.name} options`} aria-haspopup="menu" onClick={() => setMenuFor(t.id)} />
                    {menuFor === t.id && (
                      <Menu
                        label={`${t.name} options`}
                        style={{ width: 160, top: 32 }}
                        onClose={() => setMenuFor(null)}
                        items={[
                          {
                            label: "Edit",
                            icon: "pen",
                            onSelect: () => {
                              const c = prefs.customThemes.find((x) => x.id === bareId(t.id))!;
                              setEditing({ mode: "edit", id: t.id, draft: { name: c.name, accent: c.accent, tint: c.tint } });
                            },
                          },
                          { label: "Export", icon: "download", onSelect: () => void exportTheme(t) },
                          { label: "Delete", icon: "trash", onSelect: () => remove(t.id) },
                        ]}
                      />
                    )}
                  </span>
                )}
              </span>
            </div>
          );
        })}
      </div>
      <h2 className="l14s" style={{ margin: "28px 0 2px" }}>
        Interface
      </h2>
      <SetRow title="Contrast" sub="Borders and secondary text">
        <Slider label="Contrast" min={50} max={150} step={5} value={prefs.contrast} format={(v) => `${v}%`} onChange={(contrast) => void save({ contrast })} />
      </SetRow>
      {editing && (
        <ThemeDialog
          mode={editing.mode}
          initial={editing.draft}
          taken={names.filter((n) => editing.mode === "create" || n !== editing.draft.name)}
          onSubmit={submit}
          onClose={() => setEditing(null)}
        />
      )}
      <SetRow title="Text size">
        <Select
          label="Text size"
          style={{ minWidth: 140 }}
          menuStyle={{ width: 200 }}
          value={SIZES.find((s) => s.value === prefs.textSize)!.label}
          options={SIZES.map((s) => s.label)}
          onChange={(l) => void save({ textSize: SIZES.find((s) => s.label === l)!.value })}
        />
      </SetRow>
    </div>
  );
}
