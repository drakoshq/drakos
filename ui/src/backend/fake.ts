// In-memory backend: the browser build and the screen tests run on it. The
// desktop app uses TauriBackend and the real vault.

import * as fx from "./fixtures";
import { SETUP_COMMANDS } from "../lib/setup";
import {
  ENVS,
  type AgentsView,
  type Backend,
  type EnvName,
  type EnvPreview,
  type HistoryEntry,
  type LoginDetail,
  type LoginsView,
  type Profile,
  type ProjectNode,
  type Saved,
  type SearchIndex,
  type SecretDetail,
  type SecretRow,
  type SecretsView,
  type Settings,
  type SetupAgent,
  type TaskDetail,
  type TaskList,
  type UnlockResult,
  type VaultState,
  type WindowApi,
  type Workspace,
} from "./types";

export const FAKE_PASSWORD = "orbit-velvet-lantern-crisp";
export const FAKE_SECRET_KEY = "A3-7KQ2PX-9WMD4R-5TNB8C-H6YV3J-2LXF9G"; // gitleaks:allow (sample key from mockup 03, not a secret)
const NAME = /^[A-Z][A-Z0-9_]*$/;

const clone = <T>(v: T): T => structuredClone(v);
const key = (project: string[]) => project.join("/");
const normKey = (k: string) => k.toUpperCase().replace(/[\s-]/g, "");
const KEY_FORMAT = /^A3[23456789A-HJ-NP-Z]{30}$/;
export const FAKE_VAULT_PATH = "~/Drakos/vault.drakos";

/** Value on a `.env` line, as the fake understands it (no quotes or comments). */
export function valueOnLine(text: string, line: number): string {
  const raw = (text.split(/\r?\n/)[line - 1] ?? "").trim().replace(/^export\s+/, "");
  return raw.slice(raw.indexOf("=") + 1).trim();
}

/** Attach version refs to newest-first history: index counts per environment. */
/** The vault's profile rules (drakos-core `Profile::checked`), plus the UI's leading "@". */
function checkProfile(p: Profile): Profile {
  const fullName = p.fullName.trim();
  const len = [...fullName].length;
  if (len === 0 || len > 64 || /\p{Cc}/u.test(fullName)) throw new Error("Use 1–64 characters");
  const username = p.username.replace(/^@/, "").toLowerCase();
  if (!/^[a-z0-9.-]{2,32}$/.test(username)) throw new Error("Use 2–32 characters: a–z, 0–9, dots and dashes");
  if (p.picture !== null) {
    const data = /^data:image\/(?:png|jpeg|webp);base64,([A-Za-z0-9+/]+=*)$/.exec(p.picture)?.[1];
    if (!data || Math.floor((data.length * 3) / 4) - (data.match(/=/g)?.length ?? 0) > 65_536) {
      throw new Error("Use a PNG, JPEG or WebP under 64 KB");
    }
  }
  return { fullName, username, picture: p.picture };
}

/** A pretend window: remembers whether it's maximised and lists every call for the screen tests. */
function fakeWindow(): WindowApi {
  let maximized = false;
  const listeners = new Set<() => void>();
  const record = (name: string) => {
    const g = globalThis as unknown as { __drakosWindowCalls?: string[] };
    (g.__drakosWindowCalls ??= []).push(name);
  };
  return {
    async minimize() {
      record("minimize");
    },
    async toggleMaximize() {
      record("toggleMaximize");
      maximized = !maximized;
      listeners.forEach((cb) => cb());
    },
    async close() {
      record("close");
    },
    async startDragging() {
      record("startDragging");
    },
    async isMaximized() {
      return maximized;
    },
    onResized(cb) {
      listeners.add(cb);
      return () => void listeners.delete(cb);
    },
  };
}

function withVersions(history: HistoryEntry[]): HistoryEntry[] {
  const totals = Object.fromEntries(ENVS.map((e) => [e, history.filter((h) => h.envs.includes(e)).length])) as Record<EnvName, number>;
  const seen = Object.fromEntries(ENVS.map((e) => [e, 0])) as Record<EnvName, number>;
  return history.map((h) => ({
    ...h,
    versions: h.envs.map((env) => {
      const index = totals[env] - 1 - seen[env]++;
      return { env, index, current: index === totals[env] - 1 };
    }),
  }));
}

function findNode(nodes: ProjectNode[], path: string[]): ProjectNode | undefined {
  let level = nodes;
  let found: ProjectNode | undefined;
  for (const seg of path) {
    found = level.find((n) => n.name === seg);
    if (!found) return undefined;
    level = found.children;
  }
  return found;
}

function checkProjectName(name: string): string {
  const n = name.trim();
  if (!n || n.length > 64 || n.includes("/")) throw new Error("Use 1–64 characters, no /");
  return n;
}

export class FakeBackend implements Backend {
  readonly window = fakeWindow();
  private state: VaultState;
  private readonly now: Date;
  private secretsByPath = clone(fx.SECRETS);
  private logins_ = clone(fx.LOGINS);
  private tasks_ = clone(fx.TASKS);
  private taskCounts = { ...fx.TASK_COUNTS };
  private settings_ = clone(fx.SETTINGS);
  private vaultName = fx.WORKSPACE.vaultName;
  private profile_: Profile | null;
  /** Screen tests: the app's first question never gets an answer (a stalled start). */
  private readonly hang: boolean;
  private agents_ = clone(fx.AGENTS);
  private projects_: ProjectNode[];
  private history_ = clone(fx.HISTORY);
  private needsKey: boolean;
  /** A new vault whose Emergency Kit isn't confirmed yet, as in the app. */
  private kitPending_ = false;
  /** The Kit was saved or the key copied: confirming it is allowed. */
  private keyOut = false;

  constructor(opts: { fresh?: boolean; needsSecretKey?: boolean; empty?: boolean; hang?: boolean; now: Date }) {
    this.state = opts.fresh ? "none" : "locked";
    this.hang = !!opts.hang;
    this.now = opts.now;
    this.needsKey = !!opts.needsSecretKey;
    this.projects_ = opts.empty ? [] : clone(fx.PROJECTS);
    this.profile_ = opts.fresh ? null : { fullName: "Alex Morgan", username: "alex", picture: null };
    if (opts.empty) this.secretsByPath = {};
  }

  async vaultState() {
    if (this.hang) await new Promise<never>(() => {});
    return this.state;
  }

  async needsSecretKey() {
    return this.state === "locked" && this.needsKey;
  }

  async createVault(_password: string) {
    this.state = "unlocked";
    this.kitPending_ = true;
    this.keyOut = false;
    return { secretKey: FAKE_SECRET_KEY };
  }

  async kitPending() {
    return this.kitPending_;
  }

  async kitKey() {
    if (this.state !== "unlocked") throw new Error("locked");
    return this.kitPending_ ? FAKE_SECRET_KEY : null;
  }

  async unlock(password: string, secretKey?: string): Promise<UnlockResult> {
    const typed = secretKey?.trim();
    if (typed) {
      // Like the app: a malformed key is the key's fault; a well-formed wrong one
      // can't be told apart from a wrong password.
      if (!KEY_FORMAT.test(normKey(typed))) return { ok: false, error: "bad-secret-key" };
      if (normKey(typed) !== normKey(FAKE_SECRET_KEY)) return { ok: false, error: "wrong-password" };
    } else if (this.needsKey) {
      return { ok: false, error: "bad-secret-key" };
    }
    if (password !== FAKE_PASSWORD) return { ok: false, error: "wrong-password" };
    this.state = "unlocked";
    this.needsKey = false;
    return { ok: true };
  }

  async lock() {
    this.state = "locked";
  }

  async touch() {}

  async copySecretKey() {
    this.keyOut = true;
    return { clearsInSeconds: this.settings_.clipboardClearSeconds };
  }

  async kitSaved() {
    if (this.kitPending_ && !this.keyOut) throw new Error("Save the Emergency Kit or copy the Secret Key first");
    this.kitPending_ = false;
  }

  async saveEmergencyKit(): Promise<Saved> {
    this.keyOut = true;
    this.kitPending_ = false;
    return "saved";
  }

  async vaultInfo() {
    return { path: FAKE_VAULT_PATH };
  }

  async showVaultFile() {}

  async exportBackup(): Promise<Saved> {
    return "saved";
  }

  async createProject(parent: string[] | null, name: string) {
    const n = checkProjectName(name);
    if (parent && parent.length > 1) throw new Error("Subfolders can't have subfolders");
    const siblings = parent ? findNode(this.projects_, parent)?.children : this.projects_;
    if (!siblings) throw new Error("Not found");
    if (siblings.some((s) => s.name.toLowerCase() === n.toLowerCase())) throw new Error("Name taken");
    siblings.push({ name: n, count: 0, children: [] });
    siblings.sort((a, b) => a.name.toLowerCase().localeCompare(b.name.toLowerCase()));
    this.secretsByPath[key([...(parent ?? []), n])] = [];
  }

  async renameProject(path: string[], name: string) {
    const n = checkProjectName(name);
    const node = findNode(this.projects_, path);
    if (!node) throw new Error("Not found");
    const siblings = path.length > 1 ? findNode(this.projects_, path.slice(0, -1))!.children : this.projects_;
    if (siblings.some((s) => s !== node && s.name.toLowerCase() === n.toLowerCase())) throw new Error("Name taken");
    const from = key(path);
    const to = key([...path.slice(0, -1), n]);
    const moved = (k: string) => k === from || k.startsWith(`${from}/`);
    for (const k of Object.keys(this.secretsByPath)) {
      if (moved(k)) {
        const rows = this.secretsByPath[k]!;
        delete this.secretsByPath[k];
        this.secretsByPath[to + k.slice(from.length)] = rows;
      }
    }
    // History is keyed `path:name`: it moves with the rows.
    for (const id of Object.keys(this.history_)) {
      const at = id.lastIndexOf(":");
      const path = id.slice(0, at);
      if (moved(path)) {
        const entries = this.history_[id]!;
        delete this.history_[id];
        this.history_[to + path.slice(from.length) + id.slice(at)] = entries;
      }
    }
    node.name = n;
  }

  async deleteProject(path: string[]) {
    const node = findNode(this.projects_, path);
    if (!node) throw new Error("Not found");
    if (node.children.length) throw new Error("Delete its subfolders first");
    const siblings = path.length > 1 ? findNode(this.projects_, path.slice(0, -1))!.children : this.projects_;
    siblings.splice(siblings.indexOf(node), 1);
    delete this.secretsByPath[key(path)];
    for (const id of Object.keys(this.history_)) {
      if (id.startsWith(`${key(path)}:`)) delete this.history_[id];
    }
  }

  async passwordStrength(password: string): Promise<0 | 1 | 2 | 3 | 4> {
    const words = password.split(/[\s\-_.]+/).filter((w) => w.length >= 3).length;
    if (password.length < 8) return 0;
    if (words >= 4 || password.length >= 20) return 4;
    if (password.length >= 16) return 3;
    return password.length >= 12 ? 2 : 1;
  }

  async workspace(): Promise<Workspace> {
    return { ...fx.WORKSPACE, vaultName: this.vaultName, projects: clone(this.projects_) };
  }

  async renameVault(name: string) {
    this.vaultName = name;
  }

  private own(project: string[]): SecretRow[] {
    return this.secretsByPath[key(project)] ?? [];
  }

  async secrets(project: string[], _env: EnvName): Promise<SecretsView> {
    const own = this.own(project);
    const parent = project.length > 1 ? project.slice(0, -1) : null;
    const inherited = parent ? this.own(parent) : [];
    const all = [...own, ...inherited];
    const missing = Object.fromEntries(ENVS.map((e) => [e, all.filter((s) => !s.set[e]).length])) as Record<EnvName, number>;
    return {
      path: project,
      own: clone(own),
      inherited: { from: parent ? parent[parent.length - 1]! : null, secrets: clone(inherited) },
      missing,
    };
  }

  async secretDetail(project: string[], name: string): Promise<SecretDetail> {
    const view = await this.secrets(project, "Production");
    const row = [...view.own, ...view.inherited.secrets].find((s) => s.name === name);
    if (!row) throw new Error("No such secret");
    const id = `${key(project)}:${name}`;
    return {
      name,
      path: project,
      set: row.set,
      lastUsedAt: fx.LAST_USED[id] ?? null,
      history: withVersions(this.history(project, name, row)),
    };
  }

  private history(project: string[], name: string, row: SecretRow): HistoryEntry[] {
    const id = `${key(project)}:${name}`;
    return (this.history_[id] ??= [{ kind: "added", by: row.by, envs: ENVS.filter((e) => row.set[e]), at: row.updatedAt }]);
  }

  async setSecret(project: string[], name: string, env: EnvName, _value: string) {
    const row = this.own(project).find((r) => r.name === name);
    if (!row) throw new Error("Not found");
    const history = this.history(project, name, row);
    const at = this.now.toISOString();
    history.unshift({ kind: row.set[env] ? "edited" : "added", by: "You", envs: [env], at });
    row.set[env] = true;
    row.by = "You";
    row.updatedAt = at;
  }

  async deleteSecret(project: string[], name: string) {
    const rows = this.own(project);
    const i = rows.findIndex((r) => r.name === name);
    if (i < 0) throw new Error("Not found");
    rows.splice(i, 1);
    // A secret made again later starts its own history.
    delete this.history_[`${key(project)}:${name}`];
  }

  async restoreVersion(project: string[], name: string, env: EnvName, index: number) {
    const row = this.own(project).find((r) => r.name === name);
    if (!row) throw new Error("Not found");
    const count = this.history(project, name, row).filter((h) => h.envs.includes(env)).length;
    if (index < 0 || index >= count) throw new Error("Not found");
    const at = this.now.toISOString();
    this.history(project, name, row).unshift({ kind: "edited", by: "You", envs: [env], at });
    row.by = "You";
    row.updatedAt = at;
  }

  async addEnv(project: string[], env: EnvName, text: string) {
    const preview = await this.previewEnv(text, project, env);
    if (preview.errors.length) throw new Error("Fix the lines with errors first");
    if (!preview.entries.length) throw new Error("No value");
    await this.addSecrets(project, env, preview.entries.map((e) => ({ name: e.name, value: valueOnLine(text, e.line) })));
    return preview.entries.length;
  }

  async reveal(_project: string[], name: string, env: EnvName) {
    return `${name.toLowerCase()}_${env.toLowerCase()}_example`;
  }

  async copySecret(_project: string[], _name: string, _env: EnvName) {
    return { clearsInSeconds: this.settings_.clipboardClearSeconds };
  }

  async previewEnv(text: string, project: string[], env: EnvName): Promise<EnvPreview> {
    const existing = new Set(this.own(project).filter((s) => s.set[env]).map((s) => s.name));
    const seen = new Set<string>();
    const out: EnvPreview = { entries: [], errors: [] };
    text.split(/\r?\n/).forEach((raw, i) => {
      const line = i + 1;
      const s = raw.trim().replace(/^export\s+/, "");
      if (!s || s.startsWith("#")) return;
      const eq = s.indexOf("=");
      const name = (eq < 0 ? s : s.slice(0, eq)).trim();
      if (!NAME.test(name)) return void out.errors.push({ line, message: `Line ${line}: use A–Z, 0–9 and _` });
      if (eq < 0 || !s.slice(eq + 1).trim()) return void out.errors.push({ line, message: `Line ${line} has no value` });
      if (seen.has(name)) return void out.errors.push({ line, message: `Line ${line} repeats ${name}` });
      seen.add(name);
      out.entries.push({ line, name, status: existing.has(name) ? "replaces" : "new" });
    });
    return out;
  }

  async addSecrets(project: string[], env: EnvName, entries: { name: string; value: string }[]) {
    const rows = (this.secretsByPath[key(project)] ??= []);
    const at = this.now.toISOString();
    for (const { name } of entries) {
      const found = rows.find((r) => r.name === name);
      if (found) {
        // Read (or seed) the history before changing the row, then record this write.
        this.history(project, name, found).unshift({ kind: found.set[env] ? "rotated" : "added", by: "You", envs: [env], at });
        found.set[env] = true;
        found.by = "You";
        found.updatedAt = at;
      } else {
        rows.push({ name, set: { Development: false, Staging: false, Production: false, [env]: true }, by: "You", updatedAt: at });
      }
    }
  }

  async searchIndex(): Promise<SearchIndex> {
    return {
      secrets: Object.entries(this.secretsByPath).flatMap(([path, rows]) =>
        rows.map((r) => ({ name: r.name, path: path.split("/"), set: { ...r.set } })),
      ),
      logins: this.logins_.map((l) => ({ id: l.id, title: l.title, host: l.host, username: l.username })),
    };
  }

  async logins(): Promise<LoginsView> {
    return {
      logins: this.logins_.map(({ id, title, username, tile, favorite, weak, folder }) => ({ id, title, username, tile, favorite, weak, folder })),
      counts: { ...fx.LOGIN_COUNTS },
      folders: clone(fx.LOGIN_FOLDERS),
    };
  }

  async login(id: string): Promise<LoginDetail> {
    const l = this.logins_.find((x) => x.id === id);
    if (!l) throw new Error("No such login");
    return clone(l);
  }

  async tasks(): Promise<TaskList> {
    return {
      tasks: this.tasks_.map(({ id, title, destination, by, agentName, status, at }) => ({ id, title, destination, by, agentName, status, at })),
      counts: { ...this.taskCounts },
    };
  }

  async task(id: string): Promise<TaskDetail> {
    const t = this.tasks_.find((x) => x.id === id);
    if (!t) throw new Error("No such task");
    return clone(t);
  }

  /** The vault's rules: approve needs the card's fingerprint; a capture request can only be cancelled. */
  async decideTask(id: string, decision: "approve" | "deny", alwaysAllow: boolean, fingerprint: string | null) {
    const t = this.tasks_.find((x) => x.id === id);
    if (!t || (t.status !== "needs-you" && t.status !== "running")) throw new Error("Not found");
    if (decision === "approve") {
      if (t.kind !== "add") throw new Error("Nothing to approve yet");
      if (fingerprint !== t.fingerprint) throw new Error("This request changed. Check it again");
    }
    const from = t.status;
    t.status = decision === "approve" ? "done" : "denied";
    t.decidedBy = "you";
    t.resolvedAt = this.now.toISOString();
    t.fingerprint = null;
    t.canAlwaysAllow = false;
    this.taskCounts[from] -= 1;
    this.taskCounts.done += 1;
    if (decision === "approve" && alwaysAllow && t.site && t.program) {
      this.agents_.alwaysAllowed.unshift({
        id: `aa-${id}`,
        site: t.site,
        target: t.project.join(" / "),
        agent: t.agentName,
        program: t.program,
        since: this.now.toISOString(),
      });
    }
  }

  async profile() {
    if (this.state !== "unlocked") throw new Error("locked");
    return this.profile_ && { ...this.profile_ };
  }

  async setProfile(p: Profile) {
    if (this.state !== "unlocked") throw new Error("locked");
    this.profile_ = checkProfile(p);
  }

  async settings(): Promise<Settings> {
    return { ...this.settings_ };
  }

  async updateSetting<K extends keyof Settings>(k: K, v: Settings[K]) {
    this.settings_[k] = v;
  }

  async agents(): Promise<AgentsView> {
    return clone(this.agents_);
  }

  async removeAlwaysAllowed(id: string) {
    this.agents_.alwaysAllowed = this.agents_.alwaysAllowed.filter((a) => a.id !== id);
  }

  async copySetupCommand(agent: SetupAgent) {
    return SETUP_COMMANDS[agent];
  }
}
