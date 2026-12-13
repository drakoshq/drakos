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

  type Field = keyof ProfileData;
  // The "@" is drawn in front of the field; one typed there isn't part of the name.
  const typedUsername = () => username.trim().replace(/^@/, "");

  /**
   * Saves one field: the others keep their saved values, so a bad draft in one
   * field never blocks another. With no profile yet, nothing is saved until both
   * the name and the username are filled in; a picture waits for them.
   */
  const save = async <K extends Field>(field: K, value: ProfileData[K]) => {
    if (saved === undefined) return;
    const next: ProfileData = saved
      ? { ...saved, [field]: value }
      : { fullName, username: typedUsername(), picture, [field]: value };
    if (!saved && (!next.fullName.trim() || !next.username.trim())) return;
    if (saved && next[field] === saved[field]) return setErrors((e) => ({ ...e, [field]: undefined }));
    try {
      await backend.setProfile(next);
    } catch (e) {
      return setErrors((prev) => ({ ...prev, ...errorFor(e instanceof Error ? e.message : "Couldn't save") }));
    }
    const p = await backend.profile();
    if (saved && p) {
      // Only the saved field takes the vault's (normalised) value: the others may hold drafts.
      setSaved(p);
      if (field === "fullName") setFullName(p.fullName);
      if (field === "username") setUsername(p.username);
      setErrors((e) => ({ ...e, [field]: undefined }));
    } else {
      show(p);
      setErrors({});
    }
    invalidate();
  };

  const choose = async (f: File | undefined) => {
    if (!f) return;
    let url: string;
    try {
      url = await shrinkPicture(f);
    } catch (e) {
      return setErrors({ picture: e instanceof Error ? e.message : "Couldn't read that file" });
    }
    setErrors((e) => ({ ...e, picture: undefined }));
    setPicture(url);
    await save("picture", url);
  };
  const remove = async () => {
    setPicture(null);
    await save("picture", null);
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
          onBlur={() => void save("fullName", fullName)}
          onKeyDown={(e) => e.key === "Enter" && void save("fullName", fullName)}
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
          onBlur={() => void save("username", typedUsername())}
          onKeyDown={(e) => e.key === "Enter" && void save("username", typedUsername())}
        />
        <div className="fhint" id={hintId}>
          Letters, numbers, dots and dashes.
        </div>
      </div>
    </>
  );
}
