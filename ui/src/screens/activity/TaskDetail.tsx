import { useEffect, useState } from "react";
import { useApp, useData } from "../../app/AppContext";
import { useToast } from "../../app/toast";
import { useBackend } from "../../backend/context";
import type { TaskDetail as Task } from "../../backend/types";
import { Button } from "../../components/Button";
import { Checkbox } from "../../components/Checkbox";
import { Icon, type IconName } from "../../components/Icon";
import { programName } from "../../lib/setup";
import { formatAge } from "../../lib/time";
import { Shell } from "../../shell/Shell";
import { ActivitySide, STATUS, filterOf } from "./ActivityPage";

interface Step {
  state: "done" | "waiting" | "todo" | "stopped";
  title: string;
  sub: string;
}

const STEP: Record<Step["state"], { icon: IconName; cls: string }> = {
  done: { icon: "checkc", cls: "ok" },
  waiting: { icon: "hand", cls: "warn" },
  todo: { icon: "circle", cls: "faint" },
  stopped: { icon: "x", cls: "bad" },
};

const clock = (iso: string) => new Date(iso).toISOString().slice(11, 16);

/** The task's progress, from what the vault recorded. */
function stepsOf(t: Task): Step[] {
  const received: Step = { state: "done", title: "Request received", sub: clock(t.at) };
  const stopped: Step | null =
    t.status === "denied"
      ? { state: "stopped", title: "Denied", sub: t.resolvedAt ? clock(t.resolvedAt) : "" }
      : t.status === "expired"
        ? { state: "stopped", title: "Expired", sub: "No answer in 10 minutes" }
        : null;
  const save: Step = { state: t.status === "done" ? "done" : "todo", title: "Save", sub: "" };
  if (t.kind === "request") {
    const capture: Step = { state: "waiting", title: "Capture keys", sub: "Needs the browser extension, not released yet" };
    return stopped ? [received, stopped] : [received, capture, save];
  }
  const approve: Step =
    t.status === "done"
      ? { state: "done", title: t.decidedBy === "rule" ? "Always allowed" : "Approved", sub: t.resolvedAt ? clock(t.resolvedAt) : "" }
      : { state: "waiting", title: "Approve", sub: t.replaces.length ? "Replaces a value" : "New secret" };
  return stopped ? [received, stopped] : [received, approve, save];
}

export function TaskDetail({ taskId }: { taskId: string }) {
  const backend = useBackend();
  const { navigate, version, invalidate } = useApp();
  const list = useData(() => backend.tasks(), []);
  const [task, setTask] = useState<Task | null>(null);

  useEffect(() => {
    let live = true;
    backend
      .task(taskId)
      .then((t) => live && setTask(t))
      .catch(() => live && navigate({ name: "activity", filter: "all" }));
    return () => {
      live = false;
    };
  }, [backend, taskId, version, navigate]);

  const side = <ActivitySide active={task ? filterOf(task.status) : "all"} counts={list?.counts} />;
  // Until the task for this route has loaded, show none: never the previous
  // task's card and its buttons under the new address.
  if (!task || task.id !== taskId) return <Shell crumbs={["Personal", "Activity"]} tab="Activity" side={side}>{null}</Shell>;
  const s = STATUS[task.status];
  const speaker = task.by === "Claude" || task.by === "Codex" ? task.by : task.agentName;

  return (
    <Shell crumbs={["Personal", "Activity", task.title]} tab="Activity" side={side}>
      <div className="phead" style={{ alignItems: "flex-start" }}>
        <div className="grow">
          <h1 className="h24">{task.title}</h1>
          <div className="row gap12 l13 dim" style={{ marginTop: 2, minHeight: 18 }}>
            <span className={s.textClass === "dim" ? "" : s.textClass}>{s.label}</span>
            <span className="row gap4" title="The name the agent gave">
              <Icon name="bot" size={14} />
              {task.agentName}
            </span>
            <span>{task.destination}</span>
            <span>{formatAge(task.at, new Date(), "long")}</span>
          </div>
        </div>
      </div>
      <div className="row" style={{ gap: 32, alignItems: "flex-start" }}>
        <div className="grow" style={{ minWidth: 0 }}>
          {task.quote && (
            <div style={{ paddingBottom: 14, borderBottom: "1px solid var(--line)", marginBottom: 6 }}>
              <div className="l13 dim" style={{ marginBottom: 4 }}>
                {speaker} says:
              </div>
              <div className="l14 muted">“{task.quote}”</div>
            </div>
          )}
          {stepsOf(task).map((st, i) => (
            <div className="row gap12" key={i} style={{ alignItems: "flex-start", padding: "10px 0" }}>
              <span className={STEP[st.state].cls} style={{ marginTop: 2 }}>
                <Icon name={STEP[st.state].icon} size={14} />
              </span>
              <div className="grow">
                <div className={`l14${st.state === "todo" ? " dim" : ""}`}>{st.title}</div>
                {st.sub && <div className="l13 dim">{st.sub}</div>}
              </div>
            </div>
          ))}
        </div>
        {/* A fresh card per request: a ticked "Always allow" never carries over. */}
        <Side key={`${task.id}:${task.fingerprint ?? ""}`} task={task} onDecided={invalidate} />
      </div>
    </Shell>
  );
}

const CARD = { width: 380, flex: "none", alignSelf: "flex-start", padding: 20 } as const;
const KV = { gridTemplateColumns: "72px 1fr", minHeight: 32 } as const;

function Row({ label, value, title, last }: { label: string; value: string; title?: string; last?: boolean }) {
  return (
    <div className="kv" style={{ ...KV, borderBottom: last ? "1px solid var(--line)" : undefined }}>
      <span className="dim l13">{label}</span>
      <span className="l14" title={title}>
        {value}
      </span>
    </div>
  );
}

/** The right-hand card: approve or deny, cancel a request, or the outcome. */
function Side({ task, onDecided }: { task: Task; onDecided(): void }) {
  const backend = useBackend();
  const toast = useToast();
  const [always, setAlways] = useState(false);
  const decide = async (d: "approve" | "deny") => {
    try {
      await backend.decideTask(task.id, d, always && task.canAlwaysAllow, task.fingerprint);
    } catch (e) {
      toast.error(e instanceof Error ? e.message : "Couldn't do that");
    }
    onDecided();
  };
  const program = task.program ? programName(task.program) : "Unknown";

  if (task.status === "running" && task.kind === "request") {
    return (
      <div className="card" style={CARD}>
        <h2 className="h16">{task.names.length === 1 ? "1 secret requested" : `${task.names.length} secrets requested`}</h2>
        <div style={{ margin: "14px 0 16px" }}>
          {task.names.map((name) => (
            <div className="row gap8 l14" style={{ height: 32 }} key={name}>
              <Icon name="key" size={14} />
              {name}
            </div>
          ))}
        </div>
        <div style={{ borderTop: "1px solid var(--line)" }}>
          <Row label="To" value={task.destination} />
          <Row label="From" value={task.site ?? "—"} />
          <Row label="Program" value={program} title={task.program ?? undefined} last />
        </div>
        <Button className="grow" style={{ justifyContent: "center", width: "100%", marginTop: 16 }} onClick={() => decide("deny")}>
          Cancel request
        </Button>
      </div>
    );
  }

  if (task.status !== "needs-you") {
    const outcome =
      task.status === "done" ? (task.decidedBy === "rule" ? "Saved by an always-allow rule" : "Approved") : task.status === "denied" ? "Denied" : task.status === "expired" ? "Expired" : null;
    if (!outcome) return null;
    return (
      <div className="card l13 dim" style={{ ...CARD, flex: "none" }}>
        {outcome}
      </div>
    );
  }

  const n = task.names.length;
  const replacing = task.replaces.length > 0;
  const verb = replacing ? "Replace" : "Add";
  return (
    <div className="card" style={CARD}>
      <h2 className="h16">{n === 1 ? `${verb} 1 secret?` : `${verb} ${n} secrets?`}</h2>
      <div style={{ margin: "14px 0 16px" }}>
        {task.names.map((name) => (
          <div className="row gap8 l14" style={{ height: 32 }} key={name}>
            <Icon name="key" size={14} />
            <span className="grow">{name}</span>
            {task.replaces.includes(name) && <span className="l13 warn">Replaces current value</span>}
          </div>
        ))}
      </div>
      <div style={{ borderTop: "1px solid var(--line)" }}>
        <Row label="To" value={task.destination} />
        <Row label="From" value={task.site ?? "—"} />
        <Row label="Program" value={program} title={task.program ?? undefined} last />
      </div>
      {task.canAlwaysAllow && task.site && (
        <div style={{ marginTop: 16 }}>
          <Checkbox className="row gap8 l13 muted" checked={always} onChange={setAlways} label={`Always allow ${task.site} for ${task.destination}, for 30 days`} />
        </div>
      )}
      <div className="row gap8" style={{ marginTop: 16 }}>
        <Button className="grow" style={{ justifyContent: "center" }} onClick={() => decide("deny")}>
          Deny
        </Button>
        <Button variant="primary" className="grow" style={{ justifyContent: "center" }} onClick={() => decide("approve")}>
          Approve
        </Button>
      </div>
    </div>
  );
}
