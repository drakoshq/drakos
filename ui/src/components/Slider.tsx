/** A range input with its value shown in a chip on the left. */
export function Slider({
  label,
  value,
  min,
  max,
  step,
  format,
  width = 160,
  onChange,
}: {
  label: string;
  value: number;
  min: number;
  max: number;
  step: number;
  format(v: number): string;
  width?: number;
  onChange(v: number): void;
}) {
  const pct = ((value - min) / (max - min)) * 100;
  return (
    <span className="row gap12">
      <span className="kbd val">{format(value)}</span>
      <input
        type="range"
        className="slider"
        aria-label={label}
        aria-valuetext={format(value)}
        min={min}
        max={max}
        step={step}
        value={value}
        style={{ width, ["--pct" as string]: `${pct}%` }}
        onChange={(e) => onChange(Number(e.target.value))}
      />
    </span>
  );
}
