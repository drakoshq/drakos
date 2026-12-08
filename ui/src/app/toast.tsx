import { createContext, useCallback, useContext, useEffect, useRef, useState, type ReactNode } from "react";
import { Icon } from "../components/Icon";

type Show = (text: string, detail?: string) => void;
const ToastContext = createContext<Show>(() => {});

export function ToastProvider({ children }: { children: ReactNode }) {
  const [toast, setToast] = useState<{ text: string; detail?: string; n: number } | null>(null);
  const timer = useRef<number | undefined>(undefined);
  const show = useCallback<Show>((text, detail) => {
    setToast((t) => ({ text, detail, n: (t?.n ?? 0) + 1 }));
  }, []);
  useEffect(() => {
    if (!toast) return;
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => setToast(null), 4000);
    return () => window.clearTimeout(timer.current);
  }, [toast]);
  return (
    <ToastContext.Provider value={show}>
      {children}
      {toast && (
        <div className="toast" role="status" key={toast.n}>
          <Icon name="check" size={14} />
          {toast.text}
          {toast.detail && <span className="x">{toast.detail}</span>}
        </div>
      )}
    </ToastContext.Provider>
  );
}

export const useToast = () => useContext(ToastContext);
