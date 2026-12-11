import { useApp, useData } from "../../app/AppContext";
import { useToast } from "../../app/toast";
import { useAppInfo, useBackend } from "../../backend/context";
import type { Settings } from "../../backend/types";
import { Button, IconButton } from "../../components/Button";
import { Select } from "../../components/Controls";
import { Icon, type IconName } from "../../components/Icon";
import { Toggle } from "../../components/Toggle";
import { labels } from "../../lib/platform";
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
  const settings = useData(() => backend.settings(), []);
  const set = async <K extends keyof Settings>(k: K, v: Settings[K]) => {
    await backend.updateSetting(k, v);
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
              toast(e instanceof Error ? e.message : "Couldn't save");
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

function Agents() {
  const backend = useBackend();
  const { invalidate } = useApp();
  const toast = useToast();
  const { settings: s, set } = useSettings();
  const view = useData(() => backend.agents(), []);
  if (!s || !view) return null;
  const now = new Date();
  const agentNames = view.agents.map((a) => a.name);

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
          "MCP not available yet"
        )}
        <Button
          small
          icon="copy"
          style={{ marginLeft: 4 }}
          onClick={async () => {
            try {
              // The backend gives the command; it's on the clipboard before we say so.
              await navigator.clipboard.writeText(await backend.copySetupCommand());
              toast("Copied setup command");
            } catch {
              toast("Couldn't copy");
            }
          }}
        >
          Copy setup command
        </Button>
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
        <Button small icon="plus" onClick={() => toast("Not in this build")}>
          Connect agent
        </Button>
      </div>
      {view.agents.map((a) => (
        <SetRow
          key={a.id}
          title={a.name}
          sub={`Active ${formatAge(a.activeAt, now, "long")} ago`}
          lead={
            <span className="tile">
              <Icon name="bot" size={14} />
            </span>
          }
        >
          <Select label={`${a.name} permissions`} value="Ask every time" options={["Ask every time"]} style={{ minWidth: 140 }} menuStyle={{ width: 200 }} />
          <IconButton small icon="more" label={`${a.name} options`} onClick={() => toast("Not in this build")} />
        </SetRow>
      ))}
      <div className="sec-h">
        <span className="l12 dim">Always allowed</span>
      </div>
      {view.alwaysAllowed.map((r) => {
        const rule = `${r.site} → ${r.target}`;
        return (
          <SetRow key={r.id} title={rule} sub={`${r.agent} · since ${formatDay(r.since)}`}>
            <Button
              small
              variant="ghost"
              aria-label={`Remove ${rule}`}
              onClick={async () => {
                await backend.removeAlwaysAllowed(r.id);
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
      <SetRow title="Run commands with secrets" sub="Each run needs approval">
        <Toggle label="Run commands with secrets" checked={s.runCommands} onChange={(v) => set("runCommands", v)} />
      </SetRow>
    </>
  );
}
