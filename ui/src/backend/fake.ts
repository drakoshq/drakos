// In-memory backend for step 0: the screens, Playwright and the desktop app all
// run on it until step 1 adds the real vault.

import * as fx from "./fixtures";
import {
  ENVS,
  type AgentsView,
  type Backend,
  type EnvName,
  type EnvPreview,
  type LoginDetail,
  type LoginsView,
  type SearchIndex,
  type SecretDetail,
  type SecretRow,
  type SecretsView,
  type Settings,
  type TaskDetail,
  type TaskList,
  type VaultState,
  type Workspace,
} from "./types";

export const FAKE_PASSWORD = "orbit-velvet-lantern-crisp";
export const FAKE_SECRET_KEY = "A3-7KQ2PX-9WMD4R-5TNB8C-H6YV3J-2LXF9G"; // gitleaks:allow (sample key from mockup 03, not a secret)
export const SETUP_COMMAND = "claude mcp add drakos -- drakos mcp";
const NAME = /^[A-Z][A-Z0-9_]*$/;

const clone = <T>(v: T): T => structuredClone(v);
const key = (project: string[]) => project.join("/");

export class FakeBackend implements Backend {
  private state: VaultState;
  private readonly now: Date;
  private secretsByPath = clone(fx.SECRETS);
  private logins_ = clone(fx.LOGINS);
  private tasks_ = clone(fx.TASKS);
  private taskCounts = { ...fx.TASK_COUNTS };
  private settings_ = clone(fx.SETTINGS);
  private vaultName = fx.WORKSPACE.vaultName;
  private agents_ = clone(fx.AGENTS);

  constructor(opts: { fresh?: boolean; now: Date }) {
    this.state = opts.fresh ? "none" : "locked";
    this.now = opts.now;
  }

  async vaultState() {
    return this.state;
  }

  async createVault(_password: string) {
    this.state = "unlocked";
    return { secretKey: FAKE_SECRET_KEY };
  }

  async unlock(password: string) {
    if (password !== FAKE_PASSWORD) return { ok: false as const, error: "wrong-password" as const };
    this.state = "unlocked";
    return { ok: true as const };
  }

  async lock() {
    this.state = "locked";
  }

  async passwordStrength(password: string): Promise<0 | 1 | 2 | 3 | 4> {
    const words = password.split(/[\s\-_.]+/).filter((w) => w.length >= 3).length;
    if (password.length < 8) return 0;
    if (words >= 4 || password.length >= 20) return 4;
    if (password.length >= 16) return 3;
    return password.length >= 12 ? 2 : 1;
  }

  async workspace(): Promise<Workspace> {
    return { ...fx.WORKSPACE, vaultName: this.vaultName, projects: clone(fx.PROJECTS) };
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
      history: clone(fx.HISTORY[id]) ?? [{ kind: "added", by: row.by, envs: ENVS.filter((e) => row.set[e]), at: row.updatedAt }],
    };
  }

  async reveal(_project: string[], name: string, env: EnvName) {
    return `${name.toLowerCase()}_${env.toLowerCase()}_example`;
  }

  async copySecret(_project: string[], _name: string, _env: EnvName) {
    return { clearsInSeconds: this.settings_.clipboardClearSeconds };
  }

  async previewEnv(text: string, project: string[], _env: EnvName): Promise<EnvPreview> {
    const existing = new Set(this.own(project).map((s) => s.name));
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
      tasks: this.tasks_.map(({ id, title, destination, by, status, at }) => ({ id, title, destination, by, status, at })),
      counts: { ...this.taskCounts },
    };
  }

  async task(id: string): Promise<TaskDetail> {
    const t = this.tasks_.find((x) => x.id === id);
    if (!t) throw new Error("No such task");
    return clone(t);
  }

  async decideTask(id: string, decision: "approve" | "deny", alwaysAllow: boolean) {
    const t = this.tasks_.find((x) => x.id === id);
    if (!t || t.status !== "needs-you") return;
    t.status = decision === "approve" ? "done" : "denied";
    t.decision = decision === "approve" ? "approved" : "denied";
    this.taskCounts["needs-you"] -= 1;
    this.taskCounts.done += 1;
    if (decision === "approve" && alwaysAllow && t.approval) {
      this.agents_.alwaysAllowed.unshift({
        id: `aa-${id}`,
        site: t.approval.site,
        target: t.approval.project,
        agent: t.agentName,
        since: this.now.toISOString(),
      });
    }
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

  async copySetupCommand() {
    return SETUP_COMMAND;
  }
}
