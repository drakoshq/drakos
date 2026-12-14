import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { useToast } from "../../app/toast";
import { bindings, checkCombo, comboFromEvent, FIXED, formatCombo, SHORTCUTS, type ShortcutDef } from "../../app/shortcuts";
import { useAppInfo } from "../../backend/context";
import { Button, IconButton } from "../../components/Button";
import { labels } from "../../lib/platform";
import { usePrefs } from "../../prefs/AppearanceProvider";
import type { ShortcutError, ShortcutId } from "../../prefs/types";
import { SetRow } from "./SetRow";

const OS_ERROR: Record<ShortcutError, string> = { taken: "Taken by another app", wayland: "Not available on Wayland" };
const rowName = (s: ShortcutDef) => (s.global ? `${s.label} (anywhere)` : s.label);

function Keys({ keys }: { keys: string[] }) {
  return (
    <span className="row gap4">
      {keys.map((k, i) => (
        <span key={i} className="kbd">
          {k}
        </span>
      ))}
    </span>
  );
}

export function Shortcuts() {
  const { prefs, update, errors } = usePrefs();
  const toast = useToast();
  const mac = labels(useAppInfo().platform).mod === "⌘";
  const all = bindings(prefs);
  const [recording, setRecording] = useState<ShortcutId | null>(null);
  const [problem, setProblem] = useState<{ id: ShortcutId; text: string } | null>(null);
  const buttons = useRef(new Map<ShortcutId, HTMLButtonElement>());

  useEffect(() => {
    const root = document.documentElement;
    if (recording) root.dataset.recording = "true";
    else delete root.dataset.recording;
    return () => {
      delete root.dataset.recording;
    };
  }, [recording]);

  const save = (shortcuts: typeof prefs.shortcuts) => update({ shortcuts }).catch(() => toast.error("Couldn't save"));

  const stop = (id: ShortcutId) => {
    setRecording(null);
    requestAnimationFrame(() => buttons.current.get(id)?.focus());
  };

  const set = (s: ShortcutDef, combo: string | null) => {
    const next = { ...prefs.shortcuts };
    if (combo === s.default) delete next[s.id];
    else next[s.id] = combo;
    void save(next);
  };

  // Resetting can collide too: another shortcut may have taken this one's default.
  const reset = (s: ShortcutDef) => {
    const p = s.default ? checkCombo(s.default, s.id, all) : null;
    if (p) {
      const by = p.error === "used" ? SHORTCUTS.find((x) => x.id === p.by)! : null;
      return setProblem({ id: s.id, text: by ? `Used by ${by.label}` : "Reserved" });
    }
    setProblem(null);
    set(s, s.default);
  };

  const onRecordKey = (s: ShortcutDef, e: KeyboardEvent) => {
    if (e.key === "Tab") return;
    e.preventDefault();
    e.stopPropagation();
    if (e.key === "Escape") return stop(s.id);
    if (e.key === "Backspace") {
      if (!s.global) return;
      set(s, null);
      setProblem(null);
      return stop(s.id);
    }
    const combo = comboFromEvent(e.nativeEvent, mac);
    if (!combo) return;
    const p = checkCombo(combo, s.id, all);
    if (p) {
      const by = p.error === "used" ? SHORTCUTS.find((x) => x.id === p.by)! : null;
      setProblem({ id: s.id, text: by ? `Used by ${by.label}` : "Reserved" });
    } else {
      setProblem(null);
      set(s, combo);
    }
    stop(s.id);
  };

  const row = (s: ShortcutDef) => {
    const name = rowName(s);
    const combo = all[s.id];
    const changed = s.id in prefs.shortcuts;
    const message = problem?.id === s.id ? problem.text : s.global && errors[s.id] ? OS_ERROR[errors[s.id]!] : null;
    return (
      <div key={s.id}>
        <SetRow title={s.label} sub={s.sub}>
          <span className="row gap8">
            {recording === s.id ? (
              <input
                className="input recording"
                aria-label={`Press keys for ${name}`}
                placeholder="Press keys…"
                readOnly
                autoFocus
                onKeyDown={(e) => onRecordKey(s, e)}
                onBlur={() => setRecording(null)}
              />
            ) : (
              <button
                type="button"
                className="keys"
                aria-label={`Change ${name}`}
                ref={(el) => {
                  if (el) buttons.current.set(s.id, el);
                }}
                onClick={() => {
                  setProblem(null);
                  setRecording(s.id);
                }}
              >
                {combo ? <Keys keys={formatCombo(combo, mac)} /> : <span className="l13 dim">Off</span>}
              </button>
            )}
            {changed ? (
              <IconButton small icon="reset" label={`Reset ${name}`} onClick={() => reset(s)} />
            ) : (
              <span style={{ width: 28 }} />
            )}
          </span>
        </SetRow>
        {message && (
          <div className="ferr" style={{ marginTop: -10, paddingBottom: 10, textAlign: "right", paddingRight: 36 }}>
            {message}
          </div>
        )}
      </div>
    );
  };

  return (
    <>
      <div className="row" style={{ marginBottom: 8 }}>
        <h1 className="h24 grow">Shortcuts</h1>
        <Button
          small
          variant="ghost"
          onClick={() => {
            setProblem(null);
            void save({});
          }}
        >
          Reset all
        </Button>
      </div>
      <div className="sec-h" style={{ marginTop: 12 }}>
        <span className="l12 dim">Anywhere</span>
      </div>
      {SHORTCUTS.filter((s) => s.global).map(row)}
      <div className="sec-h">
        <span className="l12 dim">In Drakos</span>
      </div>
      {SHORTCUTS.filter((s) => !s.global).map(row)}
      {FIXED.map((f) => (
        <SetRow key={f.label} title={f.label}>
          <span className="row gap8">
            <Keys keys={f.keys.map((k) => (k === "Mod" ? (mac ? "⌘" : "Ctrl") : k))} />
            <span style={{ width: 28 }} />
          </span>
        </SetRow>
      ))}
    </>
  );
}
