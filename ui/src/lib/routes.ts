export type ActivityFilter = "all" | "needs-you" | "running" | "done";
/** Which logins the list shows. No filter: all of them. */
export type LoginFilter = { kind: "favorites" } | { kind: "weak" } | { kind: "folder"; name: string };
export type SettingsPage = "profile" | "general" | "security" | "agents" | "appearance" | "shortcuts";

export type Route =
  | { name: "unlock" }
  | { name: "create" }
  | { name: "kit" }
  | { name: "secrets"; project: string[] }
  | { name: "logins"; filter?: LoginFilter; loginId?: string }
  | { name: "activity"; filter: ActivityFilter }
  | { name: "task"; taskId: string }
  | { name: "settings"; page: SettingsPage };

const FILTERS: ActivityFilter[] = ["needs-you", "running", "done"];
const PAGES: SettingsPage[] = ["profile", "general", "security", "agents", "appearance", "shortcuts"];

export function parseRoute(hash: string): Route | null {
  if (!hash.startsWith("#/")) return null;
  let parts: string[];
  try {
    parts = hash.slice(2).split("/").filter(Boolean).map(decodeURIComponent);
  } catch {
    return null;
  }
  const [head, ...rest] = parts;
  switch (head) {
    case "unlock":
    case "create":
    case "kit":
      return rest.length === 0 ? { name: head } : null;
    case "secrets":
      return rest.length > 0 ? { name: "secrets", project: rest } : null;
    case "logins":
      return parseLogins(rest);
    case "activity":
      if (rest.length === 0) return { name: "activity", filter: "all" };
      return rest.length === 1 && FILTERS.includes(rest[0] as ActivityFilter)
        ? { name: "activity", filter: rest[0] as ActivityFilter }
        : null;
    case "task":
      return rest.length === 1 ? { name: "task", taskId: rest[0]! } : null;
    case "settings":
      if (rest.length === 0) return { name: "settings", page: "general" };
      return rest.length === 1 && PAGES.includes(rest[0] as SettingsPage)
        ? { name: "settings", page: rest[0] as SettingsPage }
        : null;
    default:
      return null;
  }
}

/** `[]`, `[id]`, `[favorites|weak, id?]` or `[folder, name, id?]`. */
function parseLogins(rest: string[]): Route | null {
  const [a, b, c] = rest;
  const withId = (filter: LoginFilter | undefined, id: string | undefined, max: number): Route | null =>
    rest.length > max ? null : { name: "logins", ...(filter && { filter }), ...(id !== undefined && { loginId: id }) };
  if (a === undefined) return { name: "logins" };
  if (a === "favorites" || a === "weak") return withId({ kind: a }, b, 2);
  if (a === "folder") return b === undefined ? null : withId({ kind: "folder", name: b }, c, 3);
  return withId(undefined, a, 1);
}

const join = (parts: string[]) => "#/" + parts.map(encodeURIComponent).join("/");

export function toHash(r: Route): string {
  switch (r.name) {
    case "unlock":
    case "create":
    case "kit":
      return join([r.name]);
    case "secrets":
      return join(["secrets", ...r.project]);
    case "logins": {
      const f = r.filter;
      const head = !f ? [] : f.kind === "folder" ? ["folder", f.name] : [f.kind];
      return join(["logins", ...head, ...(r.loginId ? [r.loginId] : [])]);
    }
    case "activity":
      return join(r.filter === "all" ? ["activity"] : ["activity", r.filter]);
    case "task":
      return join(["task", r.taskId]);
    case "settings":
      return join(["settings", r.page]);
  }
}
