import { useRef, type KeyboardEvent } from "react";

const STEP: Record<string, number> = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 };

/**
 * Props for a group of custom radio buttons: one tab stop, arrow keys move
 * and select, as the ARIA radio group pattern expects.
 */
export function useRadioGroup<T extends string>(values: T[], value: T, onChange: (v: T) => void) {
  const refs = useRef(new Map<T, HTMLButtonElement>());
  const active = values.includes(value) ? value : values[0];
  return (v: T) => ({
    type: "button" as const,
    role: "radio",
    "aria-checked": v === value,
    tabIndex: v === active ? 0 : -1,
    ref: (el: HTMLButtonElement | null) => {
      if (el) refs.current.set(v, el);
      else refs.current.delete(v);
    },
    onClick: () => onChange(v),
    onKeyDown: (e: KeyboardEvent) => {
      const d = STEP[e.key];
      if (!d) return;
      e.preventDefault();
      const next = values[(values.indexOf(v) + d + values.length) % values.length]!;
      onChange(next);
      refs.current.get(next)?.focus();
    },
  });
}
