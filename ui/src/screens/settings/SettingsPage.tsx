import { useState } from "react";
import { useApp, useData } from "../../app/AppContext";
import { useToast } from "../../app/toast";
import { useAppInfo, useBackend } from "../../backend/context";
import type { Settings, SetupAgent } from "../../backend/types";
import { Button } from "../../components/Button";
import { Select } from "../../components/Controls";
import { Icon, type IconName } from "../../components/Icon";
import { Menu } from "../../components/Menu";
import { Toggle } from "../../components/Toggle";
import { labels } from "../../lib/platform";
import { programName } from "../../lib/setup";
import { toHash, type SettingsPage as Page } from "../../lib/routes";
import { formatAge, formatDay } from "../../lib/time";
import { NavItem, Shell, SideHeader } from "../../shell/Shell";
import { Appearance } from "./Appearance";
import { General } from "./General";
import { Profile } from "./Profile";
import { SetRow } from "./SetRow";
import { Shortcuts } from "./Shortcuts";

const PAGES: { page: Page; label: string; icon: IconName }[] = [
  { page: "profile", label: "Profile", icon: "user" },
  { page: "general", label: "General", icon: "settings" },
  { page: "security", label: "Security", icon: "lock" },
  { page: "agents", label: "Agents", icon: "bot" },
  { page: "appearance", label: "Appearance", icon: "monitor" },
  { page: "shortcuts", label: "Shortcuts", icon: "keyboard" },
];

export function SettingsPage({ page }: { page: Page }) {
  const side = (
    <>
      <SideHeader>Settings</SideHeader>
      {PAGES.map((p) => (
        <NavItem key={p.page} label={p.label} icon={p.icon} href={toHash({ name: "settings", page: p.page })} active={page === p.page} />
      ))}
    </>
  );
  const current = PAGES.find((p) => p.page === page)!;
  return (
    <Shell crumbs={["Personal", "Settings", current.label]} tab="Settings" side={side}>
      {page === "appearance" ? <Appearance /> : <div style={{ maxWidth: 720 }}>{body(page)}</div>}
    </Shell>
  );
}

function body(page: Page) {
  switch (page) {
    case "security":
      return <Security />;
    case "agents":
      return <Agents />;
    case "shortcuts":
      return <Shortcuts />;
    case "general":
      return <General />;
    case "profile":
      return <Profile />;
    default:
      return <h1 className="h24">{PAGES.find((p) => p.page === page)!.label}</h1>;
  }
}

function useSettings() {
  const backend = useBackend();
  const { invalidate } = useApp();
  const toast = useToast();
  const settings = useData(() => backend.settings(), []);
  // Controls show what was saved: on a refusal they re-read it, and say so.
  const set = async <K extends keyof Settings>(k: K, v: Settings[K]) => {
    try {
      await backend.updateSetting(k, v);
    } catch (e) {
      toast.error(e instanceof Error ? e.message : "Couldn't save");
    }
    invalidate();
  };
  return { settings, set };
}

const AUTO_LOCK: [number, string][] = [
  [1, "1 minute"],
  [5, "5 minutes"],
  [15, "15 minutes"],
  [30, "30 minutes"],
  [60, "1 hour"],
];
const CLIPBOARD: [number, string][] = [
  [10, "10 seconds"],
  [30, "30 seconds"],
  [60, "60 seconds"],
  [90, "90 seconds"],
];
const label = (opts: [number, string][], v: number) => opts.find(([n]) => n === v)?.[1] ?? `${v}`;
const value = (opts: [number, string][], l: string) => opts.find(([, s]) => s === l)?.[0] ?? opts[0]![0];

// Windows Hello / Touch ID rows return with release prep, when they work.
function Security() {
  const backend = useBackend();
  const { settings: s, set } = useSettings();
  const toast = useToast();
  const l = labels(useAppInfo().platform);
  if (!s) return null;
  return (
    <>
      <h1 className="h24" style={{ marginBottom: 8 }}>
        Security
      </h1>
      <SetRow title="Master password" sub={`Changed ${formatDay(s.passwordChangedAt)}`}>
        <Button onClick={() => toast("Not in this build")}>Change</Button>
      </SetRow>
      <SetRow title="Emergency Kit" sub="Needed to open the vault on a new device">
        <Button
          icon="download"
          onClick={async () => {
            try {
              if ((await backend.saveEmergencyKit()) === "saved") toast("Saved Emergency Kit");
            } catch (e) {
              toast.error(e instanceof Error ? e.message : "Couldn't save");
            }
          }}
        >
          Download
        </Button>
      </SetRow>
      <SetRow title="Auto-lock" sub="After inactivity">
        <Select
          label="Auto-lock"
          style={{ minWidth: 140 }}
          menuStyle={{ width: 200 }}
          value={label(AUTO_LOCK, s.autoLockMinutes)}
          options={AUTO_LOCK.map(([, t]) => t)}
          onChange={(t) => set("autoLockMinutes", value(AUTO_LOCK, t))}
        />
      </SetRow>
      <SetRow title={l.sleep}>
        <Toggle label={l.sleep} checked={s.lockOnSleep} onChange={(v) => set("lockOnSleep", v)} />
      </SetRow>
      <SetRow title="Clear clipboard" sub="After copying a value">
        <Select
          label="Clear clipboard"
          style={{ minWidth: 140 }}
          menuStyle={{ width: 200 }}
          value={label(CLIPBOARD, s.clipboardClearSeconds)}
          options={CLIPBOARD.map(([, t]) => t)}
          onChange={(t) => set("clipboardClearSeconds", value(CLIPBOARD, t))}
        />
      </SetRow>
    </>
  );
}

function SetupCommand() {
  const backend = useBackend();
  const toast = useToast();
  const [open, setOpen] = useState(false);
  const copy = async (agent: SetupAgent) => {
    try {
      // The backend gives the command; it's on the clipboard before we say so.
      await navigator.clipboard.writeText(await backend.copySetupCommand(agent));
      toast("Copied setup command");
    } catch {
      toast.error("Couldn't copy");
    }
  };
  return (
    <span style={{ position: "relative", display: "inline-flex", marginLeft: 4 }}>
      <Button small icon="copy" aria-haspopup="menu" aria-expanded={open} onClick={() => setOpen(!open)}>
        Copy setup command
      </Button>
      {open && (
        <Menu
          label="Setup command"
          onClose={() => setOpen(false)}
          style={{ width: 200 }}
          items={SETUP_AGENTS.map((a) => ({ label: a, icon: "bot" as const, onSelect: () => void copy(a) }))}
        />
      )}
    </span>
  );
}

const SETUP_AGENTS: SetupAgent[] = ["Claude Code", "Codex"];

function Agents() {
  const backend = useBackend();
  const { invalidate } = useApp();
  const toast = useToast();
  const { settings: s, set } = useSettings();
  const view = useData(() => backend.agents(), []);
  if (!s || !view) return null;
  const now = new Date();
  const agentNames = [...new Set([...SETUP_AGENTS, ...view.agents.map((a) => a.name)])];

  return (
    <>
      <h1 className="h24">Agents</h1>
      <div className="row gap8 l13 dim" style={{ marginTop: 4 }}>
        {view.mcpReady ? (
          <>
            <span className="dot" />
            MCP ready
          </>
        ) : (
          "MCP not available"
        )}
        <SetupCommand />
      </div>
      <div style={{ marginTop: 16, borderTop: "1px solid var(--line)" }}>
        <SetRow title="Default agent" sub="Runs actions you start from search">
          <Select
            label="Default agent"
            value={s.defaultAgent}
            style={{ minWidth: 180 }}
            display={
              <span className="row gap8">
                <Icon name="bot" size={14} />
                {s.defaultAgent}
              </span>
            }
            items={[
              { header: "Your agents" },
              ...agentNames.map((n) => ({ label: n, icon: "bot" as const, checked: n === s.defaultAgent, onSelect: () => set("defaultAgent", n) })),
              "sep",
              { header: "On this PC" },
              { label: "Local model", icon: "monitor", right: "Ollama not found", onSelect: () => toast("Install Ollama first") },
              "sep",
              { label: "Your API key", icon: "key", right: "Add", onSelect: () => toast("Not in this build") },
            ]}
          />
        </SetRow>
      </div>
      <div className="sec-h">
        <span className="l12 dim">Connected</span>
      </div>
      {view.agents.length === 0 && <div className="l13 dim" style={{ padding: "12px 0" }}>None yet</div>}
      {view.agents.map((a) => (
        <SetRow
          key={a.id}
          title={a.name}
          sub={`Active ${formatAge(a.activeAt, now, "long")} ago${a.program ? ` · ${programName(a.program)}` : ""}`}
          lead={
            <span className="tile" title={a.program ?? undefined}>
              <Icon name="bot" size={14} />
            </span>
          }
        >
          {null}
        </SetRow>
      ))}
      <div className="sec-h">
        <span className="l12 dim">Always allowed</span>
      </div>
      {view.alwaysAllowed.length === 0 && <div className="l13 dim" style={{ padding: "12px 0" }}>None yet</div>}
      {view.alwaysAllowed.map((r) => {
        const rule = `${r.site} → ${r.target}`;
        return (
          <SetRow key={r.id} title={rule} sub={`${r.agent} · ${programName(r.program)} · until ${formatDay(r.until)}`}>
            <Button
              small
              variant="ghost"
              aria-label={`Remove ${rule}`}
              onClick={async () => {
                try {
                  await backend.removeAlwaysAllowed(r.id);
                } catch (e) {
                  toast.error(e instanceof Error ? e.message : "Couldn't remove");
                }
                invalidate();
              }}
            >
              Remove
            </Button>
          </SetRow>
        );
      })}
      <div className="sec-h">
        <span className="l12 dim">Commands</span>
      </div>
      <SetRow title="Run commands with secrets" sub="Each run needs approval. Not available yet">
        <Toggle label="Run commands with secrets" checked={s.runCommands} onChange={(v) => set("runCommands", v)} />
      </SetRow>
    </>
  );
}
