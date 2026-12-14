import { useCallback, useEffect, useRef, useState } from "react";
import { useApp, useData } from "../../app/AppContext";
import { useLayer } from "../../app/layers";
import { useToast } from "../../app/toast";
import { useBackend } from "../../backend/context";
import { ENVS, type Actor, type EnvName, type HistoryEntry } from "../../backend/types";
import { Button, IconButton } from "../../components/Button";
import { actorIcon } from "../../components/Controls";
import { Icon } from "../../components/Icon";
import { Menu } from "../../components/Menu";
import { formatAge, formatDay } from "../../lib/time";
import { ConfirmDialog } from "./ProjectDialog";

const REVEAL_MS = 20_000;
const DAY_MS = 86_400_000;

const VERB: Record<HistoryEntry["kind"], string> = { rotated: "Rotated", edited: "Edited", captured: "Captured", added: "Added" };
const byName = (a: Actor) => (a === "You" ? "you" : a === "Extension" ? "extension" : a);

/** `owner`: the project an inherited secret lives in. Its panel can't delete or
 *  restore here; it opens the owner, or overrides the secret in this project. */
export function SecretPanel({
  project,
  owner,
  name,
  env,
  onClose,
  onSet,
}: {
  project: string[];
  owner?: string[];
  name: string;
  env: EnvName;
  onClose(): void;
  onSet(env: EnvName): void;
}) {
  const backend = useBackend();
  const toast = useToast();
  const { invalidate, openSecret } = useApp();
  const here = project[project.length - 1] ?? "";
  const [more, setMore] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const detail = useData(() => backend.secretDetail(project, name), [project.join("/"), name]);
  const [revealed, setRevealed] = useState<{ env: EnvName; value: string } | null>(null);
  useLayer(onClose, true);

  // Hiding also cancels a reveal still on its way: its answer is dropped.
  const revealSeq = useRef(0);
  const hide = useCallback(() => {
    revealSeq.current += 1;
    setRevealed(null);
  }, []);
  // A revealed value hides after 20 s or when the window loses focus, and a
  // blur while a reveal is pending stops it showing at all.
  useEffect(() => {
    window.addEventListener("blur", hide);
    return () => window.removeEventListener("blur", hide);
  }, [hide]);
  useEffect(() => {
    if (!revealed) return;
    const t = window.setTimeout(hide, REVEAL_MS);
    return () => window.clearTimeout(t);
  }, [revealed, hide]);

  // A reveal answers for the secret it was asked about: one that comes back
  // after the selection changed is dropped, not shown on the new secret.
  const identity = `${project.join("/")}:${name}`;
  useEffect(() => hide(), [identity, hide]);

  async function reveal(env: EnvName) {
    const seq = ++revealSeq.current;
    try {
      const value = await backend.reveal(project, name, env);
      if (seq === revealSeq.current && document.hasFocus()) setRevealed({ env, value });
    } catch (e) {
      toast.error(e instanceof Error ? e.message : "Couldn't reveal");
    }
  }

  async function copy(env: EnvName) {
    try {
      const { clearsInSeconds } = await backend.copySecret(project, name, env);
      toast(`Copied ${name}`, `· clears in ${clearsInSeconds}s`);
    } catch (e) {
      toast.error(e instanceof Error ? e.message : "Couldn't copy");
    }
  }

  const now = new Date();
  const when = (iso: string) => (now.getTime() - new Date(iso).getTime() < DAY_MS ? formatAge(iso, now, "short") : formatDay(iso));

  return (
    <aside className="panel" aria-label={name}>
      <div className="pt">
        <div className="row gap8">
          <h2 className="h16 grow ellipsis" title={name}>
            {name}
          </h2>
          <span style={{ position: "relative" }}>
            <IconButton small icon="more" label="More" aria-expanded={more} onClick={() => setMore(!more)} />
            {more && (
              <Menu
                label={`${name} actions`}
                style={{ width: 180, top: 28, right: 0 }}
                onClose={() => setMore(false)}
                items={
                  owner
                    ? [
                        { label: `Open in ${owner[owner.length - 1]}`, icon: "openext", onSelect: () => openSecret(owner, name) },
                        { label: `Override in ${here}`, icon: "pen", onSelect: () => onSet(env) },
                      ]
                    : [
                        { label: "Set value", icon: "pen", onSelect: () => onSet(env) },
                        { label: "Delete secret", icon: "trash", onSelect: () => setDeleting(true) },
                      ]
                }
              />
            )}
          </span>
          <IconButton small icon="x" label="Close" onClick={onClose} />
        </div>
        <div className="l13 dim" style={{ marginTop: 2 }}>
          {owner ? `Inherited from ${owner.join(" / ")}` : project.join(" / ")}
          {detail?.lastUsedAt && ` · last used ${formatAge(detail.lastUsedAt, now, "short")} ago`}
        </div>
      </div>
      {detail && (
        <>
          <div className="ps">
            <span className="lab">Values</span>
            {ENVS.map((env) => (
              <div className="kv" key={env}>
                <span>{env}</span>
                {detail.set[env] ? (
                  <>
                    {revealed?.env === env ? <span className="ellipsis" style={{ fontVariantNumeric: "normal" }}>{revealed.value}</span> : <span className="mask">••••••••••••</span>}
                    <span className="row">
                      {revealed?.env === env ? (
                        <IconButton small icon="eyeoff" label={`Hide ${env}`} onClick={hide} />
                      ) : (
                        <IconButton small icon="eye" label={`Reveal ${env}`} onClick={() => void reveal(env)} />
                      )}
                      <IconButton small icon="copy" label={`Copy ${env}`} onClick={() => void copy(env)} />
                    </span>
                  </>
                ) : (
                  <>
                    <span className="bad l13">Not set</span>
                    {/* Setting one environment here would override every environment
                        of the inherited secret: that's the menu's Override, stated. */}
                    {owner ? (
                      <span />
                    ) : (
                      <Button small trailing="down" onClick={() => onSet(env)}>
                        Set
                      </Button>
                    )}
                  </>
                )}
              </div>
            ))}
          </div>
          <div className="ps" style={{ borderBottom: "none" }}>
            <span className="lab">History</span>
            {detail.history.map((h, i) => {
              const old = (h.versions ?? []).filter((v) => !v.current);
              return (
                <div className="hist" key={i}>
                  <Icon name={actorIcon(h.by)} size={14} />
                  <div>
                    {VERB[h.kind]} by {byName(h.by)}
                    <div className="l13 dim">
                      {h.envs.join(", ")}
                      {h.site && ` · ${h.site}`}
                    </div>
                  </div>
                  <span className="l13 dim">{when(h.at)}</span>
                  {old.length > 0 && !owner && (
                    <span className="hact">
                      <Button
                        small
                        icon="reset"
                        onClick={async () => {
                          let done = 0;
                          try {
                            for (const v of old) {
                              await backend.restoreVersion(project, name, v.env, v.index);
                              done += 1;
                            }
                            toast("Restored", `· ${old.map((v) => v.env).join(", ")}`);
                          } catch (e) {
                            toast.error(e instanceof Error ? e.message : "Couldn't restore");
                          } finally {
                            // A shown value is the old version now; and any restore
                            // that did land must show, even if a later one failed.
                            hide();
                            if (done > 0) invalidate();
                          }
                        }}
                      >
                        Restore
                      </Button>
                    </span>
                  )}
                </div>
              );
            })}
          </div>
        </>
      )}
      {deleting && (
        <ConfirmDialog
          title={`Delete ${name}?`}
          body="Every environment and its history go too."
          action="Delete"
          onClose={() => setDeleting(false)}
          onConfirm={async () => {
            setDeleting(false);
            try {
              await backend.deleteSecret(project, name);
            } catch (e) {
              toast.error(e instanceof Error ? e.message : "Couldn't delete");
              return;
            }
            onClose();
            invalidate();
            toast(`Deleted ${name}`);
          }}
        />
      )}
    </aside>
  );
}
