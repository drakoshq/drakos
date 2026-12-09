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
  expect(await fake().copySetupCommand()).toBe("claude mcp add drakos -- drakos mcp");
});

test("decideTask updates status", async () => {
  const f = fake();
  await f.decideTask("t-stripe", "approve", false);
  expect((await f.task("t-stripe")).status).toBe("done");
});
