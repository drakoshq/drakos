import { useToast } from "../../app/toast";
import { IconButton } from "../../components/Button";
import { Select } from "../../components/Controls";
import { Orb } from "../../components/Orb";
import { useRadioGroup } from "../../components/Radio";
import { Slider } from "../../components/Slider";
import { usePrefs } from "../../prefs/AppearanceProvider";
import type { Prefs, TextSize } from "../../prefs/types";
import type { SchemePref } from "../../theme/palette";
import { SchemePreview } from "./SchemePreview";
import { SetRow } from "./SetRow";

const SCHEMES: { value: SchemePref; label: string }[] = [
  { value: "system", label: "System" },
  { value: "light", label: "Light" },
  { value: "dark", label: "Dark" },
];
const SIZES: { value: TextSize; label: string }[] = [
  { value: "small", label: "Small" },
  { value: "default", label: "Default" },
  { value: "large", label: "Large" },
];

export function Appearance() {
  const { prefs, update, themes } = usePrefs();
  const toast = useToast();
  const save = (patch: Partial<Prefs>) => void update(patch).catch(() => toast("Couldn't save"));
  const schemeRadio = useRadioGroup(
    SCHEMES.map((s) => s.value),
    prefs.scheme,
    (scheme) => save({ scheme }),
  );
  const themeRadio = useRadioGroup(
    themes.map((t) => t.id),
    prefs.theme,
    (theme) => save({ theme }),
  );

  return (
    <div style={{ maxWidth: 880 }}>
      <h1 className="h24" style={{ marginBottom: 20 }}>
        Appearance
      </h1>
      <h2 className="l14s" style={{ marginBottom: 10 }}>
        Colour scheme
      </h2>
      <div className="schemes" role="radiogroup" aria-label="Colour scheme">
        {SCHEMES.map((s) => (
          <button key={s.value} className="scard" {...schemeRadio(s.value)}>
            <SchemePreview scheme={s.value} />
            <span className="l13">{s.label}</span>
          </button>
        ))}
      </div>
      <div className="row" style={{ margin: "28px 0 10px", minHeight: 28 }}>
        <h2 className="l14s grow">Theme</h2>
      </div>
      <div className="themes" role="radiogroup" aria-label="Theme">
        {themes.map((t) => {
          const on = t.id === prefs.theme;
          return (
            <div key={t.id} className="tcard">
              <button className="tpick" aria-label={t.name} {...themeRadio(t.id)}>
                <span className="orbs">
                  <Orb theme={t} scheme="light" on={on} />
                  <Orb theme={t} scheme="dark" on={on} />
                </span>
                <span className="l14s ellipsis">{t.name}</span>
              </button>
              <IconButton small icon="copy" className="tdup" label={`Duplicate ${t.name}`} onClick={() => toast("Not in this build")} />
            </div>
          );
        })}
      </div>
      <h2 className="l14s" style={{ margin: "28px 0 2px" }}>
        Interface
      </h2>
      <SetRow title="Contrast" sub="Borders and secondary text">
        <Slider label="Contrast" min={50} max={150} step={5} value={prefs.contrast} format={(v) => `${v}%`} onChange={(contrast) => save({ contrast })} />
      </SetRow>
      <SetRow title="Text size">
        <Select
          label="Text size"
          style={{ minWidth: 140 }}
          menuStyle={{ width: 200 }}
          value={SIZES.find((s) => s.value === prefs.textSize)!.label}
          options={SIZES.map((s) => s.label)}
          onChange={(l) => save({ textSize: SIZES.find((s) => s.label === l)!.value })}
        />
      </SetRow>
    </div>
  );
}
