import { createContext, useCallback, useContext, useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { BUILTIN_THEMES, customTheme, themeVars, type Scheme, type ThemeDef } from "../theme/palette";
import type { PrefsStore } from "./store";
import type { Prefs, PrefsView, TextSize } from "./types";

/** A patch, or one built from the preferences it applies to: a change that
 *  depends on a list (add a theme) must be rebuilt on what was really saved. */
export type PrefsChange = Partial<Prefs> | ((prefs: Prefs) => Partial<Prefs>);

const applyChange = (prefs: Prefs, change: PrefsChange): Prefs => ({
  ...prefs,
  ...(typeof change === "function" ? change(prefs) : change),
});

interface PrefsCtx {
  prefs: Prefs;
  errors: PrefsView["shortcutErrors"];
  /** Merge and save. Resolves once saved; throws if the app refused. */
  update(change: PrefsChange): Promise<void>;
  store: PrefsStore;
  /** Built-in themes, then the user's own. */
  themes: ThemeDef[];
  scheme: Scheme;
}

const Ctx = createContext<PrefsCtx | null>(null);

export function usePrefs(): PrefsCtx {
  const c = useContext(Ctx);
  if (!c) throw new Error("AppearanceProvider missing");
  return c;
}

const ZOOM: Record<TextSize, string> = { small: "0.9", default: "1", large: "1.12" };
const DARK_QUERY = "(prefers-color-scheme: dark)";

function useOsScheme(): Scheme {
  const [dark, setDark] = useState(() => matchMedia(DARK_QUERY).matches);
  useEffect(() => {
    const mql = matchMedia(DARK_QUERY);
    const on = () => setDark(mql.matches);
    mql.addEventListener("change", on);
    return () => mql.removeEventListener("change", on);
  }, []);
  return dark ? "dark" : "light";
}

export function allThemes(prefs: Prefs): ThemeDef[] {
  return [...BUILTIN_THEMES, ...prefs.customThemes.map((c) => customTheme(c.id, c.name, c.accent, c.tint))];
}

/** Applies colours, scheme and text size to <html>, and shares preferences with the UI. */
export function AppearanceProvider({ store, initial, children }: { store: PrefsStore; initial: PrefsView; children: ReactNode }) {
  const [view, setView] = useState(initial);
  const os = useOsScheme();
  const prefs = view.prefs;
  const scheme: Scheme = prefs.scheme === "system" ? os : prefs.scheme;
  const themes = useMemo(() => allThemes(prefs), [prefs]);
  const theme = themes.find((t) => t.id === prefs.theme) ?? BUILTIN_THEMES[0]!;

  useLayoutEffect(() => {
    const root = document.documentElement;
    for (const [k, v] of Object.entries(themeVars(theme, scheme, prefs.contrast))) root.style.setProperty(`--${k}`, v);
    root.style.colorScheme = scheme;
    root.dataset.scheme = scheme;
    root.style.setProperty("zoom", ZOOM[prefs.textSize]);
    root.style.setProperty("--zoom", ZOOM[prefs.textSize]);
  }, [theme, scheme, prefs.contrast, prefs.textSize]);

  const reported = useRef(false);
  useEffect(() => {
    if (reported.current) return;
    reported.current = true;
    // Colours are already applied (layout effect). No animation frame: WebKit pauses
    // them for hidden windows, and the window is hidden until this call.
    void store.uiReady().catch(() => {});
  }, [store]);

  // Saves run one at a time, each built on what the store last confirmed. The
  // screen shows that plus every change still in flight, so a failed save drops
  // only its own change and never restores another unsaved one.
  const confirmed = useRef(initial);
  const inFlight = useRef<{ change: PrefsChange }[]>([]);
  const queue = useRef<Promise<unknown>>(Promise.resolve());
  const update = useCallback(
    (change: PrefsChange) => {
      const show = () =>
        setView({ ...confirmed.current, prefs: inFlight.current.reduce((p, e) => applyChange(p, e.change), confirmed.current.prefs) });
      const entry = { change };
      inFlight.current.push(entry);
      show();
      const run = queue.current.then(async () => {
        try {
          confirmed.current = await store.set(applyChange(confirmed.current.prefs, change));
        } finally {
          inFlight.current.splice(inFlight.current.indexOf(entry), 1);
          show();
        }
      });
      queue.current = run.catch(() => {});
      return run;
    },
    [store],
  );

  const value = useMemo<PrefsCtx>(
    () => ({ prefs, errors: view.shortcutErrors, update, store, themes, scheme }),
    [prefs, view.shortcutErrors, update, store, themes, scheme],
  );
  return <Ctx.Provider value={value}>{children}</Ctx.Provider>;
}
