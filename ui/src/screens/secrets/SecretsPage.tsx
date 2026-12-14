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
import { ConfirmDialog, NameDialog } from "./ProjectDialog";
import { SecretPanel } from "./SecretPanel";

/** Every project path in the tree, parents before children. */
function paths(nodes: ProjectNode[], parent: string[] = []): string[][] {
  return nodes.flatMap((n) => [[...parent, n.name], ...paths(n.children, [...parent, n.name])]);
}

export function SecretsPage({ project }: { project: string[] }) {
  const backend = useBackend();
  const { remember } = useLastProject();
  const { pendingSecret, clearPendingSecret, pendingAdd, clearPendingAdd, navigate } = useApp();
  const [env, setEnv] = useState<EnvName>("Production");
  const [selected, setSelected] = useState<string | null>(null);
  const [adding, setAdding] = useState<{ mode: AddMode; env: EnvName; name?: string } | null>(null);
  const [creating, setCreating] = useState(false);
  const key = project.join("/");
  // Tagged with the path it was loaded for: right after creating or renaming a
  // project, the list still in hand is the old one and mustn't redirect away.
  const loaded = useData(() => backend.workspace().then((w) => ({ w, key })), [key]);
  const fresh = loaded?.key === key;
  const all = loaded ? paths(loaded.w.projects) : null;
  const exists = !!all?.some((p) => p.join("/") === key);
  // A project that isn't there (deleted, renamed, or a fresh vault): no request.
  const view = useData(() => (exists ? backend.secrets(project, env) : Promise.resolve(null)), [key, env, exists]);

  useEffect(() => {
    if (fresh && all && !exists && all.length > 0) navigate({ name: "secrets", project: all[0]! });
  }, [fresh, all, exists, navigate]);

  // A new project clears the selection. The workspace finishing loading for the
  // same project doesn't: a secret asked for from Search stays open.
  useEffect(() => setSelected(null), [key]);

  useEffect(() => {
    if (exists) remember(project);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, exists]);

  useEffect(() => {
    if (pendingSecret && pendingSecret.path.join("/") === key) {
      setSelected(pendingSecret.name);
      clearPendingSecret();
    }
  }, [pendingSecret, key, clearPendingSecret]);

  useEffect(() => {
    if (!pendingAdd || pendingAdd.join("/") !== key || !fresh) return;
    // A remembered project may be gone (deleted, or the vault is empty):
    // there's nothing to add to.
    if (exists) setAdding({ mode: "one", env });
    clearPendingAdd();
  }, [pendingAdd, key, env, clearPendingAdd, fresh, exists]);

  const title = project[project.length - 1] ?? "";
  const empty = view && view.own.length === 0 && view.inherited.secrets.length === 0;
  // An inherited secret lives in the parent: its panel says so and sends
  // Delete and Restore there.
  const inheritedSel = !!view && !!selected && !view.own.some((s) => s.name === selected) && view.inherited.secrets.some((s) => s.name === selected);
  const open = (mode: AddMode, e: EnvName = env, name?: string) => setAdding({ mode, env: e, name });

  if (fresh && all && all.length === 0) {
    return (
      <Shell crumbs={["Personal"]} tab="Secrets" side={<ProjectsSide active="" />}>
        <NoProjects onCreate={() => setCreating(true)} />
        {creating && <NewProjectDialog parent={null} onClose={() => setCreating(false)} />}
      </Shell>
    );
  }

  return (
    <Shell
      crumbs={["Personal", ...project]}
      tab="Secrets"
      side={<ProjectsSide active={key} />}
      panel={
        selected && (
          <SecretPanel
            // One panel per secret: a delete confirmation (or anything else
            // in progress) never carries over to the next selection.
            key={`${key}:${selected}`}
            project={project}
            owner={inheritedSel ? project.slice(0, -1) : undefined}
            name={selected}
            env={env}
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

function NewProjectDialog({ parent, onClose }: { parent: string[] | null; onClose(): void }) {
  const backend = useBackend();
  const { invalidate, navigate } = useApp();
  return (
    <NameDialog
      title={parent ? "New subfolder" : "New project"}
      action="Create"
      onClose={onClose}
      onSubmit={async (name) => {
        await backend.createProject(parent, name);
        invalidate();
        onClose();
        navigate({ name: "secrets", project: [...(parent ?? []), name] });
      }}
    />
  );
}

type ProjectAction = { kind: "new"; parent: string[] | null } | { kind: "rename"; path: string[] } | { kind: "delete"; path: string[] };

function ProjectActions({ path, top, onPick }: { path: string[]; top: boolean; onPick(a: ProjectAction): void }) {
  const [open, setOpen] = useState(false);
  const name = path[path.length - 1]!;
  return (
    <span style={{ position: "relative" }}>
      <IconButton small icon="more" label={`${name} actions`} aria-expanded={open} onClick={() => setOpen(!open)} />
      {open && (
        <Menu
          label={`${name} actions`}
          style={{ width: 180, top: 28, right: 0 }}
          onClose={() => setOpen(false)}
          items={[
            ...(top ? [{ label: "New subfolder", icon: "plus" as const, onSelect: () => onPick({ kind: "new", parent: path }) }] : []),
            { label: "Rename", icon: "pen" as const, onSelect: () => onPick({ kind: "rename", path }) },
            { label: "Delete", icon: "trash" as const, onSelect: () => onPick({ kind: "delete", path }) },
          ]}
        />
      )}
    </span>
  );
}

function ProjectsSide({ active }: { active: string }) {
  const backend = useBackend();
  const toast = useToast();
  const { invalidate, navigate } = useApp();
  const ws = useData(() => backend.workspace(), []);
  const [open, setOpen] = useState<Record<string, boolean>>({ acme: true });
  const [action, setAction] = useState<ProjectAction | null>(null);
  const pick = (a: ProjectAction) => {
    if (a.kind === "new" && a.parent) setOpen((o) => ({ ...o, [a.parent!.join("/")]: true }));
    setAction(a);
  };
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
          chev={top && n.children.length ? { open: isOpen, onToggle: () => setOpen({ ...open, [id]: !isOpen }) } : undefined}
          actions={<ProjectActions path={path} top={top} onPick={pick} />}
        />,
      );
      if (n.children.length && isOpen) walk(n.children, path);
    }
  };
  if (ws) walk(ws.projects, []);
  return (
    <>
      <SideHeader action={<IconButton small icon="plus" label="New project" onClick={() => pick({ kind: "new", parent: null })} />}>Projects</SideHeader>
      {rows}
      {action?.kind === "new" && <NewProjectDialog parent={action.parent} onClose={() => setAction(null)} />}
      {action?.kind === "rename" && (
        <NameDialog
          title="Rename project"
          action="Rename"
          initial={action.path[action.path.length - 1]}
          onClose={() => setAction(null)}
          onSubmit={async (name) => {
            const from = action.path;
            await backend.renameProject(from, name);
            setAction(null);
            invalidate();
            const was = from.join("/");
            if (active === was || active.startsWith(`${was}/`)) {
              navigate({ name: "secrets", project: [...from.slice(0, -1), name, ...active.split("/").slice(from.length)] });
            }
          }}
        />
      )}
      {action?.kind === "delete" && (
        <ConfirmDialog
          title={`Delete ${action.path[action.path.length - 1]}?`}
          body="Its secrets are deleted too."
          action="Delete"
          onClose={() => setAction(null)}
          onConfirm={async () => {
            const path = action.path;
            setAction(null);
            try {
              await backend.deleteProject(path);
            } catch (e) {
              toast.error(e instanceof Error ? e.message : "Couldn't delete");
              return;
            }
            invalidate();
            toast(`Deleted ${path[path.length - 1]}`);
          }}
        />
      )}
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
              <Row key={`i-${s.name}`} s={s} env={env} project={project.slice(0, -1)} showValue={showValue} selected={s.name === selected} inherited onOpen={onOpen} />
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
    try {
      const { clearsInSeconds } = await backend.copySecret(project, s.name, env);
      toast(`Copied ${s.name}`, `· clears in ${clearsInSeconds}s`);
    } catch (e) {
      toast.error(e instanceof Error ? e.message : `Couldn't copy ${s.name}`);
    }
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

function NoProjects({ onCreate }: { onCreate(): void }) {
  return (
    <div className="empty">
      <div className="ico">
        <Icon name="folder" size={20} />
      </div>
      <h1 className="h16">No projects yet</h1>
      <div className="l14 muted" style={{ margin: "6px 0 20px" }}>
        A project holds the secrets for one app or service.
      </div>
      <Button variant="primary" icon="plus" onClick={onCreate}>
        Create a project
      </Button>
    </div>
  );
}

function EmptyProject({ title, onAdd }: { title: string; onAdd(mode: AddMode): void }) {
  return (
    <>
      <div className="phead">
        <div className="grow">
          <h1 className="h24">{title}</h1>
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
