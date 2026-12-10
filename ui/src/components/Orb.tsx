import { blend, type Scheme, type ThemeDef } from "../theme/palette";
import { Icon } from "./Icon";

/** A theme's swatch for one scheme: a lit ball in its colours (build.py `orb`). */
export function Orb({ theme, scheme, on = false, size = 52 }: { theme: ThemeDef; scheme: Scheme; on?: boolean; size?: number }) {
  const tinted = theme.strength > 0;
  const background =
    scheme === "light"
      ? `radial-gradient(circle at 34% 28%,#fff 0 12%,${blend("#f4f4f4", theme.light.accent, tinted ? 0.12 : 0)} 42%,${theme.light.accent} 118%)`
      : `radial-gradient(circle at 34% 28%,${theme.dark.link} 0%,${blend("#262626", theme.dark.accent, tinted ? 0.3 : 0)} 48%,#050505 100%)`;
  return (
    <span className={`orb${on ? " on" : ""}`} style={{ width: size, height: size, background }} aria-hidden="true">
      {on && (
        <span className="badge">
          <Icon name={scheme === "light" ? "sun" : "moon"} size={14} />
        </span>
      )}
    </span>
  );
}
