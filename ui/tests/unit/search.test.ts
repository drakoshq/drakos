import { beforeAll, expect, test } from "vitest";
import { FakeBackend } from "../../src/backend/fake";
import type { SearchIndex } from "../../src/backend/types";
import { searchAll } from "../../src/lib/search";

let index: SearchIndex;
const ctx = { defaultAgent: "Claude Code", path: ["acme", "api"] };

beforeAll(async () => {
  index = await new FakeBackend({ now: new Date("2026-12-07T12:00:00Z") }).searchIndex();
});

test("resend groups", () => {
  const r = searchAll("resend", index, ctx);
  expect(r.secrets.map((h) => `${h.title} ${h.sub}`)).toEqual([
    "RESEND_API_KEY acme / api",
    "RESEND_API_KEY harbor",
    "RESEND_WEBHOOK_SECRET acme / workers",
  ]);
  expect(r.secrets[0]!.ranges).toEqual([[0, 6]]);
  expect(r.logins.map((h) => `${h.title} ${h.sub}`)).toEqual(["resend.com dev@example.com"]);
  expect(r.logins[0]!.ranges).toEqual([[0, 6]]);
  expect(r.actions.map((h) => `${h.title} ${h.sub}`)).toEqual(["Request a staging Resend key via Claude Code · acme / api"]);
  expect(r.actions[0]!.ranges).toEqual([[18, 24]]);
});

test("matching is case-insensitive and mid-word", () => {
  const r = searchAll("webhook", index, ctx);
  expect(r.secrets[0]!.title).toBe("RESEND_WEBHOOK_SECRET");
  expect(r.secrets[0]!.ranges).toEqual([[7, 14]]);
});

test("prefix matches sort first", () => {
  const r = searchAll("data", index, ctx);
  expect(r.secrets.every((h) => h.title.startsWith("DATABASE"))).toBe(true);
  const k = searchAll("key", index, ctx).secrets.map((h) => h.title);
  expect(k.length).toBeGreaterThan(0);
});

test("empty query", () => {
  expect(searchAll("", index, ctx)).toEqual({ secrets: [], logins: [], actions: [] });
  expect(searchAll("   ", index, ctx)).toEqual({ secrets: [], logins: [], actions: [] });
});

test("caps groups at 5", () => {
  expect(searchAll("_", index, ctx).secrets).toHaveLength(5);
});

test("no action for unknown providers or short queries", () => {
  expect(searchAll("zzz", index, ctx).actions).toEqual([]);
  expect(searchAll("re", index, ctx).actions).toEqual([]);
});
