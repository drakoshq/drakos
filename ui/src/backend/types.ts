// The UI's only bridge to the app: TauriBackend in the desktop app (the real
// vault), FakeBackend in the browser build and the screen tests.

export type EnvName = "Development" | "Staging" | "Production";
export const ENVS: EnvName[] = ["Development", "Staging", "Production"];

export type VaultState = "none" | "locked" | "unlocked";
/** "Agent": an MCP agent other than Claude Code or Codex. */
export type Actor = "Claude" | "Codex" | "You" | "Extension" | "Agent";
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

/** A stored version a history row stands for, so it can be restored. */
export interface VersionRef {
  env: EnvName;
  index: number;
  /** The environment's value right now. */
  current: boolean;
}

export interface HistoryEntry {
  kind: "rotated" | "edited" | "captured" | "added";
  by: Actor;
  envs: EnvName[];
  site?: string;
  at: string;
  versions?: VersionRef[];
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

/** How a website matches a page for autofill: its registrable domain, or the exact host. */
export type MatchRule = "domain" | "host";

export interface LoginUrl {
  url: string;
  rule: MatchRule;
}

/** A login in a list: never its password or one-time-code key. */
export interface LoginSummary {
  id: string;
  title: string;
  username: string;
  /** The first website's host ("" when it has none). */
  host: string;
  tile: string;
  favorite: boolean;
  weak: boolean;
  folder: string | null;
}

export interface LoginOtp {
  code: string;
  period: number;
  secondsLeft: number;
}

/** One stored password, newest first. */
export interface PasswordVersion {
  index: number;
  at: string;
  by: Actor;
  current: boolean;
}

export interface LoginDetail extends LoginSummary {
  urls: LoginUrl[];
  hasPassword: boolean;
  otp: LoginOtp | null;
  notes: string;
  updatedAt: string;
  history: PasswordVersion[];
}

export interface LoginsView {
  logins: LoginSummary[];
  counts: { all: number; favorites: number; weak: number };
  folders: { name: string; count: number }[];
}

/** What a save does to the one-time code. The key is never read back. */
export type TotpInput = { kind: "keep" } | { kind: "remove" } | { kind: "set"; key: string };

/** A login as the add and edit dialogs send it. `password: null` keeps the current one. */
export interface LoginInput {
  title: string;
  urls: LoginUrl[];
  username: string;
  password: string | null;
  totp: TotpInput;
  notes: string;
  folder: string | null;
}

export interface PasswordOptions {
  length: number;
  lowercase: boolean;
  uppercase: boolean;
  digits: boolean;
  symbols: boolean;
}

export type LoginField = "username" | "password" | "otp";

export type TaskStatus = "needs-you" | "running" | "done" | "denied" | "expired";

export interface TaskSummary {
  id: string;
  title: string;
  destination: string;
  by: Actor;
  /** The name the agent gave. Self-reported, not verified. */
  agentName: string;
  status: TaskStatus;
  at: string;
}

export interface TaskDetail extends TaskSummary {
  /** "add": add_secret, carries one sealed value. "request": request_secret, waits for the extension. */
  kind: "add" | "request";
  /** The agent's own words: untrusted, shown for context only. */
  quote: string;
  names: string[];
  /** Names that would replace a value (or override an inherited one). */
  replaces: string[];
  project: string[];
  env: EnvName;
  site: string | null;
  /** The program the OS says started `drakos mcp` (verified, unlike the name). */
  program: string | null;
  resolvedAt: string | null;
  decidedBy: "you" | "rule" | "expiry" | null;
  canAlwaysAllow: boolean;
  /** What the approval card shows; approving needs it back. Null once answered. */
  fingerprint: string | null;
}

export interface TaskList {
  tasks: TaskSummary[];
  counts: { all: number; "needs-you": number; running: number; done: number };
}

/** The vault owner, shown in the sidebar. `picture` is a data URL. */
export interface Profile {
  fullName: string;
  username: string;
  picture: string | null;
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
  agents: { id: string; name: string; program: string | null; activeAt: string }[];
  /** "Always allow" rules: one site, agent and program, one project and environment, until they expire. */
  alwaysAllowed: { id: string; site: string; target: string; agent: string; program: string; since: string; until: string }[];
}

/** Agents with a known setup command. */
export type SetupAgent = "Claude Code" | "Codex";

export interface SearchIndex {
  secrets: { name: string; path: string[]; set: EnvSet }[];
  logins: { id: string; title: string; host: string; username: string }[];
}

export type UnlockResult = { ok: true } | { ok: false; error: "wrong-password" | "bad-secret-key" };
export type Saved = "saved" | "cancelled";

/** Methods reject with an Error whose message is a few words for the user ("Name taken"). */
/** The app window, for our own title bar buttons. */
export interface WindowApi {
  minimize(): Promise<void>;
  toggleMaximize(): Promise<void>;
  /** Hands the pointer to the system to move the window (call while the button is held). */
  startDragging(): Promise<void>;
  /** Asks to close: the app decides whether that hides, quits or shows the Emergency Kit. */
  close(): Promise<void>;
  isMaximized(): Promise<boolean>;
  /** Calls back whenever the window's size changes. Returns the unsubscribe. */
  onResized(cb: () => void): () => void;
}

export interface Backend {
  readonly window: WindowApi;
  vaultState(): Promise<VaultState>;
  /** Locked, and this device's keychain doesn't hold the Secret Key. */
  needsSecretKey(): Promise<boolean>;
  createVault(password: string): Promise<{ secretKey: string }>;
  unlock(password: string, secretKey?: string): Promise<UnlockResult>;
  lock(): Promise<void>;
  /** The user is active: postpones auto-lock. */
  touch(): Promise<void>;
  passwordStrength(password: string): Promise<0 | 1 | 2 | 3 | 4>;
  copySecretKey(): Promise<{ clearsInSeconds: number }>;
  /** The user saved the Emergency Kit: auto-lock may resume. Rejects until the Kit was saved or the key copied. */
  kitSaved(): Promise<void>;
  /** A new vault's Emergency Kit isn't confirmed yet: show it again after unlock. */
  kitPending(): Promise<boolean>;
  /** The pending Kit's Secret Key (unlocked only), or null when nothing is pending. */
  kitKey(): Promise<string | null>;
  saveEmergencyKit(): Promise<Saved>;

  workspace(): Promise<Workspace>;
  renameVault(name: string): Promise<void>;
  vaultInfo(): Promise<{ path: string }>;
  showVaultFile(): Promise<void>;
  exportBackup(): Promise<Saved>;

  createProject(parent: string[] | null, name: string): Promise<void>;
  renameProject(path: string[], name: string): Promise<void>;
  /** Deletes its secrets too. Refuses while it has subfolders. */
  deleteProject(path: string[]): Promise<void>;

  secrets(project: string[], env: EnvName): Promise<SecretsView>;
  secretDetail(project: string[], name: string): Promise<SecretDetail>;
  reveal(project: string[], name: string, env: EnvName): Promise<string>;
  copySecret(project: string[], name: string, env: EnvName): Promise<{ clearsInSeconds: number }>;
  previewEnv(text: string, project: string[], env: EnvName): Promise<EnvPreview>;
  addSecrets(project: string[], env: EnvName, entries: { name: string; value: string }[]): Promise<void>;
  /** Paste .env: parsed by the app, all or nothing. Returns how many were added. */
  addEnv(project: string[], env: EnvName, text: string): Promise<number>;
  /** Replace one value; the old one stays in history. */
  setSecret(project: string[], name: string, env: EnvName, value: string): Promise<void>;
  deleteSecret(project: string[], name: string): Promise<void>;
  /** Appends a copy of an old version; history is never rewritten. */
  restoreVersion(project: string[], name: string, env: EnvName, index: number): Promise<void>;
  searchIndex(): Promise<SearchIndex>;

  logins(): Promise<LoginsView>;
  login(id: string): Promise<LoginDetail>;
  /** The only way a login's password reaches the screen. */
  revealLogin(id: string): Promise<string>;
  loginOtp(id: string): Promise<LoginOtp>;
  /** Copied by the app: kept out of clipboard history, cleared on schedule. */
  copyLogin(id: string, field: LoginField): Promise<{ clearsInSeconds: number }>;
  /** Returns the new login's id. */
  createLogin(input: LoginInput): Promise<string>;
  /** A new password is kept in history with the old ones. */
  updateLogin(id: string, input: LoginInput): Promise<void>;
  deleteLogin(id: string): Promise<void>;
  setLoginFavorite(id: string, favorite: boolean): Promise<void>;
  /** Appends a copy of an old password; history is never rewritten. */
  restoreLoginPassword(id: string, index: number): Promise<void>;
  /** Opens the login's `index`th website in the browser. */
  openLoginUrl(id: string, index: number): Promise<void>;
  generatePassword(options: PasswordOptions): Promise<string>;
  createLoginFolder(name: string): Promise<void>;
  renameLoginFolder(name: string, to: string): Promise<void>;
  /** Its logins stay, in no folder. */
  deleteLoginFolder(name: string): Promise<void>;

  tasks(): Promise<TaskList>;
  task(id: string): Promise<TaskDetail>;
  /** Approving needs the fingerprint the card showed; it rejects ("This request changed…") if the request changed since. */
  decideTask(id: string, decision: "approve" | "deny", alwaysAllow: boolean, fingerprint: string | null): Promise<void>;

  profile(): Promise<Profile | null>;
  /** Saves the whole profile. Rejects with the vault's message when a field is invalid. */
  setProfile(p: Profile): Promise<void>;
  settings(): Promise<Settings>;
  updateSetting<K extends keyof Settings>(key: K, value: Settings[K]): Promise<void>;
  agents(): Promise<AgentsView>;
  removeAlwaysAllowed(id: string): Promise<void>;
  copySetupCommand(agent: SetupAgent): Promise<string>;
}
