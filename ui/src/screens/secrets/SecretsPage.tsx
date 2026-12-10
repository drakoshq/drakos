import { useEffect, useState } from "react";
import { useApp, useData } from "../../app/AppContext";
import { useToast } from "../../app/toast";
import { useBackend } from "../../backend/context";
import { ENVS, type EnvName, type ProjectNode, type SecretRow, type SecretsView } from "../../backend/types";
import { Button, IconButton } from "../../components/Button";
import { Dots, Seg, Who } from "../../components/Controls";
import { Icon } from "../../components/Icon";
import { Menu } from "../../components/Menu";
import { toHash } from "../../lib/routes";
import { formatAge } from "../../lib/time";
import { NavItem, Shell, SideHeader, useLastProject } from "../../shell/Shell";
import { AddSecretsDialog, type AddMode } from "./AddSecretsDialog";
import { SecretPanel } from "./SecretPanel";

export function SecretsPage({ project }: { project: string[] }) {
  const backend = useBackend();
  const { remember } = useLastProject();
  const { pendingSecret, clearPendingSecret, pendingAdd, clearPendingAdd } = useApp();
  const [env, setEnv] = useState<EnvName>("Production");
  const [selected, setSelected] = useState<string | null>(null);
  const [adding, setAdding] = useState<{ mode: AddMode; env: EnvName; name?: string } | null>(null);
  const key = project.join("/");
  const view = useData(() => backend.secrets(project, env), [key, env]);

  useEffect(() => {
    remember(project);
    setSelected(null);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key]);

  useEffect(() => {
    if (pendingSecret && pendingSecret.path.join("/") === key) {
      setSelected(pendingSecret.name);
      clearPendingSecret();
    }
  }, [pendingSecret, key, clearPendingSecret]);

  useEffect(() => {
    if (pendingAdd && pendingAdd.join("/") === key) {
      setAdding({ mode: "one", env });
      clearPendingAdd();
    }
  }, [pendingAdd, key, env, clearPendingAdd]);

  const title = project[project.length - 1]!;
  const empty = view && view.own.length === 0 && view.inherited.secrets.length === 0;
  const open = (mode: AddMode, e: EnvName = env, name?: string) => setAdding({ mode, env: e, name });

  return (
    <Shell
      crumbs={["Personal", ...project]}
      tab="Secrets"
      side={<ProjectsSide active={key} />}
      panel={
        selected && (
          <SecretPanel
            project={project}
            name={selected}
            onClose={() => setSelected(null)}
            onSet={(e) => open("one", e, selected)}
          />
        )
      }
    >
      {view &&
        (empty ? (
          <EmptyProject title={title} onAdd={open} />
        ) : (
          <>
            <div className="phead">
              <div className="grow" style={{ minWidth: 0 }}>
                <h1 className="h24">{title}</h1>
                <div className="l13 dim">{project.join(" / ")}</div>
              </div>
              <Seg<EnvName>
                label="Environment"
                options={ENVS}
                value={env}
                onChange={setEnv}
                extra={Object.fromEntries(ENVS.map((e) => [e, view.missing[e] > 0 && <span className="miss" title={`${view.missing[e]} not set`}>{view.missing[e]}</span>]))}
              />
              <AddButton onPick={(m) => open(m)} />
            </div>
            <SecretsTable view={view} env={env} project={project} selected={selected} onOpen={setSelected} />
          </>
        ))}
      {adding && (
        <AddSecretsDialog
          project={project}
          initialEnv={adding.env}
          initialMode={adding.mode}
          initialName={adding.name}
          onClose={() => setAdding(null)}
        />
      )}
    </Shell>
  );
}

function AddButton({ onPick }: { onPick(mode: AddMode): void }) {
  const [open, setOpen] = useState(false);
  return (
    <span style={{ position: "relative" }}>
      <Button variant="primary" icon="plus" trailing="down" aria-haspopup="menu" aria-expanded={open} onClick={() => setOpen(!open)}>
        Add
      </Button>
      {open && (
        <Menu
          label="Add"
          style={{ width: 200 }}
          onClose={() => setOpen(false)}
          items={[
            { label: "One secret", icon: "key", onSelect: () => onPick("one") },
            { label: "Paste .env", icon: "file", onSelect: () => onPick("paste") },
          ]}
        />
      )}
    </span>
  );
}

function ProjectsSide({ active }: { active: string }) {
  const backend = useBackend();
  const toast = useToast();
  const ws = useData(() => backend.workspace(), []);
  const [open, setOpen] = useState<Record<string, boolean>>({ acme: true });
  const rows: React.ReactNode[] = [];
  const walk = (nodes: ProjectNode[], parent: string[]) => {
    for (const n of nodes) {
      const path = [...parent, n.name];
      const id = path.join("/");
      const isOpen = !!open[id];
      const top = parent.length === 0;
      rows.push(
        <NavItem
          key={id}
          label={n.name}
          href={toHash({ name: "secrets", project: path })}
          active={id === active}
          count={n.count}
          icon={top ? "folder" : undefined}
          sub={!top}
          chev={top ? (n.children.length ? { open: isOpen, onToggle: () => setOpen({ ...open, [id]: !isOpen }) } : null) : undefined}
        />,
      );
      if (n.children.length && isOpen) walk(n.children, path);
    }
  };
  if (ws) walk(ws.projects, []);
  return (
    <>
      <SideHeader action={<IconButton small icon="plus" label="New project" onClick={() => toast("Not in this build")} />}>Projects</SideHeader>
      {rows}
    </>
  );
}

function SecretsTable({ view, env, project, selected, onOpen }: { view: SecretsView; env: EnvName; project: string[]; selected: string | null; onOpen(name: string): void }) {
  const showValue = !selected;
  const cols = showValue ? 5 : 4;
  return (
    <table className="t fixed">
      <thead>
        <tr>
          <th style={{ width: "34%" }}>Name</th>
          {showValue && <th>Value</th>}
          <th style={{ width: 84 }}>
            <span className="dots h" aria-label="Development, Staging, Production">
              <i>D</i>
              <i>S</i>
              <i>P</i>
            </span>
          </th>
          <th>Updated</th>
          <th style={{ width: 72 }}>
            <span className="sr">Actions</span>
          </th>
        </tr>
      </thead>
      <tbody>
        {view.own.map((s) => (
          <Row key={s.name} s={s} env={env} project={project} showValue={showValue} selected={s.name === selected} onOpen={onOpen} />
        ))}
        {view.inherited.secrets.length > 0 && (
          <>
            <tr className="div">
              <td colSpan={cols}>
                <span className="row gap6">
                  <Icon name="inherit" size={14} />
                  Inherited from {view.inherited.from}
                </span>
              </td>
            </tr>
            {view.inherited.secrets.map((s) => (
              <Row key={`i-${s.name}`} s={s} env={env} project={project.slice(0, -1)} showValue={showValue} selected={false} inherited onOpen={onOpen} />
            ))}
          </>
        )}
      </tbody>
    </table>
  );
}

function Row({ s, env, project, showValue, selected, inherited, onOpen }: { s: SecretRow; env: EnvName; project: string[]; showValue: boolean; selected: boolean; inherited?: boolean; onOpen(name: string): void }) {
  const backend = useBackend();
  const toast = useToast();
  const [more, setMore] = useState(false);
  const copy = async () => {
    const { clearsInSeconds } = await backend.copySecret(project, s.name, env);
    toast(`Copied ${s.name}`, `· clears in ${clearsInSeconds}s`);
  };
  return (
    <tr
      className={`${selected ? "sel" : ""}${inherited ? " inh" : ""} click`}
      tabIndex={0}
      aria-selected={selected}
      onClick={() => onOpen(s.name)}
      onKeyDown={(e) => {
        if (e.key === "Enter" && e.target === e.currentTarget) onOpen(s.name);
      }}
    >
      <td className="name" title={s.name}>
        {s.name}
      </td>
      {showValue && <td className="mask">{s.set[env] ? "••••••••••••" : <span className="bad l13" style={{ letterSpacing: 0 }}>Not set</span>}</td>}
      <td>
        <Dots set={s.set} />
      </td>
      <td>
        <Who by={s.by} when={formatAge(s.updatedAt, new Date(), "short")} />
      </td>
      <td onClick={(e) => e.stopPropagation()}>
        <div className="acts" style={{ position: "relative" }}>
          <IconButton small icon="copy" label="Copy value" onClick={copy} disabled={!s.set[env]} />
          <IconButton small icon="more" label="More" onClick={() => setMore(!more)} />
          {more && (
            <Menu
              label={`${s.name} actions`}
              style={{ width: 200, top: 32 }}
              onClose={() => setMore(false)}
              items={[{ label: "Open details", icon: "openext", onSelect: () => onOpen(s.name) }]}
            />
          )}
        </div>
      </td>
    </tr>
  );
}

function EmptyProject({ title, onAdd }: { title: string; onAdd(mode: AddMode): void }) {
  return (
    <>
      <div className="phead">
        <div className="grow">
          <h1 className="h24">{title}</h1>
          <div className="l13 dim">No secrets</div>
        </div>
      </div>
      <div className="empty">
        <div className="ico">
          <Icon name="key" size={20} />
        </div>
        <div className="h16">No secrets yet</div>
        <div className="l14 muted" style={{ margin: "6px 0 20px" }}>
          Paste a .env file or add them one by one.
        </div>
        <div className="row gap8" style={{ justifyContent: "center" }}>
          <Button icon="file" onClick={() => onAdd("paste")}>
            Paste .env
          </Button>
          <Button variant="primary" icon="plus" onClick={() => onAdd("one")}>
            Add secret
          </Button>
        </div>
      </div>
    </>
  );
}
