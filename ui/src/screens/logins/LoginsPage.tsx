import { useState } from "react";
import { useApp, useData, useLoaded } from "../../app/AppContext";
import { useToast } from "../../app/toast";
import { useBackend } from "../../backend/context";
import type { LoginSummary, LoginsView } from "../../backend/types";
import { Button, IconButton } from "../../components/Button";
import { Menu } from "../../components/Menu";
import { toHash, type LoginFilter } from "../../lib/routes";
import { NavItem, Shell, SideHeader } from "../../shell/Shell";
import { ConfirmDialog, NameDialog } from "../secrets/ProjectDialog";
import { LoginDialog } from "./LoginDialog";
import { LoginView } from "./LoginView";

const sameFilter = (a?: LoginFilter, b?: LoginFilter) => JSON.stringify(a ?? null) === JSON.stringify(b ?? null);

function matches(l: LoginSummary, f?: LoginFilter): boolean {
  if (!f) return true;
  if (f.kind === "favorites") return l.favorite;
  if (f.kind === "weak") return l.weak;
  return l.folder === f.name;
}

function filterTitle(f?: LoginFilter): string {
  if (!f) return "All logins";
  if (f.kind === "favorites") return "Favorites";
  if (f.kind === "weak") return "Weak passwords";
  return f.name;
}

export function LoginsPage({ filter, loginId }: { filter?: LoginFilter; loginId?: string }) {
  const backend = useBackend();
  const view = useData(() => backend.logins(), []);
  const [adding, setAdding] = useState(false);
  const shown = view ? view.logins.filter((l) => matches(l, filter)) : [];
  const id = loginId ?? shown[0]?.id;
  const { data: detail, error } = useLoaded(() => (id ? backend.login(id) : Promise.resolve(null)), [id]);
  const folderName = filter?.kind === "folder" ? filter.name : null;

  return (
    <Shell crumbs={["Personal", "Logins"]} tab="Logins" side={view && <LoginsSide view={view} filter={filter} />}>
      <div style={{ position: "absolute", inset: 0, display: "flex" }}>
        <div style={{ width: 340, flex: "none", borderRight: "1px solid var(--line)", overflowY: "auto" }}>
          <div className="row" style={{ height: 52, padding: "0 16px", borderBottom: "1px solid var(--line)" }}>
            <span className="l14s grow ellipsis">{filterTitle(filter)}</span>
            <Button small variant="primary" icon="plus" onClick={() => setAdding(true)}>
              Add
            </Button>
          </div>
          <ul aria-label="Logins" style={{ listStyle: "none", margin: 0, padding: 0 }}>
            {shown.map((l) => (
              <li key={l.id}>
              <a
                href={toHash({ name: "logins", filter, loginId: l.id })}
                className="row gap12 lrow"
                aria-current={l.id === id ? "page" : undefined}
                style={{ height: 56, padding: "0 16px", background: l.id === id ? "var(--sel)" : undefined, borderBottom: "1px solid var(--line)", color: "inherit" }}
              >
                <span className="tile">{l.tile}</span>
                <span className="grow" style={{ minWidth: 0 }}>
                  <span className="l14s ellipsis" style={{ display: "block" }}>
                    {l.title}
                  </span>
                  <span className="l13 dim ellipsis" style={{ display: "block" }}>
                    {l.username}
                  </span>
                </span>
                {l.weak && <span className="l13 warn">Weak</span>}
              </a>
              </li>
            ))}
          </ul>
          {view && shown.length === 0 && (
            <div className="l14 dim" style={{ padding: 16 }}>
              No logins
            </div>
          )}
        </div>
        {detail && <LoginView login={detail} filter={filter} />}
        {error && (
          <div className="l14 dim" role="alert" style={{ padding: 24 }}>
            {error === "Not found" ? "This login doesn't exist." : error}
          </div>
        )}
      </div>
      {adding && <LoginDialog folders={view?.folders.map((f) => f.name) ?? []} initialFolder={folderName} onClose={() => setAdding(false)} filter={filter} />}
    </Shell>
  );
}

type FolderAction = { kind: "new" } | { kind: "rename"; name: string } | { kind: "delete"; name: string };

function FolderActions({ name, onPick }: { name: string; onPick(a: FolderAction): void }) {
  const [open, setOpen] = useState(false);
  return (
    <span style={{ position: "relative" }}>
      <IconButton small icon="more" label={`${name} actions`} aria-expanded={open} onClick={() => setOpen(!open)} />
      {open && (
        <Menu
          label={`${name} actions`}
          style={{ width: 160, top: 28, right: 0 }}
          onClose={() => setOpen(false)}
          items={[
            { label: "Rename", icon: "pen", onSelect: () => onPick({ kind: "rename", name }) },
            { label: "Delete", icon: "trash", onSelect: () => onPick({ kind: "delete", name }) },
          ]}
        />
      )}
    </span>
  );
}

function LoginsSide({ view, filter }: { view: LoginsView; filter?: LoginFilter }) {
  const backend = useBackend();
  const toast = useToast();
  const { invalidate, navigate } = useApp();
  const [action, setAction] = useState<FolderAction | null>(null);
  const nav = (f?: LoginFilter) => ({ href: toHash({ name: "logins", filter: f }), active: sameFilter(filter, f) });
  return (
    <nav aria-label="Logins and folders">
      <SideHeader>Logins</SideHeader>
      <NavItem label="All logins" {...nav()} count={view.counts.all} icon="user" />
      <NavItem label="Favorites" {...nav({ kind: "favorites" })} count={view.counts.favorites} icon="star" />
      <NavItem label="Weak passwords" {...nav({ kind: "weak" })} count={view.counts.weak} icon="alert" />
      <SideHeader action={<IconButton small icon="plus" label="New folder" onClick={() => setAction({ kind: "new" })} />}>Folders</SideHeader>
      {view.folders.map((f) => (
        <NavItem
          key={f.name}
          label={f.name}
          {...nav({ kind: "folder", name: f.name })}
          count={f.count}
          icon="folder"
          actions={<FolderActions name={f.name} onPick={setAction} />}
        />
      ))}
      {action?.kind === "new" && (
        <NameDialog
          title="New folder"
          action="Create"
          onClose={() => setAction(null)}
          onSubmit={async (name) => {
            await backend.createLoginFolder(name);
            setAction(null);
            invalidate();
          }}
        />
      )}
      {action?.kind === "rename" && (
        <NameDialog
          title="Rename folder"
          action="Rename"
          initial={action.name}
          onClose={() => setAction(null)}
          onSubmit={async (name) => {
            await backend.renameLoginFolder(action.name, name);
            setAction(null);
            invalidate();
            if (filter?.kind === "folder" && filter.name === action.name) navigate({ name: "logins", filter: { kind: "folder", name } });
          }}
        />
      )}
      {action?.kind === "delete" && (
        <ConfirmDialog
          title={`Delete ${action.name}?`}
          body="Its logins stay, in no folder."
          action="Delete"
          onClose={() => setAction(null)}
          onConfirm={async () => {
            const name = action.name;
            setAction(null);
            try {
              await backend.deleteLoginFolder(name);
            } catch (e) {
              toast.error(e instanceof Error ? e.message : "Couldn't delete");
              return;
            }
            invalidate();
            if (filter?.kind === "folder" && filter.name === name) navigate({ name: "logins" });
            toast(`Deleted ${name}`);
          }}
        />
      )}
    </nav>
  );
}
