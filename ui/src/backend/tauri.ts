// The desktop app's backend: every call is an allow-listed Tauri command over
// the real vault. Logins arrive in a later step, so they're empty here.

import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { SETUP_COMMANDS } from "../lib/setup";
import type {
  AgentsView,
  Backend,
  EnvName,
  EnvPreview,
  LoginDetail,
  LoginsView,
  Saved,
  SearchIndex,
  SetupAgent,
  SecretDetail,
  SecretsView,
  Profile,
  WindowApi,
  Settings,
  TaskDetail,
  TaskList,
  UnlockResult,
  VaultState,
  Workspace,
} from "./types";

/** Commands reject with a short message; make it an Error the screens can show. */
async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(cmd, args);
  } catch (e) {
    throw new Error(typeof e === "string" ? e : "Something went wrong");
  }
}

const tauriWindow: WindowApi = {
  minimize: () => getCurrentWindow().minimize(),
  toggleMaximize: () => getCurrentWindow().toggleMaximize(),
  startDragging: () => getCurrentWindow().startDragging(),
  close: () => getCurrentWindow().close(),
  isMaximized: () => getCurrentWindow().isMaximized(),
  onResized(cb) {
    const off = getCurrentWindow().onResized(() => cb());
    return () => void off.then((f) => f());
  },
};

export class TauriBackend implements Backend {
  readonly window = tauriWindow;

  async vaultState() {
    return (await call<{ state: VaultState }>("vault_state")).state;
  }

  async needsSecretKey() {
    return (await call<{ needsSecretKey: boolean }>("vault_state")).needsSecretKey;
  }

  createVault(password: string) {
    return call<{ secretKey: string }>("vault_create", { password });
  }

  unlock(password: string, secretKey?: string) {
    return call<UnlockResult>("vault_unlock", { password, secretKey: secretKey || null });
  }

  lock() {
    return call<void>("vault_lock");
  }

  touch() {
    return call<void>("vault_touch");
  }

  passwordStrength(password: string) {
    return call<0 | 1 | 2 | 3 | 4>("password_strength", { password });
  }

  copySecretKey() {
    return call<{ clearsInSeconds: number }>("copy_secret_key");
  }

  kitSaved() {
    return call<void>("kit_saved");
  }

  async kitPending() {
    return (await call<{ kitPending: boolean }>("vault_state")).kitPending;
  }

  kitKey() {
    return call<string | null>("kit_key");
  }

  saveEmergencyKit() {
    return call<Saved>("save_emergency_kit");
  }

  workspace() {
    return call<Workspace>("workspace");
  }

  renameVault(name: string) {
    return call<void>("rename_vault", { name });
  }

  vaultInfo() {
    return call<{ path: string }>("vault_info");
  }

  showVaultFile() {
    return call<void>("show_vault_file");
  }

  exportBackup() {
    return call<Saved>("export_backup");
  }

  createProject(parent: string[] | null, name: string) {
    return call<void>("create_project", { parent, name });
  }

  renameProject(path: string[], name: string) {
    return call<void>("rename_project", { path, name });
  }

  deleteProject(path: string[]) {
    return call<void>("delete_project", { path });
  }

  secrets(project: string[], env: EnvName) {
    return call<SecretsView>("secrets", { project, env });
  }

  secretDetail(project: string[], name: string) {
    return call<SecretDetail>("secret_detail", { project, name });
  }

  reveal(project: string[], name: string, env: EnvName) {
    return call<string>("reveal", { project, name, env });
  }

  copySecret(project: string[], name: string, env: EnvName) {
    return call<{ clearsInSeconds: number }>("copy_secret", { project, name, env });
  }

  previewEnv(text: string, project: string[], env: EnvName) {
    return call<EnvPreview>("preview_env", { text, project, env });
  }

  addSecrets(project: string[], env: EnvName, entries: { name: string; value: string }[]) {
    return call<void>("add_secrets", { project, env, entries });
  }

  addEnv(project: string[], env: EnvName, text: string) {
    return call<number>("add_env", { project, env, text });
  }

  setSecret(project: string[], name: string, env: EnvName, value: string) {
    return call<void>("set_secret", { project, name, env, value });
  }

  deleteSecret(project: string[], name: string) {
    return call<void>("delete_secret", { project, name });
  }

  restoreVersion(project: string[], name: string, env: EnvName, index: number) {
    return call<void>("restore_version", { project, name, env, index });
  }

  async searchIndex(): Promise<SearchIndex> {
    return { secrets: await call<SearchIndex["secrets"]>("search_index"), logins: [] };
  }

  async logins(): Promise<LoginsView> {
    return { logins: [], counts: { all: 0, favorites: 0, weak: 0 }, folders: [] };
  }

  async login(_id: string): Promise<LoginDetail> {
    throw new Error("Not found");
  }

  tasks() {
    return call<TaskList>("tasks");
  }

  task(id: string) {
    return call<TaskDetail>("task", { id });
  }

  decideTask(id: string, decision: "approve" | "deny", alwaysAllow: boolean, fingerprint: string | null) {
    return call<void>("decide_task", { id, decision, alwaysAllow, fingerprint });
  }

  profile() {
    return call<Profile | null>("profile");
  }

  setProfile(p: Profile) {
    const picture = p.picture === null ? null : p.picture.slice(p.picture.indexOf(",") + 1);
    return call<void>("set_profile", { profile: { ...p, picture } });
  }

  settings() {
    return call<Settings>("settings");
  }

  updateSetting<K extends keyof Settings>(key: K, value: Settings[K]) {
    return call<void>("update_setting", { key, value });
  }

  agents() {
    return call<AgentsView>("agents");
  }

  removeAlwaysAllowed(id: string) {
    return call<void>("remove_rule", { id });
  }

  async copySetupCommand(agent: SetupAgent) {
    return SETUP_COMMANDS[agent];
  }
}
