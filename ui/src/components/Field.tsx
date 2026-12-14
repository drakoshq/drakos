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
  /** Fixed text before the value, like the "@" of a username. */
  leading?: ReactNode;
  labelStyle?: CSSProperties;
}

export function Field({ label, value, onChange, error, secret, initiallyVisible, trailing, leading, labelStyle, ...rest }: FieldProps) {
  const id = useId();
  const errorId = `${id}-error`;
  // The visible error is the field's description too, after any the caller gave.
  const describedBy = [rest["aria-describedby"], error ? errorId : null].filter(Boolean).join(" ") || undefined;
  const [visible, setVisible] = useState(!!initiallyVisible);
  return (
    <>
      <label className="flabel" htmlFor={id} style={labelStyle}>
        {label}
      </label>
      <div className={`input${error ? " err" : ""}`}>
        {leading}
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
          aria-describedby={describedBy}
          aria-errormessage={error ? errorId : undefined}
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
      {error && (
        <div className="ferr" id={errorId}>
          {error}
        </div>
      )}
    </>
  );
}
