import type { Profile } from "../backend/types";
import { Icon } from "./Icon";

/** First letters of the first and last words: "Alex Morgan" → "AM". Whole
 *  characters, so "𠮷田 太郎" gives "𠮷太", not half of a surrogate pair. */
export function initials(name: string) {
  const words = name.trim().split(/\s+/).filter(Boolean);
  const head = (w: string | undefined) => (w ? ([...w][0] ?? "") : "");
  const first = head(words[0]);
  const last = words.length > 1 ? head(words[words.length - 1]) : "";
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
