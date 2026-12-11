export type ActivityFilter = "all" | "needs-you" | "running" | "done";
export type SettingsPage = "profile" | "general" | "security" | "agents" | "appearance" | "shortcuts";

export type Route =
  | { name: "unlock" }
  | { name: "create" }
  | { name: "kit" }
  | { name: "secrets"; project: string[] }
  | { name: "logins"; loginId?: string }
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
      if (rest.length === 0) return { name: "logins" };
      return rest.length === 1 ? { name: "logins", loginId: rest[0]! } : null;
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

const join = (parts: string[]) => "#/" + parts.map(encodeURIComponent).join("/");

export function toHash(r: Route): string {
  switch (r.name) {
    case "unlock":
    case "create":
    case "kit":
      return join([r.name]);
    case "secrets":
      return join(["secrets", ...r.project]);
    case "logins":
      return join(r.loginId ? ["logins", r.loginId] : ["logins"]);
    case "activity":
      return join(r.filter === "all" ? ["activity"] : ["activity", r.filter]);
    case "task":
      return join(["task", r.taskId]);
    case "settings":
      return join(["settings", r.page]);
  }
}
