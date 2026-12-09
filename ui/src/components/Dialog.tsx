import { useEffect, useId, useRef, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { useLayer } from "../app/layers";
import { IconButton } from "./Button";

const FOCUSABLE = 'button:not([disabled]), [href], input, textarea, [tabindex]:not([tabindex="-1"])';

/** Modal dialog: scrim, focus trap, Esc closes, focus returns to the opener. */
export function Dialog({ title, onClose, footer, children, width }: { title: string; onClose(): void; footer: ReactNode; children: ReactNode; width?: number }) {
  const ref = useRef<HTMLDivElement>(null);
  const id = useId();
  useLayer(onClose, true);

  useEffect(() => {
    const el = ref.current;
    const first = el?.querySelector<HTMLElement>("[data-autofocus]") ?? el?.querySelector<HTMLElement>("input, textarea");
    first?.focus();
  }, []);

  function trap(e: React.KeyboardEvent) {
    if (e.key !== "Tab" || !ref.current) return;
    const all = [...ref.current.querySelectorAll<HTMLElement>(FOCUSABLE)];
    if (all.length === 0) return;
    const first = all[0]!;
    const last = all[all.length - 1]!;
    if (e.shiftKey && document.activeElement === first) {
      e.preventDefault();
      last.focus();
    } else if (!e.shiftKey && document.activeElement === last) {
      e.preventDefault();
      first.focus();
    }
  }

  // Portalled to the page root so it centres on the window, not on the content area.
  return createPortal(
    <>
      <div className="scrim" onMouseDown={onClose} />
      <div className="dialog" role="dialog" aria-modal="true" aria-labelledby={id} ref={ref} onKeyDown={trap} style={width ? { width } : undefined}>
        <div className="dh">
          <h2 className="h16 grow" id={id}>
            {title}
          </h2>
          <IconButton small icon="x" label="Close" onClick={onClose} />
        </div>
        <div className="db">{children}</div>
        <div className="df">{footer}</div>
      </div>
    </>,
    document.body,
  );
}
