import { useId, useState, type CSSProperties, type InputHTMLAttributes, type ReactNode } from "react";
import { IconButton } from "./Button";

interface FieldProps extends Omit<InputHTMLAttributes<HTMLInputElement>, "onChange"> {
  label: string;
  value: string;
  onChange(v: string): void;
  error?: string | null;
  /** Adds the show/hide toggle; `initiallyVisible` starts it shown. */
  secret?: boolean;
  initiallyVisible?: boolean;
  trailing?: ReactNode;
  labelStyle?: CSSProperties;
}

export function Field({ label, value, onChange, error, secret, initiallyVisible, trailing, labelStyle, ...rest }: FieldProps) {
  const id = useId();
  const [visible, setVisible] = useState(!!initiallyVisible);
  return (
    <>
      <label className="flabel" htmlFor={id} style={labelStyle}>
        {label}
      </label>
      <div className={`input${error ? " err" : ""}`}>
        <input
          id={id}
          className="v"
          value={value}
          onChange={(e) => onChange(e.target.value)}
          type={secret && !visible ? "password" : "text"}
          aria-invalid={!!error}
          spellCheck={false}
          autoComplete="off"
          {...rest}
        />
        {trailing}
        {secret && (
          <IconButton
            small
            icon={visible ? "eyeoff" : "eye"}
            label={visible ? "Hide password" : "Show password"}
            onClick={() => setVisible(!visible)}
          />
        )}
      </div>
      {error && <div className="ferr">{error}</div>}
    </>
  );
}
