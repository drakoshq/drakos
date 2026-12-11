import { useEffect, useId, useRef, useState } from "react";
import { useApp } from "../../app/AppContext";
import { useBackend } from "../../backend/context";
import type { Profile as ProfileData } from "../../backend/types";
import { Avatar } from "../../components/Avatar";
import { Button } from "../../components/Button";
import { Field } from "../../components/Field";
import { shrinkPicture } from "../../lib/picture";

type Errors = { fullName?: string; username?: string; picture?: string };

/** Which field a vault error belongs to. */
function errorFor(message: string): Errors {
  if (message.startsWith("Use 2–32")) return { username: message };
  if (message.startsWith("Use 1–64")) return { fullName: message };
  return { picture: message };
}

export function Profile() {
  const backend = useBackend();
  const { invalidate } = useApp();
  const hintId = useId();
  const file = useRef<HTMLInputElement>(null);
  // `undefined` until loaded; `null` when the vault has no profile yet.
  const [saved, setSaved] = useState<ProfileData | null | undefined>(undefined);
  const [fullName, setFullName] = useState("");
  const [username, setUsername] = useState("");
  const [picture, setPicture] = useState<string | null>(null);
  const [errors, setErrors] = useState<Errors>({});

  const show = (p: ProfileData | null) => {
    setSaved(p);
    if (!p) return;
    setFullName(p.fullName);
    setUsername(p.username);
    setPicture(p.picture);
  };

  useEffect(() => {
    let live = true;
    void backend
      .profile()
      .then((p) => live && show(p))
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [backend]);

  /**
   * Saves the whole profile. With no profile yet, nothing is saved until both
   * the name and the username are filled in; a picture waits for them.
   */
  const save = async (next: ProfileData) => {
    if (saved === undefined) return;
    if (!saved && (!next.fullName.trim() || !next.username.trim())) return;
    if (saved && next.fullName === saved.fullName && next.username === saved.username && next.picture === saved.picture) {
      return setErrors({});
    }
    try {
      await backend.setProfile(next);
    } catch (e) {
      return setErrors(errorFor(e instanceof Error ? e.message : "Couldn't save"));
    }
    setErrors({});
    show(await backend.profile());
    invalidate();
  };
  // The "@" is drawn in front of the field; one typed there isn't part of the name.
  const current = (): ProfileData => ({ fullName, username: username.trim().replace(/^@/, ""), picture });
  const onKey = (e: React.KeyboardEvent) => e.key === "Enter" && void save(current());

  const choose = async (f: File | undefined) => {
    if (!f) return;
    let url: string;
    try {
      url = await shrinkPicture(f);
    } catch (e) {
      return setErrors({ picture: e instanceof Error ? e.message : "Couldn't read that file" });
    }
    setErrors({});
    setPicture(url);
    await save({ ...current(), picture: url });
  };
  const remove = async () => {
    setPicture(null);
    await save({ ...current(), picture: null });
  };

  return (
    <>
      <h1 className="h24" style={{ marginBottom: 24 }}>
        Profile
      </h1>
      <div className="row" style={{ gap: 16, marginBottom: 24 }}>
        <Avatar profile={saved ?? (fullName ? { fullName, username, picture } : null)} picture={picture} size={64} />
        <div className="row gap8">
          <Button icon="upload" onClick={() => file.current?.click()}>
            Upload picture
          </Button>
          {picture && (
            <Button variant="ghost" onClick={() => void remove()}>
              Remove
            </Button>
          )}
          <input
            ref={file}
            type="file"
            accept="image/png,image/jpeg,image/webp,image/gif,image/svg+xml,image/*"
            hidden
            onChange={(e) => {
              void choose(e.target.files?.[0]);
              e.target.value = "";
            }}
          />
        </div>
      </div>
      {errors.picture && (
        <div className="ferr" style={{ marginTop: -16, marginBottom: 16 }}>
          {errors.picture}
        </div>
      )}
      <div style={{ maxWidth: 360 }}>
        <Field
          label="Full name"
          value={fullName}
          maxLength={64}
          error={errors.fullName}
          onChange={setFullName}
          onBlur={() => void save(current())}
          onKeyDown={onKey}
        />
        <div style={{ height: 16 }} />
        <Field
          label="Username"
          value={username}
          maxLength={33}
          error={errors.username}
          leading={<span className="pre">@</span>}
          aria-describedby={hintId}
          onChange={setUsername}
          onBlur={() => void save(current())}
          onKeyDown={onKey}
        />
        <div className="fhint" id={hintId}>
          Letters, numbers, dots and dashes.
        </div>
      </div>
    </>
  );
}
