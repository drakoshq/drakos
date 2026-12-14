import { expect, test } from "vitest";
import { FakeBackend, FAKE_PASSWORD } from "../../src/backend/fake";

const fake = (fresh = false) => new FakeBackend({ fresh, now: new Date("2026-12-07T12:00:00Z") });

test("a fresh fake has no vault", async () => {
  expect(await fake(true).vaultState()).toBe("none");
  expect(await fake().vaultState()).toBe("locked");
});

test("unlock rejects a wrong password", async () => {
  expect(await fake().unlock("nope")).toEqual({ ok: false, error: "wrong-password" });
});

test("unlock accepts the fake password, lock locks again", async () => {
  const f = fake();
  expect(await f.unlock(FAKE_PASSWORD)).toEqual({ ok: true });
  expect(await f.vaultState()).toBe("unlocked");
  await f.lock();
  expect(await f.vaultState()).toBe("locked");
});

test("createVault returns the secret key and unlocks", async () => {
  const f = fake(true);
  expect(await f.createVault(FAKE_PASSWORD)).toEqual({ secretKey: "A3-7KQ2PX-9WMD4R-5TNB8C-H6YV3J-2LXF9G" }); // gitleaks:allow (sample key from mockup 03, not a secret)
  expect(await f.vaultState()).toBe("unlocked");
});

test("api shows own and inherited secrets", async () => {
  const v = await fake().secrets(["acme", "api"], "Production");
  expect(v.own.map((s) => s.name)).toEqual(["RESEND_API_KEY", "DATABASE_URL", "JWT_SIGNING_SECRET", "CLOUDFLARE_API_TOKEN"]);
  expect(v.inherited.from).toBe("acme");
  expect(v.inherited.secrets.map((s) => s.name)).toEqual(["NEXT_PUBLIC_URL", "SENTRY_DSN"]);
  expect(v.missing.Staging).toBe(2);
  expect(v.missing.Production).toBe(0);
});

test("previewEnv matches mockup 06", async () => {
  const p = await fake().previewEnv("STRIPE_SECRET_KEY=a\nSTRIPE_WEBHOOK_SECRET=b\n# payments\nDATABASE_URL=c\nFEATURE_FLAGS", ["acme", "api"], "Production");
  expect(p.entries).toEqual([
    { line: 1, name: "STRIPE_SECRET_KEY", status: "new" },
    { line: 2, name: "STRIPE_WEBHOOK_SECRET", status: "new" },
    { line: 4, name: "DATABASE_URL", status: "replaces" },
  ]);
  expect(p.errors).toEqual([{ line: 5, message: "Line 5 has no value" }]);
});

test("previewEnv rejects bad names", async () => {
  const p = await fake().previewEnv("lower=x", ["acme", "api"], "Production");
  expect(p.errors[0]?.message).toBe("Line 1: use A–Z, 0–9 and _");
});

test("previewEnv ignores blank lines and export prefixes", async () => {
  const p = await fake().previewEnv("\nexport NEW_KEY=1\n\n", ["acme", "api"], "Production");
  expect(p.entries).toEqual([{ line: 2, name: "NEW_KEY", status: "new" }]);
  expect(p.errors).toEqual([]);
});

test("addSecrets adds rows", async () => {
  const f = fake();
  await f.addSecrets(["acme", "api"], "Production", [{ name: "NEW_KEY", value: "x" }]);
  const v = await f.secrets(["acme", "api"], "Production");
  expect(v.own.map((s) => s.name)).toContain("NEW_KEY");
});

test("copySecret clears in 30 s and setup command is fixed", async () => {
  expect(await fake().copySecret(["acme", "api"], "RESEND_API_KEY", "Production")).toEqual({ clearsInSeconds: 30 });
  expect(await fake().copySetupCommand("Claude Code")).toBe("claude mcp add drakos -- drakos mcp");
  expect(await fake().copySetupCommand("Codex")).toBe("codex mcp add drakos -- drakos mcp");
});

test("approving needs the card's fingerprint", async () => {
  const f = fake();
  await expect(f.decideTask("t-stripe", "approve", false, "stale")).rejects.toThrow("This request changed. Check it again");
  const t = await f.task("t-stripe");
  await f.decideTask("t-stripe", "approve", true, t.fingerprint);
  const done = await f.task("t-stripe");
  expect(done.status).toBe("done");
  expect(done.fingerprint).toBeNull();
  expect((await f.tasks()).counts["needs-you"]).toBe(0);
  // The fixture already has this rule: approving with "always allow" adds no second one.
  const rules = (await f.agents()).alwaysAllowed.filter((r) => r.site === "stripe.com");
  expect(rules.map((r) => [r.target, r.agent])).toEqual([["harbor / development", "Claude Code"]]);
  // And the approved secret was saved.
  const saved = (await f.secrets(["harbor"], "Development")).own.find((s) => s.name === "STRIPE_SECRET_KEY");
  expect(saved?.set.Development).toBe(true);
  await expect(f.decideTask("t-stripe", "deny", false, null)).rejects.toThrow("Not found");
});

test("a capture request can be cancelled but not approved", async () => {
  const f = fake();
  await expect(f.decideTask("t-resend", "approve", false, null)).rejects.toThrow("Nothing to approve yet");
  await f.decideTask("t-resend", "deny", false, null);
  expect((await f.task("t-resend")).status).toBe("denied");
  expect((await f.tasks()).counts.running).toBe(0);
});

test("previewEnv replaces only where the secret has a value in that environment", async () => {
  const f = fake();
  const own = (await f.secrets(["acme", "api"], "Staging")).own;
  const gap = own.find((s) => !s.set.Staging && s.set.Production)!;
  expect(gap).toBeTruthy();
  const status = async (env: "Staging" | "Production") => (await f.previewEnv(`${gap.name}=x`, ["acme", "api"], env)).entries[0]?.status;
  expect(await status("Production")).toBe("replaces");
  expect(await status("Staging")).toBe("new");
});

test("history moves with a renamed project and goes with a deleted secret", async () => {
  const f = fake();
  await f.setSecret(["acme", "api"], "RESEND_API_KEY", "Production", "v2");
  const before = (await f.secretDetail(["acme", "api"], "RESEND_API_KEY")).history.length;
  await f.renameProject(["acme"], "acme2");
  expect((await f.secretDetail(["acme2", "api"], "RESEND_API_KEY")).history.length).toBe(before);
  await f.deleteSecret(["acme2", "api"], "RESEND_API_KEY");
  await f.addSecrets(["acme2", "api"], "Production", [{ name: "RESEND_API_KEY", value: "new" }]);
  expect((await f.secretDetail(["acme2", "api"], "RESEND_API_KEY")).history).toHaveLength(1);
});

test("a pasted replacement is recorded in history", async () => {
  const f = fake();
  const before = (await f.secretDetail(["acme", "api"], "DATABASE_URL")).history.length;
  await f.addEnv(["acme", "api"], "Production", "DATABASE_URL=postgres://new");
  const h = (await f.secretDetail(["acme", "api"], "DATABASE_URL")).history;
  expect(h).toHaveLength(before + 1);
  expect(h[0]).toMatchObject({ kind: "rotated", envs: ["Production"] });
});

test("the Emergency Kit can't be confirmed until it's saved or the key copied", async () => {
  const f = fake(true);
  await f.createVault(FAKE_PASSWORD);
  expect(await f.kitPending()).toBe(true);
  expect(await f.kitKey()).toMatch(/^A3-/);
  await expect(f.kitSaved()).rejects.toThrow("Save the Emergency Kit or copy the Secret Key first");
  await f.copySecretKey();
  await f.kitSaved();
  expect(await f.kitPending()).toBe(false);
  expect(await f.kitKey()).toBeNull();
});

test("fake profile: seeded, normalised and validated like the vault", async () => {
  const f = fake();
  await f.unlock(FAKE_PASSWORD);
  expect(await f.profile()).toEqual({ fullName: "Alex Morgan", username: "alex", picture: null });
  await f.setProfile({ fullName: "  Sam  ", username: "@Sam.K", picture: null });
  expect(await f.profile()).toEqual({ fullName: "Sam", username: "sam.k", picture: null });
  await expect(f.setProfile({ fullName: "Sam", username: "a", picture: null })).rejects.toThrow("Use 2–32 characters: a–z, 0–9, dots and dashes");
  await expect(f.setProfile({ fullName: "Sam", username: "sam_k", picture: null })).rejects.toThrow("Use 2–32 characters: a–z, 0–9, dots and dashes");
  await expect(f.setProfile({ fullName: " ", username: "sam", picture: null })).rejects.toThrow("Use 1–64 characters");
  await expect(f.setProfile({ fullName: "x".repeat(65), username: "sam", picture: null })).rejects.toThrow("Use 1–64 characters");
  await expect(f.setProfile({ fullName: "Sam", username: "sam", picture: "data:image/gif;base64,R0lGOD" })).rejects.toThrow("Use a PNG, JPEG or WebP under 64 KB");
});

test("a fresh fake has no profile", async () => {
  const f = fake(true);
  await f.createVault(FAKE_PASSWORD);
  expect(await f.profile()).toBeNull();
});

test("a new vault unlocks with the password it was made with", async () => {
  const f = fake(true);
  await f.createVault("my own long passphrase 42");
  await f.lock();
  expect(await f.unlock(FAKE_PASSWORD)).toEqual({ ok: false, error: "wrong-password" });
  expect(await f.unlock("my own long passphrase 42")).toEqual({ ok: true });
});

test("reveal shows the value saved, and a restore brings the old one back", async () => {
  const f = fake();
  await f.unlock(FAKE_PASSWORD);
  await f.addSecrets(["ledger"], "Development", [{ name: "NEW_TOKEN", value: "first" }]);
  expect(await f.reveal(["ledger"], "NEW_TOKEN", "Development")).toBe("first");
  await f.setSecret(["ledger"], "NEW_TOKEN", "Development", "second");
  expect(await f.reveal(["ledger"], "NEW_TOKEN", "Development")).toBe("second");
  await f.restoreVersion(["ledger"], "NEW_TOKEN", "Development", 0);
  expect(await f.reveal(["ledger"], "NEW_TOKEN", "Development")).toBe("first");
});

test("an override hides the parent's row, and inherited details are the owner's", async () => {
  const f = fake();
  await f.unlock(FAKE_PASSWORD);
  await f.setSecret(["acme"], "NEXT_PUBLIC_URL", "Production", "https://example.test");
  const fromChild = await f.secretDetail(["acme", "api"], "NEXT_PUBLIC_URL");
  expect(fromChild.history.length).toBe((await f.secretDetail(["acme"], "NEXT_PUBLIC_URL")).history.length);
  await f.addSecrets(["acme", "api"], "Development", [{ name: "NEXT_PUBLIC_URL", value: "x" }]);
  const v = await f.secrets(["acme", "api"], "Production");
  expect(v.inherited.secrets.map((s) => s.name)).not.toContain("NEXT_PUBLIC_URL");
  expect(v.own.filter((s) => s.name === "NEXT_PUBLIC_URL")).toHaveLength(1);
});

test("counts follow the secrets, and deleting a project keeps a similarly named one's history", async () => {
  const f = fake();
  await f.unlock(FAKE_PASSWORD);
  await f.createProject(null, "fresh");
  await f.addSecrets(["fresh"], "Development", [{ name: "ONE", value: "1" }]);
  const node = (await f.workspace()).projects.find((p) => p.name === "fresh")!;
  expect(node.count).toBe(1);
  await f.createProject(null, "fresh:b");
  await f.addSecrets(["fresh:b"], "Development", [{ name: "KEEP", value: "k" }]);
  await f.setSecret(["fresh:b"], "KEEP", "Development", "k2");
  const before = (await f.secretDetail(["fresh:b"], "KEEP")).history.length;
  await f.deleteProject(["fresh"]);
  expect((await f.secretDetail(["fresh:b"], "KEEP")).history.length).toBe(before);
});

test("a paste with an unclosed quote is refused, as in the vault", async () => {
  const f = fake();
  await f.unlock(FAKE_PASSWORD);
  const p = await f.previewEnv('FIRST=ok\nSECOND="unfinished\nTHIRD="done" # note\nFOURTH="x" y', ["ledger"], "Development");
  expect(p.errors.map((e) => e.message)).toEqual(["Line 2: missing closing quote", "Line 4: text after the closing quote"]);
  await expect(f.addEnv(["ledger"], "Development", 'FIRST=ok\nSECOND="unfinished')).rejects.toThrow("Fix the lines with errors first");
});
