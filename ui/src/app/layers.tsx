// Esc closes only the top layer (palette > dialog > menu > panel), and focus
// returns to whatever was focused when that layer opened.
import { createContext, useContext, useEffect, useRef, type ReactNode } from "react";

interface Layer {
  id: number;
  onEscape: () => void;
  opener: Element | null;
}

interface LayerStack {
  push(layer: Layer): void;
  remove(id: number): void;
}

const LayerContext = createContext<LayerStack | null>(null);

export function LayerProvider({ children }: { children: ReactNode }) {
  const stack = useRef<Layer[]>([]);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      const top = stack.current[stack.current.length - 1];
      if (top) {
        e.preventDefault();
        e.stopPropagation();
        top.onEscape();
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, []);
  const api = useRef<LayerStack>({
    push: (layer) => {
      stack.current.push(layer);
    },
    remove: (id) => {
      const i = stack.current.findIndex((l) => l.id === id);
      if (i < 0) return;
      const [layer] = stack.current.splice(i, 1);
      const opener = layer?.opener;
      if (opener instanceof HTMLElement && opener.isConnected) opener.focus();
    },
  });
  return <LayerContext.Provider value={api.current}>{children}</LayerContext.Provider>;
}

let nextId = 1;

/** Register a layer while `active`. `onEscape` should close it. */
export function useLayer(onEscape: () => void, active: boolean) {
  const stack = useContext(LayerContext);
  const handler = useRef(onEscape);
  handler.current = onEscape;
  useEffect(() => {
    if (!active || !stack) return;
    const id = nextId++;
    stack.push({ id, onEscape: () => handler.current(), opener: document.activeElement });
    return () => stack.remove(id);
  }, [active, stack]);
}
