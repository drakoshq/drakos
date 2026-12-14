// Esc closes only the top layer (palette > dialog > menu > panel), and focus
// returns to whatever was focused when that layer opened.
import { createContext, useContext, useEffect, useRef, type ReactNode } from "react";

interface Layer {
  id: number;
  onEscape: () => void;
  opener: Element | null;
  /** False once the user moved focus out themselves (Tab out of a menu). */
  restore: boolean;
}

interface LayerStack {
  push(layer: Layer): void;
  remove(id: number): void;
  /** What opened a layer: the focused element, or the control last pressed (WebKit doesn't focus clicked buttons). */
  opener(): Element | null;
}

const LayerContext = createContext<LayerStack | null>(null);

export function LayerProvider({ children }: { children: ReactNode }) {
  const stack = useRef<Layer[]>([]);
  const pressed = useRef<Element | null>(null);
  useEffect(() => {
    const onPress = (e: PointerEvent) => {
      pressed.current = (e.target as Element | null)?.closest?.("button, [href], [tabindex]") ?? null;
    };
    window.addEventListener("pointerdown", onPress, true);
    return () => window.removeEventListener("pointerdown", onPress, true);
  }, []);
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
      if (layer?.restore && opener instanceof HTMLElement && opener.isConnected) opener.focus();
    },
    opener: () => {
      const active = document.activeElement;
      return active && active !== document.body ? active : pressed.current;
    },
  });
  return <LayerContext.Provider value={api.current}>{children}</LayerContext.Provider>;
}

let nextId = 1;

/** Register a layer while `active`. `onEscape` should close it. The result
 *  tells the layer not to move focus back to its opener when it closes. */
export function useLayer(onEscape: () => void, active: boolean): () => void {
  const stack = useContext(LayerContext);
  const handler = useRef(onEscape);
  handler.current = onEscape;
  const layer = useRef<Layer | null>(null);
  useEffect(() => {
    if (!active || !stack) return;
    const id = nextId++;
    layer.current = { id, onEscape: () => handler.current(), opener: stack.opener(), restore: true };
    stack.push(layer.current);
    return () => stack.remove(id);
  }, [active, stack]);
  return useRef(() => {
    if (layer.current) layer.current.restore = false;
  }).current;
}
