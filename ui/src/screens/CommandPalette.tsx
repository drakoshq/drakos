import { Fragment, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { useApp, useData } from "../app/AppContext";
import { useLayer } from "../app/layers";
import { useToast } from "../app/toast";
import { useAppInfo, useBackend } from "../backend/context";
import { ENVS } from "../backend/types";
import { Dots } from "../components/Controls";
import { Icon, type IconName } from "../components/Icon";
import { Kbd } from "../components/Kbd";
import { labels } from "../lib/platform";
import { searchAll, type Hit, type LoginHit, type SecretHit } from "../lib/search";

type Row = { kind: "secret"; hit: SecretHit } | { kind: "login"; hit: LoginHit } | { kind: "action"; hit: Hit };

function Highlight({ text, ranges }: { text: string; ranges: [number, number][] }) {
  const out: ReactNode[] = [];
  let at = 0;
  ranges.forEach(([s, e], i) => {
    out.push(text.slice(at, s), <mark key={i}>{text.slice(s, e)}</mark>);
    at = e;
  });
  out.push(text.slice(at));
  return <>{out}</>;
}

export function CommandPalette({ path, onClose }: { path: string[]; onClose(): void }) {
  const backend = useBackend();
  const { navigate, openSecret } = useApp();
  const toast = useToast();
  const mod = labels(useAppInfo().platform).mod;
  const index = useData(() => backend.searchIndex(), []);
  const settings = useData(() => backend.settings(), []);
  const [query, setQuery] = useState("");
  const [active, setActive] = useState(0);
  const input = useRef<HTMLInputElement>(null);
  useLayer(onClose, true);
  // Focus after the layer has recorded what opened it (autoFocus would run first).
  useEffect(() => input.current?.focus(), []);

  const results = useMemo(
    () => (index ? searchAll(query, index, { defaultAgent: settings?.defaultAgent ?? "Claude Code", path }) : null),
    [index, query, settings, path],
  );
  const rows: Row[] = results
    ? [
        ...results.secrets.map((hit) => ({ kind: "secret" as const, hit })),
        ...results.logins.map((hit) => ({ kind: "login" as const, hit })),
        ...results.actions.map((hit) => ({ kind: "action" as const, hit })),
      ]
    : [];

  useEffect(() => setActive(0), [query]);

  async function choose(row: Row, open: boolean) {
    onClose();
    if (row.kind === "secret") {
      const { path: p, name, set } = row.hit;
      if (open) return openSecret(p, name);
      const env = set.Production ? "Production" : (ENVS.find((e) => set[e]) ?? "Production");
      try {
        const { clearsInSeconds } = await backend.copySecret(p, name, env);
        toast(`Copied ${name}`, `· clears in ${clearsInSeconds}s`);
      } catch {
        toast.error(`Couldn't copy ${name}`);
      }
    } else if (row.kind === "login") {
      navigate({ name: "logins", loginId: row.hit.loginId });
    } else {
      toast("Agents arrive in a later build");
    }
  }

  // Arrow keys can move past the visible rows: keep the active one in view.
  useEffect(() => {
    document.getElementById(`opt-${active}`)?.scrollIntoView({ block: "nearest" });
  }, [active]);

  function onKey(e: React.KeyboardEvent) {
    // The search field is the palette's only stop: Tab stays in it.
    if (e.key === "Tab") {
      e.preventDefault();
      input.current?.focus();
    } else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      if (rows.length) setActive((a) => (a + (e.key === "ArrowDown" ? 1 : rows.length - 1)) % rows.length);
    } else if (e.key === "Enter" && rows[active]) {
      e.preventDefault();
      void choose(rows[active]!, e.ctrlKey || e.metaKey);
    }
  }

  const groups: [string, Row["kind"]][] = [
    ["Secrets", "secret"],
    ["Logins", "login"],
    ["Actions", "action"],
  ];
  const icon: Record<Row["kind"], IconName> = { secret: "key", login: "user", action: "bot" };
  let n = -1;

  return createPortal(
    <>
      <div className="scrim" onMouseDown={onClose} />
      <div className="card palette" role="dialog" aria-label="Search" aria-modal="true" onKeyDown={onKey}>
        <div className="row gap12" style={{ height: 52, padding: "0 16px", borderBottom: "1px solid var(--line)" }}>
          <Icon name="search" />
          <input
            className="grow pinput"
            role="combobox"
            aria-expanded={rows.length > 0}
            aria-controls="palette-list"
            aria-activedescendant={rows[active] ? `opt-${active}` : undefined}
            aria-label="Search secrets, logins and actions"
            placeholder="Search secrets, logins and actions"
            value={query}
            ref={input}
            spellCheck={false}
            onChange={(e) => setQuery(e.target.value)}
          />
          <Kbd>Esc</Kbd>
        </div>
        <div className="plist" style={{ padding: 8 }} id="palette-list" role="listbox" aria-label="Results">
          {groups.map(([title, kind], gi) => {
            const items = rows.filter((r) => r.kind === kind);
            if (!items.length) return null;
            return (
              <Fragment key={kind}>
                <div className="l12 dim" style={{ padding: gi === 0 || n < 0 ? "8px 12px 6px" : "12px 12px 6px" }}>
                  {title}
                </div>
                {items.map((row) => {
                  n += 1;
                  const i = n;
                  const on = i === active;
                  return (
                    <div
                      key={row.hit.id}
                      id={`opt-${i}`}
                      role="option"
                      aria-selected={on}
                      className="row gap12 prow"
                      style={{ background: on ? "var(--sel)" : undefined, height: 52, padding: "0 12px", borderRadius: 8 }}
                      onMouseMove={() => setActive(i)}
                      onClick={(e) => void choose(row, e.ctrlKey || e.metaKey)}
                    >
                      <span className="muted">
                        <Icon name={icon[row.kind]} size={14} />
                      </span>
                      <div className="grow" style={{ minWidth: 0 }}>
                        <div className="l14s ellipsis">
                          <Highlight text={row.hit.title} ranges={row.hit.ranges} />
                        </div>
                        <div className="l13 dim ellipsis">{row.hit.sub}</div>
                      </div>
                      {row.kind === "secret" && <Dots set={row.hit.set} />}
                      {on && (
                        <span style={{ marginLeft: 12 }}>
                          <Kbd>↵</Kbd>
                        </span>
                      )}
                    </div>
                  );
                })}
              </Fragment>
            );
          })}
        </div>
        <div className="row gap12 l13 dim" style={{ height: 40, padding: "0 16px", borderTop: "1px solid var(--line)" }}>
          <span className="row gap6">
            <Kbd>↑↓</Kbd>Move
          </span>
          <span className="row gap6">
            <Kbd>↵</Kbd>Copy
          </span>
          <span className="row gap6">
            <Kbd>{`${mod} ↵`}</Kbd>Open
          </span>
        </div>
      </div>
    </>,
    document.body,
  );
}
