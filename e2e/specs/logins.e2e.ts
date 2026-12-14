import { $, $$, browser, expect } from "@wdio/globals";
import { PASSWORD, enterVault, freshVault, invoke, unlockWith } from "../support/vault";

const LOGIN_PASSWORD = "e2e-login-password-73";
/** A public sample key (base32 of "Hello!\xDE\xAD\xBE\xEF"), not a secret. */
const OTP_KEY = "JBSWY3DPEHPK3PXP"; // gitleaks:allow (public sample key, not a secret)

type View = { logins: { id: string; title: string; username: string; host: string }[] };

describe("Logins in the real vault", () => {
  before(async () => {
    await freshVault();
    await enterVault();
  });

  it("adds a login through the screens", async () => {
    await $("a=Logins").click();
    await $("button=Add").click();
    const dialog = $('div[role="dialog"]');
    await expect(dialog).toBeDisplayed();
    const [title, website, username, password, otp] = await $$('div[role="dialog"] input');
    await title!.setValue("Acme");
    await website!.setValue("acme.dev/login");
    await username!.setValue("alex");
    await password!.setValue(LOGIN_PASSWORD);
    await otp!.setValue(OTP_KEY);
    await dialog.$("button=Add login").click();
    await expect($("h1=Acme")).toBeDisplayed();
    await expect($("span=One-time code")).toBeDisplayed();
  });

  it("lists it without its password, and reveals it only on request", async () => {
    const view = await invoke<View>("logins");
    expect(view.logins.map((l) => [l.title, l.username, l.host])).toEqual([["Acme", "alex", "acme.dev"]]);
    const id = view.logins[0]!.id;
    const detail = await invoke<unknown>("login_detail", { id });
    const search = await invoke<unknown>("search_index");
    for (const shown of [view, detail, search]) {
      expect(JSON.stringify(shown)).not.toContain(LOGIN_PASSWORD);
      expect(JSON.stringify(shown)).not.toContain(OTP_KEY);
    }
    expect(await invoke<string>("login_reveal", { id })).toBe(LOGIN_PASSWORD);
    expect((await invoke<{ code: string }>("login_otp", { id })).code).toMatch(/^\d{6}$/);
  });

  it("is still there after lock and unlock", async () => {
    await invoke("vault_lock");
    await browser.refresh();
    await unlockWith(PASSWORD);
    await expect($("a=Settings")).toBeDisplayed({ wait: 20_000 });
    await $("a=Logins").click();
    await expect($("h1=Acme")).toBeDisplayed();
  });
});
