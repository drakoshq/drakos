import { expect, test } from "vitest";
import { parseRoute, toHash, type Route } from "../../src/lib/routes";

test.each([
  ["#/unlock", { name: "unlock" }],
  ["#/create", { name: "create" }],
  ["#/kit", { name: "kit" }],
  ["#/secrets/acme/api", { name: "secrets", project: ["acme", "api"] }],
  ["#/logins", { name: "logins" }],
  ["#/logins/github", { name: "logins", loginId: "github" }],
  ["#/logins/favorites", { name: "logins", filter: { kind: "favorites" } }],
  ["#/logins/weak/oldforum", { name: "logins", filter: { kind: "weak" }, loginId: "oldforum" }],
  ["#/logins/folder/Work", { name: "logins", filter: { kind: "folder", name: "Work" } }],
  ["#/logins/folder/My%20stuff/github", { name: "logins", filter: { kind: "folder", name: "My stuff" }, loginId: "github" }],
  ["#/activity", { name: "activity", filter: "all" }],
  ["#/activity/needs-you", { name: "activity", filter: "needs-you" }],
  ["#/task/t-stripe", { name: "task", taskId: "t-stripe" }],
  ["#/settings/profile", { name: "settings", page: "profile" }],
  ["#/settings/agents", { name: "settings", page: "agents" }],
  ["#/settings/general", { name: "settings", page: "general" }],
  ["#/settings/appearance", { name: "settings", page: "appearance" }],
  ["#/settings/shortcuts", { name: "settings", page: "shortcuts" }],
])("parses %s", (hash, route) => {
  expect(parseRoute(hash)).toEqual(route);
  expect(toHash(route as Route)).toBe(hash);
});

test("unknown routes are null", () => {
  for (const h of ["", "#/", "#/nope", "#/settings/extension", "#/activity/bogus", "#/secrets", "#/task", "#/logins/folder", "#/logins/a/b", "#/logins/weak/a/b"]) {
    expect(parseRoute(h)).toBeNull();
  }
});

test("path segments are decoded and encoded", () => {
  expect(parseRoute("#/secrets/my%20app")).toEqual({ name: "secrets", project: ["my app"] });
  expect(toHash({ name: "secrets", project: ["my app"] })).toBe("#/secrets/my%20app");
});

test("malformed escapes are null, not a crash", () => {
  expect(parseRoute("#/secrets/%E0%A4%A")).toBeNull();
});

test("#/settings alone means general", () => {
  expect(parseRoute("#/settings")).toEqual({ name: "settings", page: "general" });
});
