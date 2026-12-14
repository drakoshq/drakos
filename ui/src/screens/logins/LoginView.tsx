import { useCallback, useEffect, useRef, useState } from "react";
import { useApp, useData } from "../../app/AppContext";
import { useToast } from "../../app/toast";
import { useBackend } from "../../backend/context";
import type { Actor, LoginDetail, LoginField, LoginOtp } from "../../backend/types";
import { Button, IconButton } from "../../components/Button";
import { actorIcon } from "../../components/Controls";
import { Icon } from "../../components/Icon";
import { Menu } from "../../components/Menu";
import type { LoginFilter } from "../../lib/routes";
import { formatDay } from "../../lib/time";
import { ConfirmDialog } from "../secrets/ProjectDialog";
import { LoginDialog } from "./LoginDialog";

const KV = { gridTemplateColumns: "140px 1fr auto", borderTop: "1px solid var(--line)", minHeight: 48 } as const;
const REVEAL_MS = 20_000;
const FIELD_NAME: Record<LoginField, string> = { username: "username", password: "password", otp: "one-time code" };
const byName = (a: Actor) => (a === "You" ? "you" : a === "Extension" ? "extension" : a);
/** A website as people read it: no scheme, no trailing slash. */
const display = (url: string) => url.replace(/^https?:\/\//, "").replace(/\/$/, "");

/** "482913" → "482 913"; "12345678" → "1234 5678". */
const group = (code: string) => `${code.slice(0, code.length / 2)} ${code.slice(code.length / 2)}`;

/** The live code: counts down, and asks the app for the next one when it runs out. */
function Otp({ id, initial, onCopy }: { id: string; initial: LoginOtp; onCopy(): void }) {
  const backend = useBackend();
  const [otp, setOtp] = useState(() => ({ code: initial.code, until: Date.now() + initial.secondsLeft * 1000 }));
  const [now, setNow] = useState(Date.now);
  useEffect(() => setOtp({ code: initial.code, until: Date.now() + initial.secondsLeft * 1000 }), [initial]);
  useEffect(() => {
    const t = window.setInterval(() => setNow(Date.now()), 1000);
    return () => window.clearInterval(t);
  }, []);
  const left = Math.ceil((otp.until - now) / 1000);
  useEffect(() => {
    if (left > 0) return;
    let live = true;
    backend.loginOtp(id).then(
      (o) => {
        if (live) setOtp({ code: o.code, until: Date.now() + o.secondsLeft * 1000 });
      },
      () => {},
    );
    return () => {
      live = false;
    };
  }, [left <= 0, id, backend]); // eslint-disable-line react-hooks/exhaustive-deps
  return (
    <div className="kv" style={KV}>
      <span className="dim">One-time code</span>
      <span className="row gap8">
        <span style={{ letterSpacing: ".06em" }}>{group(otp.code)}</span>
        <span className="l13 dim">{Math.max(left, 0)}s</span>
      </span>
      <IconButton small icon="copy" label="Copy one-time code" onClick={onCopy} />
    </div>
  );
}

export function LoginView({ login, filter }: { login: LoginDetail; filter?: LoginFilter }) {
  const backend = useBackend();
  const toast = useToast();
  const { invalidate, navigate } = useApp();
  const folders = useData(() => backend.logins().then((v) => v.folders.map((f) => f.name)), []);
  const [revealed, setRevealed] = useState<string | null>(null);
  const [more, setMore] = useState(false);
  const [editing, setEditing] = useState(false);
  const [deleting, setDeleting] = useState(false);

  // Hiding also cancels a reveal still on its way: its answer is dropped.
  const revealSeq = useRef(0);
  const hide = useCallback(() => {
    revealSeq.current += 1;
    setRevealed(null);
  }, []);
  // Another login, or this one's password saved anew: what's shown is stale.
  const passwordKey = `${login.id}:${login.updatedAt}:${login.history.length}`;
  useEffect(() => hide(), [passwordKey, hide]);
  // Same rule as secrets: a revealed password hides after 20 s or on window
  // blur, and a blur while a reveal is pending stops it showing at all.
  useEffect(() => {
    window.addEventListener("blur", hide);
    return () => window.removeEventListener("blur", hide);
  }, [hide]);
  useEffect(() => {
    if (revealed === null) return;
    const t = window.setTimeout(hide, REVEAL_MS);
    return () => window.clearTimeout(t);
  }, [revealed, hide]);

  const fail = (e: unknown, what: string) => toast.error(e instanceof Error ? e.message : what);

  async function reveal() {
    const seq = ++revealSeq.current;
    try {
      const value = await backend.revealLogin(login.id);
      if (seq === revealSeq.current && document.hasFocus()) setRevealed(value);
    } catch (e) {
      fail(e, "Couldn't reveal");
    }
  }

  async function copy(field: LoginField) {
    try {
      const { clearsInSeconds } = await backend.copyLogin(login.id, field);
      toast(`Copied ${FIELD_NAME[field]}`, `· clears in ${clearsInSeconds}s`);
    } catch (e) {
      fail(e, "Couldn't copy");
    }
  }

  async function favorite() {
    try {
      await backend.setLoginFavorite(login.id, !login.favorite);
      invalidate();
    } catch (e) {
      fail(e, "Couldn't save");
    }
  }

  return (
    <div style={{ flex: 1, padding: "28px 32px", minWidth: 0, overflowY: "auto" }}>
      <div className="row gap12" style={{ marginBottom: 24 }}>
        <span className="tile lg">{login.tile}</span>
        <div className="grow" style={{ minWidth: 0 }}>
          <h1 className="h24 ellipsis">{login.title}</h1>
          <div className="l13 dim">{login.host}</div>
        </div>
        <Button icon="pen" onClick={() => setEditing(true)}>
          Edit
        </Button>
        <span style={{ position: "relative" }}>
          <IconButton bordered icon="more" label="More" aria-expanded={more} onClick={() => setMore(!more)} />
          {more && (
            <Menu
              label={`${login.title} actions`}
              style={{ width: 200, top: 40, right: 0 }}
              onClose={() => setMore(false)}
              items={[
                { label: login.favorite ? "Remove from favorites" : "Add to favorites", icon: "star", onSelect: () => void favorite() },
                { label: "Delete login", icon: "trash", onSelect: () => setDeleting(true) },
              ]}
            />
          )}
        </span>
      </div>
      {login.username && (
        <div className="kv" style={KV}>
          <span className="dim">Username</span>
          <span className="ellipsis">{login.username}</span>
          <IconButton small icon="copy" label="Copy username" onClick={() => void copy("username")} />
        </div>
      )}
      <div className="kv" style={KV}>
        <span className="dim">Password</span>
        {login.hasPassword ? (
          <>
            {revealed !== null ? (
              <span className="ellipsis" style={{ fontVariantNumeric: "normal" }}>
                {revealed}
              </span>
            ) : (
              <span className="mask">••••••••••••••••</span>
            )}
            <span className="row">
              {revealed !== null ? (
                <IconButton small icon="eyeoff" label="Hide password" onClick={hide} />
              ) : (
                <IconButton small icon="eye" label="Reveal password" onClick={() => void reveal()} />
              )}
              <IconButton small icon="copy" label="Copy password" onClick={() => void copy("password")} />
            </span>
          </>
        ) : (
          <>
            <span className="dim">Not set</span>
            <span />
          </>
        )}
      </div>
      {login.otp && <Otp id={login.id} initial={login.otp} onCopy={() => void copy("otp")} />}
      {login.urls.map((u, i) => (
        <div className="kv" style={KV} key={i}>
          <span className="dim">Website</span>
          <span className="link ellipsis">{display(u.url)}</span>
          <IconButton
            small
            icon="openext"
            label={`Open ${display(u.url)}`}
            onClick={() => backend.openLoginUrl(login.id, i).catch((e: unknown) => fail(e, "Couldn't open the browser"))}
          />
        </div>
      ))}
      {login.notes && (
        <div className="kv" style={KV}>
          <span className="dim">Notes</span>
          <span className="muted" style={{ whiteSpace: "pre-wrap", padding: "12px 0" }}>
            {login.notes}
          </span>
          <span />
        </div>
      )}
      <div style={{ borderTop: "1px solid var(--line)" }} />
      <div className="l13 dim" style={{ marginTop: 16 }}>
        Updated {formatDay(login.updatedAt)}
      </div>
      {login.history.length > 1 && (
        <div style={{ marginTop: 28, maxWidth: 520 }}>
          <span className="lab">Password history</span>
          {login.history.map((h) => (
            <div className="hist" key={h.index}>
              <Icon name={actorIcon(h.by)} size={14} />
              <div>
                {h.current ? "Current password" : "Earlier password"}
                <div className="l13 dim">Set by {byName(h.by)}</div>
              </div>
              <span className="l13 dim">{formatDay(h.at)}</span>
              {!h.current && (
                <span className="hact">
                  <Button
                    small
                    icon="reset"
                    onClick={async () => {
                      try {
                        await backend.restoreLoginPassword(login.id, h.index);
                      } catch (e) {
                        fail(e, "Couldn't restore");
                        return;
                      }
                      hide();
                      invalidate();
                      toast("Restored", "· password");
                    }}
                  >
                    Restore
                  </Button>
                </span>
              )}
            </div>
          ))}
        </div>
      )}
      {editing && <LoginDialog login={login} folders={folders ?? []} filter={filter} onClose={() => setEditing(false)} />}
      {deleting && (
        <ConfirmDialog
          title={`Delete ${login.title}?`}
          body="Its password history goes too."
          action="Delete"
          onClose={() => setDeleting(false)}
          onConfirm={async () => {
            setDeleting(false);
            try {
              await backend.deleteLogin(login.id);
            } catch (e) {
              fail(e, "Couldn't delete");
              return;
            }
            navigate({ name: "logins", filter });
            invalidate();
            toast(`Deleted ${login.title}`);
          }}
        />
      )}
    </div>
  );
}
