import type { ReactNode } from "react";

/** One settings row: title and optional subtitle on the left, the control on the right. */
export function SetRow({ title, sub, children, lead }: { title: string; sub?: string; children: ReactNode; lead?: ReactNode }) {
  return (
    <div className="setrow">
      {lead}
      <div className="tx">
        <div className="l14s">{title}</div>
        {sub && <div className="l13 dim">{sub}</div>}
      </div>
      {children}
    </div>
  );
}
