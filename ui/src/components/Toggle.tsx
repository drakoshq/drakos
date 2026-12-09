export function Toggle({ checked, onChange, label }: { checked: boolean; onChange(v: boolean): void; label: string }) {
  return <button type="button" role="switch" aria-checked={checked} aria-label={label} title={label} className={`toggle${checked ? " on" : ""}`} onClick={() => onChange(!checked)} />;
}
