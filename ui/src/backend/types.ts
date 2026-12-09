// The UI's only bridge to the app. Step 0 uses FakeBackend; step 1 adds a
// Tauri-command implementation of this same interface.

export type EnvName = "Development" | "Staging" | "Production";
export const ENVS: EnvName[] = ["Development", "Staging", "Production"];

export type VaultState = "none" | "locked" | "unlocked";
export type Actor = "Claude" | "Codex" | "You" | "Extension";
export type EnvSet = Record<EnvName, boolean>;

export interface ProjectNode {
  name: string;
  count: number;
  children: ProjectNode[];
}

export interface Workspace {
  name: string;
  vaultName: string;
  lockedAt: string;
  projects: ProjectNode[];
}

export interface SecretRow {
  name: string;
  set: EnvSet;
  by: Actor;
  updatedAt: string;
}

export interface SecretsView {
  path: string[];
  own: SecretRow[];
  inherited: { from: string | null; secrets: SecretRow[] };
  missing: Record<EnvName, number>;
}

export interface HistoryEntry {
  kind: "rotated" | "edited" | "captured" | "added";
  by: Actor;
  envs: EnvName[];
  site?: string;
  at: string;
}

export interface SecretDetail {
  name: string;
  path: string[];
  set: EnvSet;
  lastUsedAt: string | null;
  history: HistoryEntry[];
}

export interface EnvPreview {
  entries: { line: number; name: string; status: "new" | "replaces" }[];
  errors: { line: number; message: string }[];
}

export interface LoginSummary {
  id: string;
  title: string;
  username: string;
  tile: string;
  favorite: boolean;
  weak: boolean;
  folder: string;
}

export interface LoginDetail extends LoginSummary {
  host: string;
  otp: { code: string; period: number } | null;
  notes: string;
  updatedAt: string;
}

export interface LoginsView {
  logins: LoginSummary[];
  counts: { all: number; favorites: number; weak: number };
  folders: { name: string; count: number }[];
}

export type TaskStatus = "needs-you" | "running" | "done" | "denied";

export interface TaskSummary {
  id: string;
  title: string;
  destination: string;
  by: Actor;
  status: TaskStatus;
  at: string;
}

export interface TaskStep {
  state: "done" | "waiting" | "todo";
  title: string;
  sub: string;
  action?: string;
}

export interface TaskDetail extends TaskSummary {
  agentName: string;
  quote: string;
  steps: TaskStep[];
  approval: { names: string[]; to: string; from: string; site: string; project: string } | null;
  decision: "approved" | "denied" | null;
}

export interface TaskList {
  tasks: TaskSummary[];
  counts: { all: number; "needs-you": number; running: number; done: number };
}

export interface Settings {
  passwordChangedAt: string;
  biometricUnlock: boolean;
  autoLockMinutes: number;
  lockOnSleep: boolean;
  clipboardClearSeconds: number;
  biometricBeforeReveal: boolean;
  defaultAgent: string;
  runCommands: boolean;
}

export interface AgentsView {
  mcpReady: boolean;
  agents: { id: string; name: string; activeAt: string }[];
  alwaysAllowed: { id: string; site: string; target: string; agent: string; since: string }[];
}

export interface SearchIndex {
  secrets: { name: string; path: string[]; set: EnvSet }[];
  logins: { id: string; title: string; host: string; username: string }[];
}

export interface Backend {
  vaultState(): Promise<VaultState>;
  createVault(password: string): Promise<{ secretKey: string }>;
  unlock(password: string): Promise<{ ok: true } | { ok: false; error: "wrong-password" }>;
  lock(): Promise<void>;
  passwordStrength(password: string): Promise<0 | 1 | 2 | 3 | 4>;

  workspace(): Promise<Workspace>;
  renameVault(name: string): Promise<void>;
  secrets(project: string[], env: EnvName): Promise<SecretsView>;
  secretDetail(project: string[], name: string): Promise<SecretDetail>;
  reveal(project: string[], name: string, env: EnvName): Promise<string>;
  copySecret(project: string[], name: string, env: EnvName): Promise<{ clearsInSeconds: number }>;
  previewEnv(text: string, project: string[], env: EnvName): Promise<EnvPreview>;
  addSecrets(project: string[], env: EnvName, entries: { name: string; value: string }[]): Promise<void>;
  searchIndex(): Promise<SearchIndex>;

  logins(): Promise<LoginsView>;
  login(id: string): Promise<LoginDetail>;

  tasks(): Promise<TaskList>;
  task(id: string): Promise<TaskDetail>;
  decideTask(id: string, decision: "approve" | "deny", alwaysAllow: boolean): Promise<void>;

  settings(): Promise<Settings>;
  updateSetting<K extends keyof Settings>(key: K, value: Settings[K]): Promise<void>;
  agents(): Promise<AgentsView>;
  removeAlwaysAllowed(id: string): Promise<void>;
  copySetupCommand(): Promise<string>;
}
