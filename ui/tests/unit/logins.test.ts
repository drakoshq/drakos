import { expect, test } from "vitest";
import { FakeBackend, FAKE_PASSWORD } from "../../src/backend/fake";
import type { LoginInput } from "../../src/backend/types";

async function fake() {
  const f = new FakeBackend({ now: new Date("2026-12-07T12:00:00Z") });
  await f.unlock(FAKE_PASSWORD);
  return f;
}

const input = (over: Partial<LoginInput> = {}): LoginInput => ({
  title: "Acme",
  urls: [{ url: "acme.dev/login", rule: "domain" }],
  username: "alex",
  password: "orbit-velvet-lantern-crisp-2",
  totp: { kind: "keep" },
  notes: "",
  folder: null,
  ...over,
});

test("the sidebar counts come from the logins", async () => {
  const v = await (await fake()).logins();
  expect(v.counts).toEqual({ all: v.logins.length, favorites: 1, weak: 1 });
  expect(v.folders).toEqual([
    { name: "Archive", count: 1 },
    { name: "Personal", count: 3 },
    { name: "Work", count: 4 },
  ]);
  expect(v.logins.map((l) => l.title)).toEqual(["GitHub", "Cloudflare", "Discord", "Google", "Old forum", "Resend", "Stripe", "Vercel"]);
});

test("lists and details never carry a password", async () => {
  const f = await fake();
  const password = await f.revealLogin("github");
  const shown = JSON.stringify([await f.logins(), await f.login("github"), await f.searchIndex()]);
  expect(password.length).toBeGreaterThan(8);
  expect(shown).not.toContain(password);
});

test("create checks and normalises like the vault", async () => {
  const f = await fake();
  const id = await f.createLogin(input());
  const d = await f.login(id);
  expect(d.urls).toEqual([{ url: "https://acme.dev/login", rule: "domain" }]);
  expect([d.host, d.tile, d.weak, d.hasPassword]).toEqual(["acme.dev", "A", false, true]);
  await expect(f.createLogin(input({ urls: [{ url: "https://github.com@evil.com", rule: "domain" }] }))).rejects.toThrow("Use a web address like github.com");
  await expect(f.createLogin(input({ urls: [{ url: "javascript:alert(1)", rule: "domain" }] }))).rejects.toThrow("Use a web address like github.com");
  await expect(f.createLogin(input({ title: " ", urls: [] }))).rejects.toThrow("Use 1–64 characters");
  await expect(f.createLogin(input({ totp: { kind: "set", key: "nope" } }))).rejects.toThrow("Use the setup key or an otpauth:// link");
  // No title: the host stands in.
  expect((await f.login(await f.createLogin(input({ title: "" })))).title).toBe("acme.dev");
});

test("edits keep password history; restore appends", async () => {
  const f = await fake();
  const id = await f.createLogin(input());
  await f.updateLogin(id, input({ password: null, username: "sam" }));
  expect(await f.revealLogin(id)).toBe("orbit-velvet-lantern-crisp-2");
  await f.updateLogin(id, input({ password: "a-brand-new-long-password" }));
  expect((await f.login(id)).history.map((h) => [h.index, h.current])).toEqual([
    [1, true],
    [0, false],
  ]);
  await f.restoreLoginPassword(id, 0);
  expect(await f.revealLogin(id)).toBe("orbit-velvet-lantern-crisp-2");
  expect((await f.login(id)).history).toHaveLength(3);
});

test("one-time codes: set, keep, remove", async () => {
  const f = await fake();
  const id = await f.createLogin(input({ totp: { kind: "set", key: "JBSW Y3DP EHPK 3PXP" } }));
  expect((await f.loginOtp(id)).code).toMatch(/^\d{6}$/);
  await f.updateLogin(id, input({ password: null }));
  expect((await f.login(id)).otp).not.toBeNull();
  await f.updateLogin(id, input({ password: null, totp: { kind: "remove" } }));
  expect((await f.login(id)).otp).toBeNull();
  await expect(f.loginOtp(id)).rejects.toThrow("Not found");
});

test("weak follows the scorer and the login's own words", async () => {
  const f = await fake();
  const id = await f.createLogin(input({ password: "alex-the-great-and-long" }));
  expect((await f.login(id)).weak).toBe(true);
});

test("folders: unique names, and deleting one keeps its logins", async () => {
  const f = await fake();
  await expect(f.createLoginFolder("work")).rejects.toThrow("Name taken");
  await expect(f.createLoginFolder("a/b")).rejects.toThrow("Use 1–64 characters, no /");
  await f.renameLoginFolder("Work", "Job");
  expect((await f.login("vercel")).folder).toBe("Job");
  await f.deleteLoginFolder("Job");
  expect((await f.login("vercel")).folder).toBeNull();
  expect((await f.logins()).counts.all).toBe(8);
});

test("favourite and delete", async () => {
  const f = await fake();
  await f.setLoginFavorite("google", true);
  expect((await f.logins()).counts.favorites).toBe(2);
  await f.deleteLogin("google");
  await expect(f.login("google")).rejects.toThrow("Not found");
});

test("the generator honours its options", async () => {
  const f = await fake();
  const p = await f.generatePassword({ length: 32, lowercase: false, uppercase: true, digits: true, symbols: false });
  expect(p).toMatch(/^[A-Z0-9]{32}$/);
  expect(p).toMatch(/[A-Z]/);
  expect(p).toMatch(/[0-9]/);
  await expect(f.generatePassword({ length: 20, lowercase: false, uppercase: false, digits: false, symbols: false })).rejects.toThrow("Pick at least one kind of character");
  await expect(f.generatePassword({ length: 4, lowercase: true, uppercase: true, digits: true, symbols: true })).rejects.toThrow("Use 8–128 characters");
});

test("search knows titles, websites and usernames only", async () => {
  const f = await fake();
  const s = await f.searchIndex();
  expect(s.logins.find((l) => l.id === "github")).toEqual({ id: "github", title: "GitHub", host: "github.com", username: "devuser" });
});

test("a port is everything after the first colon, as in the vault", async () => {
  const f = await fake();
  await expect(f.createLogin(input({ urls: [{ url: "https://example.com:443:123", rule: "domain" }] }))).rejects.toThrow("Use a web address like github.com");
  const id = await f.createLogin(input({ urls: [{ url: "https://example.com:8443/x", rule: "domain" }] }));
  expect((await f.login(id)).urls[0]!.url).toBe("https://example.com:8443/x");
});

test("an otpauth link keeps its digits and period", async () => {
  const f = await fake();
  const id = await f.createLogin(input({ totp: { kind: "set", key: "otpauth://totp/x?secret=JBSWY3DPEHPK3PXP&digits=8&period=60" } }));
  const otp = (await f.login(id)).otp!;
  expect([otp.code.length, otp.period]).toEqual([8, 60]);
  const plain = await f.createLogin(input({ totp: { kind: "set", key: "JBSWY3DPEHPK3PXP" } }));
  const def = (await f.login(plain)).otp!;
  expect([def.code.length, def.period]).toEqual([6, 30]);
});
