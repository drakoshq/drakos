import { useEffect, useRef, type CSSProperties, type ReactNode } from "react";
import { useLayer } from "../app/layers";
import { Icon, type IconName } from "./Icon";

export type MenuItem =
  | { label: string; icon?: IconName; right?: ReactNode; checked?: boolean; onSelect(): void }
  | { header: string }
  | "sep";

interface MenuProps {
  items: MenuItem[];
  onClose(): void;
  label: string;
  style?: CSSProperties;
}

/** Plain actions and single-choice options alike. */
const ITEMS = "[role=menuitem], [role=menuitemradio]";

/** A dropdown placed under its (position: relative) parent. ↑/↓ move, Enter
 *  picks, Esc closes, Tab and Shift+Tab close it and move on from its opener. */
export function Menu({ items, onClose, label, style }: MenuProps) {
  const ref = useRef<HTMLDivElement>(null);
  const close = useRef(onClose);
  close.current = onClose;
  const keepFocus = useLayer(onClose, true);

  useEffect(() => {
    const first = ref.current?.querySelector<HTMLElement>(ITEMS);
    first?.focus();
    const onDown = (e: MouseEvent) => {
      if (ref.current && !ref.current.contains(e.target as Node)) close.current();
    };
    // Defer so the click that opened the menu doesn't close it.
    const t = window.setTimeout(() => document.addEventListener("mousedown", onDown), 0);
    return () => {
      window.clearTimeout(t);
      document.removeEventListener("mousedown", onDown);
    };
  }, []);

  function onKey(e: React.KeyboardEvent) {
    if (e.key === "Tab") {
      // The items are out of the tab order, so the browser moves focus to the
      // control after (or before) the menu. Close once it has, and leave it there.
      keepFocus();
      window.setTimeout(() => close.current(), 0);
      return;
    }
    if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
    e.preventDefault();
    const all = [...(ref.current?.querySelectorAll<HTMLElement>(ITEMS) ?? [])];
    const i = all.indexOf(document.activeElement as HTMLElement);
    const next = all[(i + (e.key === "ArrowDown" ? 1 : all.length - 1)) % all.length];
    next?.focus();
  }

  return (
    <div className="menu" role="menu" aria-label={label} ref={ref} onKeyDown={onKey} style={style}>
      {items.map((item, i) => {
        if (item === "sep") return <div key={i} className="sep" role="separator" />;
        if ("header" in item)
          return (
            <div key={i} className="mh">
              {item.header}
            </div>
          );
        // An option with a checked state (a Select's choices) says whether it's the one chosen.
        const choice = item.checked !== undefined;
        return (
          <button
            key={i}
            type="button"
            role={choice ? "menuitemradio" : "menuitem"}
            aria-checked={choice ? item.checked : undefined}
            tabIndex={-1}
            className="mi"
            onClick={() => {
              item.onSelect();
              onClose();
            }}
          >
            {item.icon && <Icon name={item.icon} size={14} />}
            {item.label}
            {(item.right || item.checked) && <span className="r">{item.checked ? <Icon name="check" size={14} /> : item.right}</span>}
          </button>
        );
      })}
    </div>
  );
}
