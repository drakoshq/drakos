import { useEffect, useState } from "react";
import { useApp, useData } from "../../app/AppContext";
import { useToast } from "../../app/toast";
import { useBackend } from "../../backend/context";
import type { TaskDetail as Task, TaskStep } from "../../backend/types";
import { Button, IconButton } from "../../components/Button";
import { Checkbox } from "../../components/Checkbox";
import { Icon, type IconName } from "../../components/Icon";
import { formatAge } from "../../lib/time";
import { Shell } from "../../shell/Shell";
import { ActivitySide, STATUS, filterOf } from "./ActivityPage";

const STEP: Record<TaskStep["state"], { icon: IconName; cls: string }> = {
  done: { icon: "checkc", cls: "ok" },
  waiting: { icon: "hand", cls: "warn" },
  todo: { icon: "circle", cls: "faint" },
};

export function TaskDetail({ taskId }: { taskId: string }) {
  const backend = useBackend();
  const { navigate, version, invalidate } = useApp();
  const toast = useToast();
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
  if (!task) return <Shell crumbs={["Personal", "Activity"]} tab="Activity" side={side}>{null}</Shell>;
  const s = STATUS[task.status];

  return (
    <Shell crumbs={["Personal", "Activity", task.title]} tab="Activity" side={side}>
      <div className="phead" style={{ alignItems: "flex-start" }}>
        <div className="grow">
          <h1 className="h24">{task.title}</h1>
          <div className="row gap12 l13 dim" style={{ marginTop: 2, minHeight: 18 }}>
            <span className={s.textClass === "dim" ? "" : s.textClass}>{s.label}</span>
            <span className="row gap4">
              <Icon name={task.by === "Extension" ? "ext" : "bot"} size={14} />
              {task.agentName}
            </span>
            <span>{task.destination}</span>
            <span>{formatAge(task.at, new Date(), "long")}</span>
          </div>
        </div>
        <IconButton bordered icon="more" label="More" onClick={() => toast("Not in this build")} />
      </div>
      <div className="row" style={{ gap: 32, alignItems: "flex-start" }}>
        <div className="grow" style={{ minWidth: 0 }}>
          {task.quote && (
            <div style={{ paddingBottom: 14, borderBottom: "1px solid var(--line)", marginBottom: 6 }}>
              <div className="l13 dim" style={{ marginBottom: 4 }}>
                {task.by} says:
              </div>
              <div className="l14 muted">“{task.quote}”</div>
            </div>
          )}
          {task.steps.map((st, i) => (
            <div className="row gap12" key={i} style={{ alignItems: "flex-start", padding: "10px 0" }}>
              <span className={STEP[st.state].cls} style={{ marginTop: 2 }}>
                <Icon name={STEP[st.state].icon} size={14} />
              </span>
              <div className="grow">
                <div className={`l14${st.state === "todo" ? " dim" : ""}`}>{st.title}</div>
                {st.sub && <div className="l13 dim">{st.sub}</div>}
                {st.action && task.status === "needs-you" && (
                  <Button small icon="openext" style={{ marginTop: 10 }} onClick={() => toast("Not in this build")}>
                    {st.action}
                  </Button>
                )}
              </div>
            </div>
          ))}
        </div>
        {task.approval && <Approval task={task} onDecided={invalidate} />}
      </div>
    </Shell>
  );
}

function Approval({ task, onDecided }: { task: Task; onDecided(): void }) {
  const backend = useBackend();
  const [always, setAlways] = useState(false);
  const a = task.approval!;
  if (task.decision) {
    return (
      <div className="card l13 dim" style={{ width: 380, flex: "none", padding: 20 }}>
        {task.decision === "approved" ? "Approved" : "Denied"}
      </div>
    );
  }
  const decide = async (d: "approve" | "deny") => {
    await backend.decideTask(task.id, d, always);
    onDecided();
  };
  const n = a.names.length;
  return (
    <div className="card" style={{ width: 380, flex: "none", alignSelf: "flex-start", padding: 20 }}>
      <h2 className="h16">{n === 1 ? "Add 1 secret?" : `Add ${n} secrets?`}</h2>
      <div style={{ margin: "14px 0 16px" }}>
        {a.names.map((name) => (
          <div className="row gap8 l14" style={{ height: 32 }} key={name}>
            <Icon name="key" size={14} />
            {name}
          </div>
        ))}
      </div>
      <div className="kv" style={{ gridTemplateColumns: "72px 1fr", minHeight: 32, borderTop: "1px solid var(--line)" }}>
        <span className="dim l13">To</span>
        <span className="l14">{a.to}</span>
      </div>
      <div className="kv" style={{ gridTemplateColumns: "72px 1fr", minHeight: 32, borderBottom: "1px solid var(--line)" }}>
        <span className="dim l13">From</span>
        <span className="l14">{a.from}</span>
      </div>
      <div style={{ margin: "16px 0" }}>
        <Checkbox className="row gap8 l13 muted" checked={always} onChange={setAlways} label={`Always allow ${a.site} for ${a.project}`} />
      </div>
      <div className="row gap8">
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
