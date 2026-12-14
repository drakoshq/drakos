import { useState, type CSSProperties, type ReactNode } from "react";
import type { Actor, EnvName, EnvSet } from "../backend/types";
import { ENVS } from "../backend/types";
import { Icon, type IconName } from "./Icon";
import { Menu, type MenuItem } from "./Menu";

/** Segmented control. */
export function Seg<T extends string>({ options, value, onChange, label, extra }: { options: T[]; value: T; onChange(v: T): void; label: string; extra?: Partial<Record<T, ReactNode>> }) {
  return (
    <span className="seg" role="group" aria-label={label}>
      {options.map((o) => (
        <button key={o} type="button" className={o === value ? "on" : ""} aria-pressed={o === value} onClick={() => onChange(o)}>
          {o}
          {extra?.[o]}
        </button>
      ))}
    </span>
  );
}

/** A select-looking button that opens a menu of options. */
export function Select<T extends string>({
  value,
  options,
  onChange,
  label,
  icon,
  display,
  style,
  menuStyle,
  items,
  grow,
}: {
  value: T;
  options?: T[];
  onChange?(v: T): void;
  label: string;
  icon?: IconName;
  display?: ReactNode;
  style?: CSSProperties;
  menuStyle?: CSSProperties;
  /** Custom menu items instead of plain options. */
  items?: MenuItem[];
  grow?: boolean;
}) {
  const [open, setOpen] = useState(false);
  const menuItems: MenuItem[] = items ?? (options ?? []).map((o) => ({ label: o, checked: o === value, onSelect: () => onChange?.(o) }));
  return (
    <span style={{ position: "relative", display: "inline-flex", flex: grow ? 1 : undefined }}>
      <button type="button" className="select" title={label} aria-haspopup="menu" aria-expanded={open} style={{ ...style, flex: grow ? 1 : undefined }} onClick={() => setOpen(!open)}>
        {icon && <Icon name={icon} size={14} />}
        <span className="v">{display ?? value}</span>
        <Icon name="down" size={14} />
      </button>
      {open && <Menu label={label} items={menuItems} onClose={() => setOpen(false)} style={menuStyle} />}
    </span>
  );
}

/** Development · Staging · Production coverage dots. */
export function Dots({ set }: { set: EnvSet }) {
  const title = ENVS.map((e) => `${e} ${set[e] ? "set" : "not set"}`).join(", ");
  return (
    <span className="dots" title={title} aria-label={title} role="img">
      {ENVS.map((e: EnvName) => (
        <i key={e}>
          <span className={`dot${set[e] ? "" : " no"}`} />
        </i>
      ))}
    </span>
  );
}

const WHO_ICON: Record<Actor, IconName> = { Claude: "bot", Codex: "bot", You: "user", Extension: "ext", Agent: "bot" };

/** `name`: shown instead of "Agent" for agents other than Claude and Codex. */
export function Who({ by, when, name }: { by: Actor; when?: string; name?: string }) {
  return (
    <span className="who">
      <Icon name={WHO_ICON[by]} size={14} />
      {by === "Agent" && name ? name : by}
      {when && (
        <>
          <span className="faint">·</span>
          {when}
        </>
      )}
    </span>
  );
}

export const actorIcon = (a: Actor) => WHO_ICON[a];
