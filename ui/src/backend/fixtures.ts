// Sample data for step 0. Neutral names only: this file is public.
// Timestamps are relative to FAKE_NOW so the labels match the mockups.

import type { Actor, AgentsView, EnvSet, HistoryEntry, LoginUrl, ProjectNode, SecretRow, Settings, TaskDetail } from "./types";

export const FAKE_NOW = "2026-12-07T12:00:00Z";

const set = (d: number, s: number, p: number): EnvSet => ({ Development: !!d, Staging: !!s, Production: !!p });
const row = (name: string, env: EnvSet, by: SecretRow["by"], updatedAt: string): SecretRow => ({ name, set: env, by, updatedAt });

export const WORKSPACE = { name: "Personal", vaultName: "My vault", lockedAt: "2026-12-07T11:56:00Z" };

export const PROJECTS: ProjectNode[] = [
  {
    name: "acme",
    count: 21,
    children: [
      { name: "web", count: 9, children: [] },
      { name: "api", count: 6, children: [] },
      { name: "workers", count: 4, children: [] },
    ],
  },
  { name: "acme-admin", count: 9, children: [{ name: "panel", count: 8, children: [] }] },
  { name: "harbor", count: 11, children: [{ name: "mobile", count: 8, children: [] }] },
  { name: "ledger", count: 6, children: [] },
  { name: "portfolio", count: 0, children: [] },
];

/** Own secrets per project path ("acme/api"). Children inherit their parent's. */
export const SECRETS: Record<string, SecretRow[]> = {
  acme: [
    row("NEXT_PUBLIC_URL", set(1, 1, 1), "You", "2026-11-16T12:00:00Z"),
    row("SENTRY_DSN", set(1, 1, 1), "Extension", "2026-11-09T12:00:00Z"),
  ],
  "acme/api": [
    row("RESEND_API_KEY", set(1, 0, 1), "Claude", "2026-12-07T11:58:00Z"),
    row("DATABASE_URL", set(1, 1, 1), "You", "2026-12-04T12:00:00Z"),
    row("JWT_SIGNING_SECRET", set(1, 0, 1), "You", "2026-12-01T12:00:00Z"),
    row("CLOUDFLARE_API_TOKEN", set(1, 1, 1), "Extension", "2026-11-30T12:00:00Z"),
  ],
  "acme/web": [
    row("NEXT_PUBLIC_POSTHOG_KEY", set(1, 1, 1), "Extension", "2026-11-20T12:00:00Z"),
    row("CLERK_SECRET_KEY", set(1, 1, 1), "You", "2026-11-18T12:00:00Z"),
  ],
  "acme/workers": [
    row("RESEND_WEBHOOK_SECRET", set(0, 0, 1), "Claude", "2026-11-28T12:00:00Z"),
    row("QUEUE_URL", set(1, 1, 1), "You", "2026-11-12T12:00:00Z"),
  ],
  "acme-admin": [row("ADMIN_SESSION_SECRET", set(1, 1, 1), "You", "2026-10-30T12:00:00Z")],
  harbor: [
    row("RESEND_API_KEY", set(1, 1, 1), "Extension", "2026-11-25T12:00:00Z"),
    row("STRIPE_SECRET_KEY", set(1, 0, 1), "Claude", "2026-11-02T12:00:00Z"),
    row("GOOGLE_CLIENT_ID", set(1, 1, 1), "Claude", "2026-11-02T12:00:00Z"),
  ],
  ledger: [
    row("DATABASE_URL", set(1, 1, 1), "You", "2026-11-01T12:00:00Z"),
    row("CLOUDFLARE_API_TOKEN", set(1, 1, 1), "Codex", "2026-12-07T10:00:00Z"),
    row("A_VERY_LONG_SECRET_NAME_FOR_LAYOUT_TESTS_THAT_KEEPS_GOING_TO_64", set(1, 0, 0), "You", "2026-11-01T12:00:00Z"),
  ],
  portfolio: [],
};

export const HISTORY: Record<string, HistoryEntry[]> = {
  "acme/api:RESEND_API_KEY": [
    { kind: "rotated", by: "Claude", envs: ["Production"], site: "resend.com", at: "2026-12-07T11:58:00Z" },
    { kind: "edited", by: "You", envs: ["Production"], at: "2026-11-20T10:00:00Z" },
    { kind: "captured", by: "Extension", envs: ["Development", "Production"], site: "resend.com", at: "2026-11-02T10:00:00Z" },
  ],
};

export const LAST_USED: Record<string, string> = { "acme/api:RESEND_API_KEY": "2026-12-07T10:00:00Z" };

/** A login as the fake keeps it: the passwords and the code stay inside the fake. */
export interface FakeLogin {
  id: string;
  title: string;
  username: string;
  urls: LoginUrl[];
  /** Every password it has had, newest last. */
  passwords: { value: string; at: string; by: Actor }[];
  otp: { code: string; period: number } | null;
  notes: string;
  folder: string | null;
  favorite: boolean;
  updatedAt: string;
}

const login = (id: string, title: string, username: string, extra: Partial<FakeLogin> = {}): FakeLogin => ({
  id,
  title,
  username,
  urls: [{ url: `https://${id}.com`, rule: "domain" }],
  passwords: [{ value: `harbor-quartz-lantern-${id.length}`, at: "2026-11-12T10:00:00Z", by: "You" }],
  otp: null,
  notes: "",
  folder: "Personal",
  favorite: false,
  updatedAt: "2026-11-12T10:00:00Z",
  ...extra,
});

export const LOGINS: FakeLogin[] = [
  login("github", "GitHub", "devuser", { favorite: true, otp: { code: "482913", period: 30 }, notes: "Recovery codes in Emergency Kit" }),
  login("google", "Google", "dev@example.com"),
  login("cloudflare", "Cloudflare", "dev@example.com", { folder: "Work" }),
  login("resend", "Resend", "dev@example.com", { folder: "Work" }),
  login("vercel", "Vercel", "devuser", { folder: "Work" }),
  login("oldforum", "Old forum", "devuser2019", {
    folder: "Archive",
    urls: [{ url: "https://forum.example.com", rule: "host" }],
    passwords: [{ value: "forum2019", at: "2019-03-02T10:00:00Z", by: "You" }],
  }),
  login("stripe", "Stripe", "dev@example.com", { folder: "Work" }),
  login("discord", "Discord", "devuser"),
];

export const LOGIN_FOLDERS = ["Personal", "Work", "Archive"];

const CLAUDE_EXE = "C:\\Users\\dev\\AppData\\Local\\AnthropicClaude\\claude.exe";
const CODEX_EXE = "C:\\Users\\dev\\AppData\\Roaming\\npm\\node_modules\\@openai\\codex\\bin\\codex.exe";

type TaskSeed = Pick<TaskDetail, "id" | "title" | "destination" | "by" | "status" | "at"> & Partial<TaskDetail>;

const task = (t: TaskSeed): TaskDetail => {
  const [project, env] = t.destination.split(" / ").reduce<[string[], string]>(
    ([p], part, i, all) => (i === all.length - 1 ? [p, part] : [[...p, part], ""]),
    [[], ""],
  );
  return {
    agentName: t.by === "Codex" ? "Codex" : t.by === "Extension" ? "Extension" : "Claude Code",
    kind: "add",
    quote: "",
    names: [t.title.toUpperCase().replace(/[^A-Z0-9]+/g, "_")],
    replaces: [],
    project,
    env: (env.charAt(0).toUpperCase() + env.slice(1)) as TaskDetail["env"],
    site: null,
    program: t.by === "Codex" ? CODEX_EXE : t.by === "Claude" ? CLAUDE_EXE : null,
    resolvedAt: t.status === "needs-you" || t.status === "running" ? null : t.at,
    decidedBy: t.status === "done" ? "you" : t.status === "denied" ? "you" : t.status === "expired" ? "expiry" : null,
    canAlwaysAllow: false,
    fingerprint: null,
    ...t,
  };
};

export const TASKS: TaskDetail[] = [
  task({
    id: "t-stripe",
    title: "STRIPE_SECRET_KEY",
    destination: "harbor / development",
    by: "Claude",
    status: "needs-you",
    at: "2026-12-07T11:57:00Z",
    names: ["STRIPE_SECRET_KEY"],
    site: "stripe.com",
    canAlwaysAllow: true,
    fingerprint: "fp-stripe",
  }),
  task({
    id: "t-resend",
    title: "RESEND_API_KEY",
    destination: "acme / api / development",
    by: "Claude",
    status: "running",
    at: "2026-12-07T11:59:20Z",
    kind: "request",
    site: "resend.com",
    quote: "Get me a Resend key for acme api. Development only.",
  }),
  task({ id: "t-cloudflare", title: "CLOUDFLARE_API_TOKEN", destination: "ledger / production", by: "Codex", status: "done", at: "2026-12-07T10:00:00Z", replaces: ["CLOUDFLARE_API_TOKEN"] }),
  task({ id: "t-sentry", title: "SENTRY_DSN", destination: "acme / production", by: "Claude", status: "done", at: "2026-11-09T12:00:00Z", site: "sentry.io", decidedBy: "rule" }),
  task({ id: "t-google", title: "GOOGLE_CLIENT_ID", destination: "harbor / production", by: "Claude", status: "expired", at: "2026-11-02T12:00:00Z" }),
  task({ id: "t-supabase", title: "SUPABASE_SERVICE_KEY", destination: "orbit / production", by: "Claude", status: "denied", at: "2026-10-26T12:00:00Z" }),
];

export const TASK_COUNTS = { all: 6, "needs-you": 1, running: 1, done: 4 };

export const SETTINGS: Settings = {
  passwordChangedAt: "2026-12-07T09:00:00Z",
  biometricUnlock: true,
  autoLockMinutes: 5,
  lockOnSleep: true,
  clipboardClearSeconds: 30,
  biometricBeforeReveal: false,
  defaultAgent: "Claude Code",
  runCommands: false,
};

export const AGENTS: AgentsView = {
  mcpReady: true,
  agents: [
    { id: "claude-code", name: "Claude Code", program: CLAUDE_EXE, activeAt: "2026-12-07T11:57:00Z" },
    { id: "codex", name: "Codex", program: CODEX_EXE, activeAt: "2026-12-07T10:00:00Z" },
  ],
  alwaysAllowed: [
    { id: "aa-stripe", site: "stripe.com", target: "harbor / development", agent: "Claude Code", program: CLAUDE_EXE, since: "2026-12-07T09:00:00Z", until: "2027-01-06T09:00:00Z" },
    { id: "aa-resend", site: "resend.com", target: "acme / api / development", agent: "Claude Code", program: CLAUDE_EXE, since: "2026-11-20T09:00:00Z", until: "2026-12-20T09:00:00Z" },
  ],
};
