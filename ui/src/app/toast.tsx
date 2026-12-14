import { createContext, useCallback, useContext, useEffect, useMemo, useState, type ReactNode } from "react";
import { Icon } from "../components/Icon";

/** A confirmation (`toast("Copied")`) or an error (`toast.error("Couldn't copy")`). */
type Show = ((text: string, detail?: string) => void) & { error(text: string, detail?: string): void };
type Toast = { text: string; detail?: string; error: boolean; n: number };

const ToastContext = createContext<Show>(Object.assign(() => {}, { error: () => {} }));

const SHOW_MS = 4000;

export function ToastProvider({ children }: { children: ReactNode }) {
  const [toast, setToast] = useState<Toast | null>(null);
  const push = useCallback((text: string, detail: string | undefined, error: boolean) => {
    setToast((t) => ({ text, detail, error, n: (t?.n ?? 0) + 1 }));
  }, []);
  const show = useMemo<Show>(
    () => Object.assign((text: string, detail?: string) => push(text, detail, false), { error: (text: string, detail?: string) => push(text, detail, true) }),
    [push],
  );
  // Each toast clears only itself: an older toast's timer can't take down a
  // newer one that replaced it.
  useEffect(() => {
    if (!toast) return;
    const n = toast.n;
    const timer = window.setTimeout(() => setToast((t) => (t?.n === n ? null : t)), SHOW_MS);
    return () => window.clearTimeout(timer);
  }, [toast]);
  const body = (t: Toast) => (
    <div className={`toast${t.error ? " err" : ""}`} key={t.n}>
      <Icon name={t.error ? "alert" : "check"} size={14} />
      {t.text}
      {t.detail && <span className="x">{t.detail}</span>}
    </div>
  );
  return (
    <ToastContext.Provider value={show}>
      {children}
      {/* Both live regions stay mounted so screen readers hear what's put in
          them: confirmations politely, errors at once. */}
      <div role="status" aria-live="polite" aria-atomic="true">
        {toast && !toast.error && body(toast)}
      </div>
      <div role="alert" aria-atomic="true">
        {toast?.error && body(toast)}
      </div>
    </ToastContext.Provider>
  );
}

export const useToast = () => useContext(ToastContext);
