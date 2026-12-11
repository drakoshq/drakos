import { useEffect, useState } from "react";
import { useData, useLoaded } from "../app/AppContext";
import { useToast } from "../app/toast";
import { useBackend } from "../backend/context";
import type { LoginDetail } from "../backend/types";
import { Button, IconButton } from "../components/Button";
import { toHash } from "../lib/routes";
import { formatDay } from "../lib/time";
import { NavItem, Shell, SideHeader } from "../shell/Shell";

export function Logins({ loginId }: { loginId?: string }) {
  const backend = useBackend();
  const toast = useToast();
  const view = useData(() => backend.logins(), []);
  const id = loginId ?? view?.logins[0]?.id;
  const { data: detail, error } = useLoaded(() => (id ? backend.login(id) : Promise.resolve(null)), [id]);

  const side = view && (
    <>
      <SideHeader>Logins</SideHeader>
      <NavItem label="All logins" href={toHash({ name: "logins" })} count={view.counts.all} icon="user" active />
      <NavItem label="Favorites" href={toHash({ name: "logins" })} count={view.counts.favorites} icon="star" />
      <NavItem label="Weak passwords" href={toHash({ name: "logins" })} count={view.counts.weak} icon="alert" />
      <SideHeader action={<IconButton small icon="plus" label="New folder" onClick={() => toast("Not in this build")} />}>Folders</SideHeader>
      {view.folders.map((f) => (
        <NavItem key={f.name} label={f.name} href={toHash({ name: "logins" })} count={f.count} icon="folder" />
      ))}
    </>
  );

  return (
    <Shell crumbs={["Personal", "Logins"]} tab="Logins" side={side}>
      <div style={{ position: "absolute", inset: 0, display: "flex" }}>
        <div style={{ width: 340, flex: "none", borderRight: "1px solid var(--line)", overflowY: "auto" }}>
          <div className="row" style={{ height: 52, padding: "0 16px", borderBottom: "1px solid var(--line)" }}>
            <span className="l14s grow">All logins</span>
            <Button small variant="primary" icon="plus" onClick={() => toast("Not in this build")}>
              Add
            </Button>
          </div>
          {view?.logins.map((l) => (
            <a
              key={l.id}
              href={toHash({ name: "logins", loginId: l.id })}
              className="row gap12 lrow"
              aria-current={l.id === id ? "page" : undefined}
              style={{ height: 56, padding: "0 16px", background: l.id === id ? "var(--sel)" : undefined, borderBottom: "1px solid var(--line)", color: "inherit" }}
            >
              <span className="tile">{l.tile}</span>
              <div className="grow" style={{ minWidth: 0 }}>
                <div className="l14s ellipsis">{l.title}</div>
                <div className="l13 dim ellipsis">{l.username}</div>
              </div>
              {l.weak && <span className="l13 warn">Weak</span>}
            </a>
          ))}
        </div>
        {detail && <LoginView login={detail} />}
        {error && (
          <div className="l14 dim" role="alert" style={{ padding: 24 }}>
            {error === "Not found" ? "This login doesn't exist." : error}
          </div>
        )}
      </div>
    </Shell>
  );
}

const KV = { gridTemplateColumns: "140px 1fr auto", borderTop: "1px solid var(--line)", minHeight: 48 } as const;

function useSecondsLeft(period: number) {
  const left = () => period - (Math.floor(Date.now() / 1000) % period);
  const [s, setS] = useState(left);
  useEffect(() => {
    const t = window.setInterval(() => setS(left()), 1000);
    return () => window.clearInterval(t);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [period]);
  return s;
}

function Otp({ code, period, onCopy }: { code: string; period: number; onCopy(): void }) {
  const left = useSecondsLeft(period);
  return (
    <div className="kv" style={KV}>
      <span className="dim">One-time code</span>
      <span className="row gap8">
        <span style={{ letterSpacing: ".06em" }}>{`${code.slice(0, 3)} ${code.slice(3)}`}</span>
        <span className="l13 dim">{left}s</span>
      </span>
      <IconButton small icon="copy" label="Copy one-time code" onClick={onCopy} />
    </div>
  );
}

function LoginView({ login }: { login: LoginDetail }) {
  const toast = useToast();
  const [shown, setShown] = useState(false);
  useEffect(() => setShown(false), [login.id]);
  // Same rule as secrets: a revealed password hides after 20 s or on window blur.
  useEffect(() => {
    if (!shown) return;
    const hide = () => setShown(false);
    const t = window.setTimeout(hide, 20_000);
    window.addEventListener("blur", hide);
    return () => {
      window.clearTimeout(t);
      window.removeEventListener("blur", hide);
    };
  }, [shown]);
  const copied = (what: string) => toast(`Copied ${what}`, "· clears in 30s");
  return (
    <div style={{ flex: 1, padding: "28px 32px", minWidth: 0, overflowY: "auto" }}>
      <div className="row gap12" style={{ marginBottom: 24 }}>
        <span className="tile lg">{login.tile}</span>
        <div className="grow" style={{ minWidth: 0 }}>
          <h1 className="h24 ellipsis">{login.title}</h1>
          <div className="l13 dim">{login.host}</div>
        </div>
        <Button icon="pen" onClick={() => toast("Not in this build")}>
          Edit
        </Button>
        <IconButton bordered icon="more" label="More" onClick={() => toast("Not in this build")} />
      </div>
      <div className="kv" style={KV}>
        <span className="dim">Username</span>
        <span className="ellipsis">{login.username}</span>
        <IconButton small icon="copy" label="Copy username" onClick={() => copied("username")} />
      </div>
      <div className="kv" style={KV}>
        <span className="dim">Password</span>
        <span className="mask">{shown ? <span style={{ letterSpacing: 0, color: "var(--text)" }}>example-password</span> : "••••••••••••••••"}</span>
        <span className="row">
          <IconButton small icon={shown ? "eyeoff" : "eye"} label={shown ? "Hide password" : "Reveal password"} onClick={() => setShown(!shown)} />
          <IconButton small icon="copy" label="Copy password" onClick={() => copied("password")} />
        </span>
      </div>
      {login.otp && <Otp code={login.otp.code} period={login.otp.period} onCopy={() => copied("one-time code")} />}
      <div className="kv" style={KV}>
        <span className="dim">Website</span>
        <span className="link">{login.host}</span>
        <IconButton small icon="openext" label="Opens in your browser" onClick={() => toast("Not in this build")} />
      </div>
      <div className="kv" style={{ ...KV, borderBottom: "1px solid var(--line)" }}>
        <span className="dim">Notes</span>
        <span className="muted">{login.notes}</span>
        <span />
      </div>
      <div className="l13 dim" style={{ marginTop: 16 }}>
        Updated {formatDay(login.updatedAt)}
      </div>
    </div>
  );
}
