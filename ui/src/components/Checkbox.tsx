import { Icon } from "./Icon";

export function Checkbox({ checked, onChange, label, className = "row gap8 l14" }: { checked: boolean; onChange(v: boolean): void; label: string; className?: string }) {
  return (
    <button type="button" role="checkbox" aria-checked={checked} className={`cbrow ${className}`} onClick={() => onChange(!checked)}>
      <span className={`cb${checked ? " on" : ""}`}>{checked && <Icon name="check" />}</span>
      {label}
    </button>
  );
}
