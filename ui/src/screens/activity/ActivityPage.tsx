import { useState } from "react";
import { useApp, useData } from "../../app/AppContext";
import { useBackend } from "../../backend/context";
import type { TaskList, TaskStatus } from "../../backend/types";
import { Select, Who } from "../../components/Controls";
import { Icon, type IconName } from "../../components/Icon";
import { toHash, type ActivityFilter } from "../../lib/routes";
import { formatAge } from "../../lib/time";
import { NavItem, Shell, SideHeader } from "../../shell/Shell";

export const STATUS: Record<TaskStatus, { label: string; icon: IconName; iconClass: string; textClass: string }> = {
  "needs-you": { label: "Needs you", icon: "hand", iconClass: "warn", textClass: "warn" },
  running: { label: "Running", icon: "loader", iconClass: "blue", textClass: "blue" },
  done: { label: "Done", icon: "checkc", iconClass: "ok", textClass: "dim" },
  denied: { label: "Denied", icon: "x", iconClass: "bad", textClass: "dim" },
  expired: { label: "Expired", icon: "x", iconClass: "faint", textClass: "dim" },
};

const FILTERS: [ActivityFilter, string][] = [
  ["all", "All"],
  ["needs-you", "Needs you"],
  ["running", "Running"],
  ["done", "Done"],
];

export const filterOf = (s: TaskStatus): ActivityFilter => (s === "denied" || s === "expired" ? "done" : s);

export function ActivitySide({ active, counts }: { active: ActivityFilter; counts: TaskList["counts"] | undefined }) {
  return (
    <>
      <SideHeader>Activity</SideHeader>
      {FILTERS.map(([f, label]) => (
        <NavItem key={f} label={label} href={toHash({ name: "activity", filter: f })} count={counts?.[f]} active={f === active} />
      ))}
    </>
  );
}

const ALL_AGENTS = "All agents";

export function ActivityPage({ filter }: { filter: ActivityFilter }) {
  const backend = useBackend();
  const { navigate } = useApp();
  const list = useData(() => backend.tasks(), []);
  const [agent, setAgent] = useState<string>(ALL_AGENTS);
  const now = new Date();
  const agents = [ALL_AGENTS, ...new Set((list?.tasks ?? []).map((t) => t.agentName))];
  const rows = (list?.tasks ?? []).filter(
    (t) => (filter === "all" || filterOf(t.status) === filter) && (agent === ALL_AGENTS || t.agentName === agent),
  );

  return (
    <Shell crumbs={["Personal", "Activity"]} tab="Activity" side={<ActivitySide active={filter} counts={list?.counts} />}>
      <div className="phead">
        <h1 className="h24 grow">Activity</h1>
        <Select<string> label="Agent" value={agent} options={agents} onChange={setAgent} menuStyle={{ width: 200 }} />
      </div>
      <table className="t">
        <thead>
          <tr>
            <th>Task</th>
            <th>Destination</th>
            <th>By</th>
            <th>Status</th>
            <th className="r">When</th>
          </tr>
        </thead>
        <tbody>
          {rows.map((t) => {
            const s = STATUS[t.status];
            const open = () => navigate({ name: "task", taskId: t.id });
            return (
              <tr key={t.id} className="click" tabIndex={0} onClick={open} onKeyDown={(e) => e.key === "Enter" && open()}>
                <td>
                  <span className="row gap12">
                    <span className={s.iconClass}>
                      <Icon name={s.icon} size={14} />
                    </span>
                    <span className="l14s">{t.title}</span>
                  </span>
                </td>
                <td className="muted l14">{t.destination}</td>
                <td>
                  <Who by={t.by} name={t.agentName} />
                </td>
                <td className={`${s.textClass} l13`}>{s.label}</td>
                <td className="r dim l13">{formatAge(t.at, now, "short")}</td>
              </tr>
            );
          })}
        </tbody>
      </table>
    </Shell>
  );
}
