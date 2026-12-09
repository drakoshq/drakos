import { useEffect, useRef, useState } from "react";
import { useData } from "../../app/AppContext";
import { useLayer } from "../../app/layers";
import { useToast } from "../../app/toast";
import { useBackend } from "../../backend/context";
import { ENVS, type Actor, type EnvName, type HistoryEntry } from "../../backend/types";
import { Button, IconButton } from "../../components/Button";
import { actorIcon } from "../../components/Controls";
import { Icon } from "../../components/Icon";
import { formatAge, formatDay } from "../../lib/time";

const REVEAL_MS = 20_000;
const DAY_MS = 86_400_000;

const VERB: Record<HistoryEntry["kind"], string> = { rotated: "Rotated", edited: "Edited", captured: "Captured", added: "Added" };
const byName = (a: Actor) => (a === "You" ? "you" : a === "Extension" ? "extension" : a);

export function SecretPanel({ project, name, onClose, onSet }: { project: string[]; name: string; onClose(): void; onSet(env: EnvName): void }) {
  const backend = useBackend();
  const toast = useToast();
  const detail = useData(() => backend.secretDetail(project, name), [project.join("/"), name]);
  const [revealed, setRevealed] = useState<{ env: EnvName; value: string } | null>(null);
  const timer = useRef<number | undefined>(undefined);
  useLayer(onClose, true);

  // A revealed value hides after 20 s or when the window loses focus.
  useEffect(() => {
    if (!revealed) return;
    timer.current = window.setTimeout(() => setRevealed(null), REVEAL_MS);
    const hide = () => setRevealed(null);
    window.addEventListener("blur", hide);
    return () => {
      window.clearTimeout(timer.current);
      window.removeEventListener("blur", hide);
    };
  }, [revealed]);

  useEffect(() => setRevealed(null), [name]);

  const now = new Date();
  const when = (iso: string) => (now.getTime() - new Date(iso).getTime() < DAY_MS ? formatAge(iso, now, "short") : formatDay(iso));

  return (
    <aside className="panel" aria-label={name}>
      <div className="pt">
        <div className="row gap8">
          <h2 className="h16 grow ellipsis" title={name}>
            {name}
          </h2>
          <IconButton small icon="more" label="More" onClick={() => toast("Not in this build")} />
          <IconButton small icon="x" label="Close" onClick={onClose} />
        </div>
        <div className="l13 dim" style={{ marginTop: 2 }}>
          {project.join(" / ")}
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
                        <IconButton small icon="eyeoff" label={`Hide ${env}`} onClick={() => setRevealed(null)} />
                      ) : (
                        <IconButton small icon="eye" label={`Reveal ${env}`} onClick={async () => setRevealed({ env, value: await backend.reveal(project, name, env) })} />
                      )}
                      <IconButton
                        small
                        icon="copy"
                        label={`Copy ${env}`}
                        onClick={async () => {
                          const { clearsInSeconds } = await backend.copySecret(project, name, env);
                          toast(`Copied ${name}`, `· clears in ${clearsInSeconds}s`);
                        }}
                      />
                    </span>
                  </>
                ) : (
                  <>
                    <span className="bad l13">Not set</span>
                    <Button small trailing="down" onClick={() => onSet(env)}>
                      Set
                    </Button>
                  </>
                )}
              </div>
            ))}
          </div>
          <div className="ps" style={{ borderBottom: "none" }}>
            <span className="lab">History</span>
            {detail.history.map((h, i) => (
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
              </div>
            ))}
          </div>
        </>
      )}
    </aside>
  );
}
