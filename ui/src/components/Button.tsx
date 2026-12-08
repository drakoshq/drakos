import { forwardRef, type ButtonHTMLAttributes, type ReactNode } from "react";
import { Icon, type IconName } from "./Icon";

type Variant = "default" | "primary" | "ghost";

interface ButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  variant?: Variant;
  small?: boolean;
  full?: boolean;
  icon?: IconName;
  trailing?: IconName;
  children: ReactNode;
}

export const Button = forwardRef<HTMLButtonElement, ButtonProps>(function Button(
  { variant = "default", small, full, icon, trailing, children, className = "", ...rest },
  ref,
) {
  const cls = ["btn", variant === "primary" && "p", variant === "ghost" && "ghost", small && "sm", full && "full", className]
    .filter(Boolean)
    .join(" ");
  return (
    <button ref={ref} type="button" className={cls} {...rest}>
      {icon && <Icon name={icon} size={14} />}
      {children}
      {trailing && <Icon name={trailing} size={14} />}
    </button>
  );
});

interface IconButtonProps extends Omit<ButtonHTMLAttributes<HTMLButtonElement>, "children"> {
  icon: IconName;
  label: string;
  bordered?: boolean;
  small?: boolean;
}

/** Icon-only button: the label is both its accessible name and its tooltip. */
export const IconButton = forwardRef<HTMLButtonElement, IconButtonProps>(function IconButton(
  { icon, label, bordered, small, className = "", ...rest },
  ref,
) {
  const cls = ["ibtn", bordered && "b", small && "sm", className].filter(Boolean).join(" ");
  return (
    <button ref={ref} type="button" className={cls} aria-label={label} title={label} {...rest}>
      <Icon name={icon} size={small ? 14 : 16} />
    </button>
  );
});
