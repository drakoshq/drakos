import type { Profile } from "../backend/types";
import { Icon } from "./Icon";

/** First letters of the first and last words: "Alex Morgan" → "AM". */
export function initials(name: string) {
  const words = name.trim().split(/\s+/).filter(Boolean);
  const first = words[0]?.[0] ?? "";
  const last = words.length > 1 ? (words[words.length - 1]?.[0] ?? "") : "";
  return (first + last).toUpperCase();
}

/** The profile picture, else initials, else a person icon. */
export function Avatar({ profile, picture, size }: { profile: Profile | null; picture?: string | null; size: 28 | 64 }) {
  const src = picture === undefined ? profile?.picture : picture;
  const style = { width: size, height: size, fontSize: size === 64 ? 22 : 11 };
  if (src) {
    return (
      <span className="av" style={style}>
        <img src={src} alt="" width={size} height={size} />
      </span>
    );
  }
  const text = profile ? initials(profile.fullName) : "";
  return (
    <span className="av" style={style} aria-hidden="true">
      {text || <Icon name="user" size={size === 64 ? 20 : 14} />}
    </span>
  );
}
