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
  type LoginField,
  type LoginInput,
  type LoginOtp,
  type LoginSummary,
  type LoginUrl,
  type LoginsView,
  type PasswordOptions,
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

// ---- Logins: the vault's rules (drakos-core `model/logins.rs`), in short ----

const LABEL = /^(?!-)[a-z0-9-]{1,63}(?<!-)$/;

/** `github.com/login` → `https://github.com/login`, or the vault's error. */
export function normalizeUrl(raw: string): string {
  const bad = () => new Error("Use a web address like github.com");
  const t = raw.trim();
  if (t.length > 2048 || !/^[\x21-\x7e]+$/.test(t)) throw bad();
  let scheme = "https";
  let rest = t;
  const sep = t.indexOf("://");
  if (sep >= 0) {
    scheme = t.slice(0, sep).toLowerCase();
    rest = t.slice(sep + 3);
  } else if (/^[^:/?#]*:(?!\d)/.test(t)) {
    throw bad();
  }
  if (scheme !== "https" && scheme !== "http") throw bad();
  const end = rest.search(/[/?#]/);
  const auth = end < 0 ? rest : rest.slice(0, end);
  const tail = end < 0 ? "" : rest.slice(end);
  if (/[@[\]]/.test(auth)) throw bad();
  // Everything after the first colon is the port: "443:123" is refused, as in the vault.
  const colon = auth.indexOf(":");
  const rawHost = colon < 0 ? auth : auth.slice(0, colon);
  const port = colon < 0 ? undefined : auth.slice(colon + 1);
  if (port !== undefined && (!/^\d+$/.test(port) || +port < 1 || +port > 65535)) throw bad();
  const host = rawHost.replace(/\.$/, "").toLowerCase();
  if (!host || host.length > 253 || !host.split(".").every((l) => LABEL.test(l))) throw bad();
  return `${scheme}://${host}${port !== undefined ? `:${+port}` : ""}${tail}`;
}

const hostOf = (url: string) => url.replace(/^[a-z]+:\/\//, "").split(/[/?#:]/)[0] ?? "";

/** The fake's stand-in for zxcvbn, with the login's own words counting against it. */
function fakeScore(password: string, inputs: string[]): number {
  const lower = password.toLowerCase();
  if (inputs.some((i) => i && lower.includes(i.toLowerCase()))) return 0;
  if (password.length >= 16) return 4;
  return password.length >= 12 ? 3 : 1;
}

function checkTotp(key: string): { code: string; period: number } {
  const k = key.trim();
  const link = /^otpauth:\/\/totp\/[^?]*\?(.*)$/i.exec(k);
  const params = link ? new URLSearchParams(link[1]) : null;
  const secret = params ? (params.get("secret") ?? "") : k;
  const clean = secret.replace(/[\s-]/g, "").toUpperCase().replace(/=+$/, "");
  if (!/^[A-Z2-7]{16,}$/.test(clean)) throw new Error("Use the setup key or an otpauth:// link");
  // A link's digits and period, as the vault keeps them (6 and 30 if absent).
  const digits = Number(params?.get("digits") ?? 6);
  const period = Number(params?.get("period") ?? 30);
  if (![6, 7, 8].includes(digits) || !Number.isInteger(period) || period < 1 || period > 300) {
    throw new Error("Use the setup key or an otpauth:// link");
  }
  return { code: "13579024".slice(0, digits), period };
}

const CHARSETS = {
  lowercase: "abcdefghijklmnopqrstuvwxyz",
  uppercase: "ABCDEFGHIJKLMNOPQRSTUVWXYZ",
  digits: "0123456789",
  symbols: "!#$%&()*+,-./:;<=>?@[]^_{|}~",
} as const;

function randomBelow(n: number): number {
  const zone = 2 ** 32 - (2 ** 32 % n);
  const buf = new Uint32Array(1);
  for (;;) {
    crypto.getRandomValues(buf);
    if (buf[0]! < zone) return buf[0]! % n;
  }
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
  private loginFolders = [...fx.LOGIN_FOLDERS];
  private loginSeq = 0;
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
  /** The seeded vault's password, or the one a new vault was made with. */
  private password = FAKE_PASSWORD;
  /** Values saved in this session, newest first, per `path:name:env`. Fixture
   *  secrets without one reveal a synthetic example. */
  private values = new Map<string, string[]>();
  /** Fixture sidebar counts stand for more demo data than the rows here; a
   *  project's count moves with the secrets added or removed since. */
  private readonly baseRows: Record<string, number>;

  constructor(opts: { fresh?: boolean; needsSecretKey?: boolean; empty?: boolean; hang?: boolean; now: Date }) {
    this.state = opts.fresh ? "none" : "locked";
    this.hang = !!opts.hang;
    this.now = opts.now;
    this.needsKey = !!opts.needsSecretKey;
    this.projects_ = opts.empty ? [] : clone(fx.PROJECTS);
    this.profile_ = opts.fresh ? null : { fullName: "Alex Morgan", username: "alex", picture: null };
    if (opts.empty) this.secretsByPath = {};
    this.baseRows = Object.fromEntries(Object.entries(this.secretsByPath).map(([p, rows]) => [p, rows.length]));
  }

  async vaultState() {
    if (this.hang) await new Promise<never>(() => {});
    return this.state;
  }

  async needsSecretKey() {
    return this.state === "locked" && this.needsKey;
  }

  async createVault(password: string) {
    this.password = password;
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
    if (password !== this.password) return { ok: false, error: "wrong-password" };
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
    // Exactly this project's histories: `acme:` must not take `acme:b`'s.
    for (const id of Object.keys(this.history_)) {
      if (id.slice(0, id.lastIndexOf(":")) === key(path)) delete this.history_[id];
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
    // Counts include subfolders' secrets, as in the vault.
    const counted = (nodes: ProjectNode[], parent: string[]): ProjectNode[] =>
      nodes.map((n) => {
        const path = [...parent, n.name];
        const children = counted(n.children, path);
        const delta = (this.secretsByPath[key(path)]?.length ?? 0) - (this.baseRows[key(path)] ?? 0);
        const childDelta = children.reduce((sum, c, i) => sum + c.count - n.children[i]!.count, 0);
        return { ...n, count: Math.max(0, n.count + delta + childDelta), children };
      });
    return { ...fx.WORKSPACE, vaultName: this.vaultName, projects: counted(clone(this.projects_), []) };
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
    // A name the child has itself overrides the parent's.
    const mine = new Set(own.map((s) => s.name));
    const inherited = parent ? this.own(parent).filter((s) => !mine.has(s.name)) : [];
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
    const ownRow = view.own.find((s) => s.name === name);
    const row = ownRow ?? view.inherited.secrets.find((s) => s.name === name);
    if (!row) throw new Error("No such secret");
    // An inherited secret's history is its owner's.
    const owner = ownRow ? project : project.slice(0, -1);
    const id = `${key(owner)}:${name}`;
    return {
      name,
      path: project,
      set: row.set,
      lastUsedAt: fx.LAST_USED[id] ?? null,
      history: withVersions(this.history(owner, name, row)),
    };
  }

  private history(project: string[], name: string, row: SecretRow): HistoryEntry[] {
    const id = `${key(project)}:${name}`;
    return (this.history_[id] ??= [{ kind: "added", by: row.by, envs: ENVS.filter((e) => row.set[e]), at: row.updatedAt }]);
  }

  /** Record a value written now (newest first), seeding the version before it. */
  private saveValue(project: string[], name: string, env: EnvName, value: string, hadValue: boolean) {
    const id = `${key(project)}:${name}:${env}`;
    const list = this.values.get(id) ?? (hadValue ? [`${name.toLowerCase()}_${env.toLowerCase()}_example`] : []);
    this.values.set(id, [value, ...list]);
  }

  async setSecret(project: string[], name: string, env: EnvName, value: string) {
    const row = this.own(project).find((r) => r.name === name);
    if (!row) throw new Error("Not found");
    this.saveValue(project, name, env, value, row.set[env]);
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
    // A secret made again later starts its own history and values.
    delete this.history_[`${key(project)}:${name}`];
    for (const env of ENVS) this.values.delete(`${key(project)}:${name}:${env}`);
  }

  async restoreVersion(project: string[], name: string, env: EnvName, index: number) {
    const row = this.own(project).find((r) => r.name === name);
    if (!row) throw new Error("Not found");
    const count = this.history(project, name, row).filter((h) => h.envs.includes(env)).length;
    if (index < 0 || index >= count) throw new Error("Not found");
    // Version `index` counts from the oldest; values are kept newest first.
    const id = `${key(project)}:${name}:${env}`;
    const list = this.values.get(id);
    if (list) {
      const old = list[count - 1 - index] ?? list[list.length - 1]!;
      this.values.set(id, [old, ...list]);
    }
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

  async reveal(project: string[], name: string, env: EnvName) {
    // What was saved here (or in the parent, for an inherited secret).
    const own = this.own(project).some((r) => r.name === name);
    const owner = own || project.length < 2 ? project : project.slice(0, -1);
    const saved = this.values.get(`${key(owner)}:${name}:${env}`)?.[0];
    return saved ?? `${name.toLowerCase()}_${env.toLowerCase()}_example`;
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
      // Quotes as in the vault's parser: a quoted value must close, with
      // nothing but a comment after it.
      const v = s.slice(eq + 1).trim();
      const q = v[0];
      if (q === '"' || q === "'") {
        const close = v.indexOf(q, 1);
        if (close < 0) return void out.errors.push({ line, message: `Line ${line}: missing closing quote` });
        const after = v.slice(close + 1).trim();
        if (after && !after.startsWith("#")) return void out.errors.push({ line, message: `Line ${line}: text after the closing quote` });
      }
      if (seen.has(name)) return void out.errors.push({ line, message: `Line ${line} repeats ${name}` });
      seen.add(name);
      out.entries.push({ line, name, status: existing.has(name) ? "replaces" : "new" });
    });
    return out;
  }

  async addSecrets(project: string[], env: EnvName, entries: { name: string; value: string }[]) {
    const rows = (this.secretsByPath[key(project)] ??= []);
    const at = this.now.toISOString();
    for (const { name, value } of entries) {
      const found = rows.find((r) => r.name === name);
      this.saveValue(project, name, env, value, !!found?.set[env]);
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
      logins: this.logins_.map((l) => ({ id: l.id, title: l.title, host: hostOf(l.urls[0]?.url ?? ""), username: l.username })),
    };
  }

  private summary(l: fx.FakeLogin): LoginSummary {
    const host = hostOf(l.urls[0]?.url ?? "");
    const pw = l.passwords[l.passwords.length - 1];
    const weak = !!pw && fakeScore(pw.value, [l.title, l.username, host]) < 3;
    const tile = ([...l.title].find((c) => /[\p{L}\p{N}]/u.test(c)) ?? "?").toUpperCase();
    return { id: l.id, title: l.title, username: l.username, host, tile, favorite: l.favorite, weak, folder: l.folder };
  }

  private findLogin(id: string): fx.FakeLogin {
    const l = this.logins_.find((x) => x.id === id);
    if (!l) throw new Error("Not found");
    return l;
  }

  async logins(): Promise<LoginsView> {
    const logins = this.logins_
      .map((l) => this.summary(l))
      .sort((a, b) => +b.favorite - +a.favorite || a.title.toLowerCase().localeCompare(b.title.toLowerCase()) || a.id.localeCompare(b.id));
    return {
      logins,
      counts: { all: logins.length, favorites: logins.filter((l) => l.favorite).length, weak: logins.filter((l) => l.weak).length },
      folders: this.loginFolders
        .map((name) => ({ name, count: this.logins_.filter((l) => l.folder === name).length }))
        .sort((a, b) => a.name.toLowerCase().localeCompare(b.name.toLowerCase())),
    };
  }

  async login(id: string): Promise<LoginDetail> {
    const l = this.findLogin(id);
    const last = l.passwords.length - 1;
    return {
      ...this.summary(l),
      urls: clone(l.urls),
      hasPassword: last >= 0,
      otp: l.otp && (await this.loginOtp(id)),
      notes: l.notes,
      updatedAt: l.updatedAt,
      history: l.passwords.map((p, index) => ({ index, at: p.at, by: p.by, current: index === last })).reverse(),
    };
  }

  async revealLogin(id: string) {
    const pw = this.findLogin(id).passwords.at(-1);
    if (!pw) throw new Error("Not found");
    return pw.value;
  }

  async loginOtp(id: string): Promise<LoginOtp> {
    const otp = this.findLogin(id).otp;
    if (!otp) throw new Error("Not found");
    const now = Math.floor(Date.now() / 1000);
    return { code: otp.code, period: otp.period, secondsLeft: otp.period - (now % otp.period) };
  }

  async copyLogin(id: string, field: LoginField) {
    const l = this.findLogin(id);
    if (field === "password" && !l.passwords.length) throw new Error("Not found");
    if (field === "otp" && !l.otp) throw new Error("Not found");
    if (field === "username" && !l.username) throw new Error("No value");
    const g = globalThis as unknown as { __drakosCopied?: string[] };
    (g.__drakosCopied ??= []).push(`${id}:${field}`);
    return { clearsInSeconds: this.settings_.clipboardClearSeconds };
  }

  /** The vault's checks, in its order; returns the clean fields. */
  private checkLogin(i: LoginInput) {
    const urls: LoginUrl[] = i.urls.filter((u) => u.url.trim()).map((u) => ({ url: normalizeUrl(u.url), rule: u.rule }));
    if (urls.length > 16) throw new Error("Up to 16 websites");
    const title = i.title.trim() || hostOf(urls[0]?.url ?? "");
    if (!title || [...title].length > 64) throw new Error("Use 1–64 characters");
    if ([...i.username].length > 256) throw new Error("Username too long");
    if ([...i.notes].length > 10_000) throw new Error("Notes too long");
    if (i.password && i.password.length > 65_536) throw new Error("Value too long");
    const folder = i.folder?.trim() || null;
    if (folder && !this.loginFolders.includes(folder)) throw new Error("Not found");
    const otp = i.totp.kind === "set" ? checkTotp(i.totp.key) : undefined;
    return { title, urls, username: i.username.trim(), password: i.password || null, notes: i.notes, folder, otp };
  }

  async createLogin(i: LoginInput) {
    const c = this.checkLogin(i);
    const at = this.now.toISOString();
    const id = `login-${++this.loginSeq}`;
    this.logins_.push({
      id,
      title: c.title,
      username: c.username,
      urls: c.urls,
      passwords: c.password ? [{ value: c.password, at, by: "You" }] : [],
      otp: c.otp ?? null,
      notes: c.notes,
      folder: c.folder,
      favorite: false,
      updatedAt: at,
    });
    return id;
  }

  async updateLogin(id: string, i: LoginInput) {
    const l = this.findLogin(id);
    const c = this.checkLogin(i);
    const at = this.now.toISOString();
    Object.assign(l, { title: c.title, username: c.username, urls: c.urls, notes: c.notes, folder: c.folder, updatedAt: at });
    if (i.totp.kind === "remove") l.otp = null;
    if (c.otp) l.otp = c.otp;
    if (c.password && c.password !== l.passwords.at(-1)?.value) l.passwords.push({ value: c.password, at, by: "You" });
  }

  async deleteLogin(id: string) {
    this.findLogin(id);
    this.logins_ = this.logins_.filter((l) => l.id !== id);
  }

  async setLoginFavorite(id: string, favorite: boolean) {
    this.findLogin(id).favorite = favorite;
  }

  async restoreLoginPassword(id: string, index: number) {
    const l = this.findLogin(id);
    const old = l.passwords[index];
    if (!old) throw new Error("Not found");
    const at = this.now.toISOString();
    l.passwords.push({ value: old.value, at, by: "You" });
    l.updatedAt = at;
  }

  async openLoginUrl(id: string, index: number) {
    const url = this.findLogin(id).urls[index];
    if (!url) throw new Error("Not found");
    const g = globalThis as unknown as { __drakosOpened?: string[] };
    (g.__drakosOpened ??= []).push(url.url);
  }

  async generatePassword(o: PasswordOptions) {
    if (!Number.isInteger(o.length) || o.length < 8 || o.length > 128) throw new Error("Use 8–128 characters");
    const sets = (Object.keys(CHARSETS) as (keyof typeof CHARSETS)[]).filter((k) => o[k]).map((k) => CHARSETS[k]);
    if (!sets.length) throw new Error("Pick at least one kind of character");
    const all = sets.join("");
    const out = sets.map((s) => s[randomBelow(s.length)]!);
    while (out.length < o.length) out.push(all[randomBelow(all.length)]!);
    for (let i = out.length - 1; i > 0; i--) {
      const j = randomBelow(i + 1);
      [out[i], out[j]] = [out[j]!, out[i]!];
    }
    return out.join("");
  }

  async createLoginFolder(name: string) {
    const n = checkProjectName(name);
    if (this.loginFolders.some((f) => f.toLowerCase() === n.toLowerCase())) throw new Error("Name taken");
    this.loginFolders.push(n);
  }

  async renameLoginFolder(name: string, to: string) {
    const n = checkProjectName(to);
    const i = this.loginFolders.indexOf(name);
    if (i < 0) throw new Error("Not found");
    if (this.loginFolders.some((f, j) => j !== i && f.toLowerCase() === n.toLowerCase())) throw new Error("Name taken");
    this.loginFolders[i] = n;
    for (const l of this.logins_) if (l.folder === name) l.folder = n;
  }

  async deleteLoginFolder(name: string) {
    if (!this.loginFolders.includes(name)) throw new Error("Not found");
    this.loginFolders = this.loginFolders.filter((f) => f !== name);
    for (const l of this.logins_) if (l.folder === name) l.folder = null;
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
    // Like the vault: the secret is saved first, and only an approval saves it.
    if (decision === "approve") {
      await this.addSecrets(
        t.project,
        t.env,
        t.names.map((name) => ({ name, value: `agent-${name.toLowerCase()}` })),
      );
    }
    const from = t.status;
    t.status = decision === "approve" ? "done" : "denied";
    t.decidedBy = "you";
    t.resolvedAt = this.now.toISOString();
    t.fingerprint = null;
    t.canAlwaysAllow = false;
    this.taskCounts[from] -= 1;
    this.taskCounts.done += 1;
    const site = t.site;
    const program = t.program;
    const exists = this.agents_.alwaysAllowed.some(
      (r) => r.site === site && r.target === t.destination && r.agent === t.agentName && r.program === program && new Date(r.until) > this.now,
    );
    if (decision === "approve" && alwaysAllow && site && program && !exists) {
      this.agents_.alwaysAllowed.unshift({
        id: `aa-${id}`,
        site,
        target: t.destination,
        agent: t.agentName,
        program,
        since: this.now.toISOString(),
        until: new Date(this.now.getTime() + 30 * 86_400_000).toISOString(),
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
