import type { EnvSet, SearchIndex } from "../backend/types";

export interface Hit {
  id: string;
  title: string;
  sub: string;
  /** Matched spans in `title`, as [start, end). */
  ranges: [number, number][];
}

export interface SecretHit extends Hit {
  path: string[];
  name: string;
  set: EnvSet;
}

export interface LoginHit extends Hit {
  loginId: string;
}

export interface SearchResults {
  secrets: SecretHit[];
  logins: LoginHit[];
  actions: Hit[];
}

export interface SearchContext {
  defaultAgent: string;
  path: string[];
}

const MAX = 5;
// Providers the agent can be asked to fetch a key from (step 0: request text only).
const PROVIDERS = ["resend", "stripe", "github", "cloudflare"];

function match(text: string, q: string): [number, number][] | null {
  const i = text.toLowerCase().indexOf(q);
  return i < 0 ? null : [[i, i + q.length]];
}

function rank<T extends Hit>(hits: T[]): T[] {
  return hits
    .sort((a, b) => {
      const pa = a.ranges[0]?.[0] === 0 ? 0 : 1;
      const pb = b.ranges[0]?.[0] === 0 ? 0 : 1;
      return pa - pb || a.title.localeCompare(b.title) || a.sub.localeCompare(b.sub);
    })
    .slice(0, MAX);
}

export function searchAll(query: string, index: SearchIndex, ctx: SearchContext): SearchResults {
  const q = query.trim().toLowerCase();
  if (!q) return { secrets: [], logins: [], actions: [] };

  const secrets: SecretHit[] = [];
  for (const s of index.secrets) {
    const ranges = match(s.name, q);
    if (ranges) secrets.push({ id: `${s.path.join("/")}:${s.name}`, title: s.name, sub: s.path.join(" / "), ranges, path: s.path, name: s.name, set: s.set });
  }

  const logins: LoginHit[] = [];
  for (const l of index.logins) {
    // Shown by its website (or its title when it has none); titles and usernames match too.
    const shown = l.host || l.title;
    const ranges = match(shown, q) ?? (match(l.title, q) || match(l.username, q) ? [] : null);
    if (ranges) logins.push({ id: `login:${l.id}`, title: shown, sub: l.username, ranges, loginId: l.id });
  }

  const actions: Hit[] = [];
  const provider = q.length >= 3 ? PROVIDERS.find((p) => p.startsWith(q)) : undefined;
  if (provider) {
    const name = provider[0]!.toUpperCase() + provider.slice(1);
    const title = `Request a staging ${name} key`;
    const start = title.indexOf(name);
    actions.push({ id: `action:${provider}`, title, sub: `via ${ctx.defaultAgent} · ${ctx.path.join(" / ")}`, ranges: [[start, start + q.length]] });
  }

  return { secrets: rank(secrets), logins: rank(logins), actions };
}
