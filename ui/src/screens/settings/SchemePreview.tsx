import type { Scheme } from "../../theme/palette";

// Fixed sample colours: the preview shows what each scheme looks like, whatever is active.
const PANE: Record<Scheme, { bg: string; line: string; bar: string; card: string }> = {
  light: { bg: "#ffffff", line: "#e6e6e6", bar: "#e3e3e3", card: "#ffffff" },
  dark: { bg: "#0a0a0a", line: "#262626", bar: "#2a2a2a", card: "#111111" },
};
const DOTS = ["#00ca52", "#50a8ff", "#ff9900"];

function Pane({ scheme }: { scheme: Scheme }) {
  const c = PANE[scheme];
  const bar = (w: number, h: number) => <span style={{ display: "block", width: w, height: h, borderRadius: h / 2, background: c.bar }} />;
  return (
    <div className="sp-pane" style={{ background: c.bg }}>
      <div className="sp-side" style={{ borderColor: c.line }}>
        <span className="sp-field" style={{ borderColor: c.line }} />
        {bar(42, 7)}
        {bar(42, 7)}
        {bar(42, 7)}
      </div>
      <div className="sp-main">
        <span className="sp-title" style={{ background: c.bar }} />
        <span style={{ display: "block", marginTop: 28 }}>{bar(92, 6)}</span>
        <span style={{ display: "block", marginTop: 8 }}>{bar(70, 6)}</span>
        <span className="sp-card" style={{ borderColor: c.line, background: c.card }}>
          {DOTS.map((d) => (
            <span key={d} className="row" style={{ gap: 4 }}>
              <span style={{ width: 4, height: 4, borderRadius: "50%", background: d }} />
              <span style={{ flex: 1, height: 4, borderRadius: 2, background: c.bar }} />
            </span>
          ))}
        </span>
        <span className="sp-input" style={{ borderColor: c.line, background: c.card }}>
          {bar(48, 4)}
          <span className="grow" />
          <span className="sp-send" />
        </span>
      </div>
    </div>
  );
}

/** A tiny app picture for a colour scheme card. System shows light and dark halves. */
export function SchemePreview({ scheme }: { scheme: Scheme | "system" }) {
  return (
    <div className="sp" aria-hidden="true">
      <Pane scheme={scheme === "light" ? "light" : "dark"} />
      {scheme === "system" && (
        <div className="sp-half">
          <Pane scheme="light" />
        </div>
      )}
    </div>
  );
}
