import { useEffect, useState, type ReactNode } from "react";
import { CommandPalette } from "../screens/CommandPalette";
import { useApp, useData } from "../app/AppContext";
import { useAppInfo, useBackend } from "../backend/context";
import { IconButton } from "../components/Button";
import { Kbd } from "../components/Kbd";
import { Icon, type IconName } from "../components/Icon";
import { Mark } from "../components/Mark";
import { labels } from "../lib/platform";
import { toHash, type Route } from "../lib/routes";

export type Tab = "Secrets" | "Logins" | "Activity" | "Settings";

interface ShellProps {
  crumbs: string[];
  tab: Tab;
  side: ReactNode;
  children: ReactNode;
  panel?: ReactNode;
}

export function Shell({ crumbs, tab, side, children, panel }: ShellProps) {
  const [searching, setSearching] = useState(false);
  const mac = labels(useAppInfo().platform).mod === "⌘";
  const { lastProject } = useLastProject();
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key.toLowerCase() === "k" && (mac ? e.metaKey : e.ctrlKey) && !e.altKey && !e.shiftKey) {
        e.preventDefault();
        setSearching(true);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [mac]);
  return (
    <div className="app">
      <TopBar crumbs={crumbs} onSearch={() => setSearching(true)} />
      <Tabs active={tab} />
      <div className="body">
        <aside className="side" aria-label="Navigation">
          {side}
        </aside>
        <main>{children}</main>
        {panel}
      </div>
      {searching && <CommandPalette path={lastProject} onClose={() => setSearching(false)} />}
    </div>
  );
}

function TopBar({ crumbs, onSearch }: { crumbs: string[]; onSearch?: () => void }) {
  const { lock } = useApp();
  const info = useAppInfo();
  const backend = useBackend();
  const settings = useData(() => backend.settings(), []);
  const l = labels(info.platform);
  const minutes = settings?.autoLockMinutes ?? 5;
  const lockLabel = `Lock now · auto-locks after ${minutes >= 60 ? `${minutes / 60} h` : `${minutes} min`}`;
  return (
    <header className="top" style={l.trafficLights ? { paddingLeft: 84 } : undefined} data-tauri-drag-region={l.trafficLights || undefined}>
      <span className="mark">
        <Mark />
      </span>
      <span className="crumbs l14">
        {crumbs.map((c, i) => (
          <span key={i} className="row gap8">
            {i > 0 && <span className="sep">/</span>}
            {i === crumbs.length - 1 ? <b>{c}</b> : c}
          </span>
        ))}
        <span className="faint">
          <Icon name="updown" size={14} />
        </span>
      </span>
      <span className="grow" />
      <button type="button" className="search l13" onClick={onSearch} aria-label="Search" aria-keyshortcuts={l.mod === "⌘" ? "Meta+K" : "Control+K"}>
        <Icon name="search" size={14} />
        <span className="grow" style={{ textAlign: "left" }}>
          Search
        </span>
        <Kbd>{`${l.mod} K`}</Kbd>
      </button>
      <IconButton bordered icon="lock" label={lockLabel} onClick={() => void lock()} />
    </header>
  );
}

const TAB_ROUTES: Record<Tab, Route> = {
  Secrets: { name: "secrets", project: ["acme", "api"] },
  Logins: { name: "logins" },
  Activity: { name: "activity", filter: "all" },
  Settings: { name: "settings", page: "security" },
};

function Tabs({ active }: { active: Tab }) {
  const backend = useBackend();
  const { lastProject } = useLastProject();
  const tasks = useData(() => backend.tasks(), []);
  const waiting = tasks?.counts["needs-you"] ?? 0;
  return (
    <nav className="tabs" role="tablist" aria-label="Sections">
      {(Object.keys(TAB_ROUTES) as Tab[]).map((t) => {
        const route = t === "Secrets" ? { name: "secrets" as const, project: lastProject } : TAB_ROUTES[t];
        return (
          <a key={t} role="tab" aria-selected={t === active} className={`tab${t === active ? " on" : ""}`} href={toHash(route)}>
            {t}
            {t === "Activity" && waiting > 0 && <span className="count">{waiting}</span>}
          </a>
        );
      })}
    </nav>
  );
}

// Step 0 always opens acme / api; step 1 remembers the last project.
let rememberedProject = ["acme", "api"];
export function useLastProject() {
  return {
    lastProject: rememberedProject,
    remember(p: string[]) {
      rememberedProject = p;
    },
  };
}

export function SideHeader({ children, action }: { children: string; action?: ReactNode }) {
  return (
    <div className="sh l12">
      {children}
      {action}
    </div>
  );
}

interface NavItemProps {
  label: string;
  href: string;
  active?: boolean;
  count?: number | string;
  icon?: IconName;
  sub?: boolean;
  /** undefined: no chevron column; null: empty column; otherwise the expand toggle. */
  chev?: { open: boolean; onToggle(): void } | null;
}

export function NavItem({ label, href, active, count, icon, sub, chev }: NavItemProps) {
  return (
    <div className={`ni${active ? " on" : ""}${sub ? " sub" : ""}`}>
      {chev !== undefined &&
        (chev ? (
          <button type="button" className="chev" aria-label={`${chev.open ? "Collapse" : "Expand"} ${label}`} title={`${chev.open ? "Collapse" : "Expand"} ${label}`} aria-expanded={chev.open} onClick={chev.onToggle}>
            <Icon name={chev.open ? "down" : "right"} size={14} />
          </button>
        ) : (
          <span className="chev" />
        ))}
      <a className="nilink" href={href} aria-current={active ? "page" : undefined}>
        {icon && <Icon name={icon} size={14} />}
        <span className="nilabel" title={label}>
          {label}
        </span>
        {count !== undefined && <span className="n">{count}</span>}
      </a>
    </div>
  );
}
