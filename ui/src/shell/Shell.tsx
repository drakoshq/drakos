import { useEffect, useRef, useState, type ReactNode } from "react";
import { CommandPalette } from "../screens/CommandPalette";
import { useApp, useData } from "../app/AppContext";
import { useAppInfo, useBackend } from "../backend/context";
import { IconButton } from "../components/Button";
import { Kbd } from "../components/Kbd";
import { Avatar } from "../components/Avatar";
import { Icon, type IconName } from "../components/Icon";
import { Mark } from "../components/Mark";
import { labels } from "../lib/platform";
import { ariaCombo, bindings, comboFromEvent, formatCombo, matches } from "../app/shortcuts";
import { usePrefs } from "../prefs/AppearanceProvider";
import { toHash, type Route } from "../lib/routes";
import { WindowControls } from "./WindowControls";
import { barDrag } from "./barDrag";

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
  const { lock, navigate, requestAdd, searchPending, clearSearchPending } = useApp();
  const { prefs, store } = usePrefs();
  const b = bindings(prefs);
  const keys = useRef({ b, lastProject, lock, navigate, requestAdd });
  keys.current = { b, lastProject, lock, navigate, requestAdd };

  // Global Search was pressed while locked: open it now, once.
  useEffect(() => {
    if (!searchPending) return;
    clearSearchPending();
    setSearching(true);
  }, [searchPending, clearSearchPending]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (document.documentElement.dataset.recording) return;
      const k = keys.current;
      const t = e.target as HTMLElement | null;
      const typing = !!t && (t.tagName === "INPUT" || t.tagName === "TEXTAREA" || t.isContentEditable);
      const run = (f: () => void) => {
        e.preventDefault();
        f();
      };
      if (matches(e, k.b.search, mac)) return run(() => setSearching(true));
      if (matches(e, k.b.lock, mac)) return run(() => void k.lock());
      if (typing) return;
      if (matches(e, k.b.addSecrets, mac)) return run(() => k.requestAdd(k.lastProject));
      if (matches(e, k.b.settings, mac)) return run(() => k.navigate({ name: "settings", page: "general" }));
      const tab = { "Mod+1": "secrets", "Mod+2": "logins", "Mod+3": "activity" }[comboFromEvent(e, mac) ?? ""];
      if (tab === "secrets") return run(() => k.navigate({ name: "secrets", project: k.lastProject }));
      if (tab === "logins") return run(() => k.navigate({ name: "logins" }));
      if (tab === "activity") return run(() => k.navigate({ name: "activity", filter: "all" }));
    };
    window.addEventListener("keydown", onKey);
    const offSearch = store.onEvent("open-search", () => setSearching(true));
    return () => {
      window.removeEventListener("keydown", onKey);
      offSearch();
    };
  }, [mac, store]);
  return (
    <div className="app">
      <TopBar crumbs={crumbs} onSearch={() => setSearching(true)} />
      <Tabs active={tab} />
      <div className="body">
        <aside className="side" aria-label="Navigation">
          <div className="sidenav">{side}</div>
          <ProfileFooter />
        </aside>
        <main>{children}</main>
        {panel}
      </div>
      {searching && <CommandPalette path={lastProject} onClose={() => setSearching(false)} />}
    </div>
  );
}

/** Who's using the vault, at the bottom of the sidebar. Opens Settings → Profile. */
function ProfileFooter() {
  const backend = useBackend();
  // Wrapped, so "still loading" (null) and "no profile yet" ({ p: null }) differ.
  const got = useData(async () => ({ p: await backend.profile() }), []);
  if (!got) return <div className="mewrap" />;
  const { p } = got;
  return (
    <div className="mewrap">
      <a className="me" href={toHash({ name: "settings", page: "profile" })}>
        <Avatar profile={p} size={28} />
        {p ? (
          <span className="me-who">
            <span className="me-name" title={p.fullName}>
              {p.fullName}
            </span>
            <span className="me-user" title={`@${p.username}`}>
              @{p.username}
            </span>
          </span>
        ) : (
          <span className="me-name">Set up profile</span>
        )}
      </a>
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
  const search = bindings(usePrefs().prefs).search ?? "Mod+K";
  const mac = l.mod === "⌘";
  const lockLabel = `Lock now · auto-locks after ${minutes >= 60 ? `${minutes / 60} h` : `${minutes} min`}`;
  return (
    <header className="top" {...(l.trafficLights ? { style: { paddingLeft: 84 }, "data-tauri-drag-region": "deep" } : barDrag(backend.window))}>
      <WindowControls />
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
      <button type="button" className="search l13" onClick={onSearch} aria-label="Search" aria-keyshortcuts={ariaCombo(search, mac)}>
        <Icon name="search" size={14} />
        <span className="grow" style={{ textAlign: "left" }}>
          Search
        </span>
        <Kbd>{formatCombo(search, mac).join(" ")}</Kbd>
      </button>
      <IconButton bordered icon="lock" label={lockLabel} onClick={() => void lock()} />
    </header>
  );
}

const TAB_ROUTES: Record<Tab, Route> = {
  Secrets: { name: "secrets", project: ["acme", "api"] },
  Logins: { name: "logins" },
  Activity: { name: "activity", filter: "all" },
  Settings: { name: "settings", page: "general" },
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
  /** The expand toggle, at the end of the row: only for rows that have children. */
  chev?: { open: boolean; onToggle(): void };
  /** A row menu button, shown on hover or focus in place of the count. */
  actions?: ReactNode;
}

export function NavItem({ label, href, active, count, icon, sub, chev, actions }: NavItemProps) {
  return (
    <div className={`ni${active ? " on" : ""}${sub ? " sub" : ""}${actions ? " hasact" : ""}${chev ? " haschev" : ""}`}>
      <a className="nilink" href={href} aria-current={active ? "page" : undefined}>
        {icon && <Icon name={icon} size={14} />}
        <span className="nilabel" title={label}>
          {label}
        </span>
        {count !== undefined && <span className="n">{count}</span>}
      </a>
      {actions && <span className="niact">{actions}</span>}
      {chev && (
        <button type="button" className="chev" aria-label={`${chev.open ? "Collapse" : "Expand"} ${label}`} title={`${chev.open ? "Collapse" : "Expand"} ${label}`} aria-expanded={chev.open} onClick={chev.onToggle}>
          <Icon name={chev.open ? "down" : "right"} size={14} />
        </button>
      )}
    </div>
  );
}
