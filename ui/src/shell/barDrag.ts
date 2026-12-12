import type { MouseEvent as ReactMouseEvent } from "react";
import type { WindowApi } from "../backend/types";

const CONTROLS = 'a, button, input, select, textarea, label, [role="button"], [tabindex]:not([tabindex="-1"])';

/** Whether the pointer is on one of the bar's own controls (which never drag). */
function onControl(e: ReactMouseEvent<HTMLElement>) {
  const hit = (e.target as Element).closest(CONTROLS);
  return !!hit && e.currentTarget.contains(hit);
}

/**
 * Our title bar on Windows and Linux: dragging moves the window, a double-click
 * maximises or restores it. The drag starts only once the pointer moves: a
 * window manager takes the pointer as soon as a drag starts, so starting on
 * the first press would swallow the second click of a double-click.
 */
export function barDrag(win: WindowApi) {
  return {
    onMouseDown(e: ReactMouseEvent<HTMLElement>) {
      if (e.button !== 0 || onControl(e)) return;
      e.preventDefault(); // no text selection
      const { clientX: x, clientY: y } = e;
      const stop = () => {
        window.removeEventListener("mousemove", move);
        window.removeEventListener("mouseup", stop);
      };
      const move = (m: MouseEvent) => {
        if (!(m.buttons & 1)) return stop();
        if (Math.abs(m.clientX - x) + Math.abs(m.clientY - y) < 4) return;
        stop();
        void win.startDragging().catch(() => {});
      };
      window.addEventListener("mousemove", move);
      window.addEventListener("mouseup", stop);
    },
    onDoubleClick(e: ReactMouseEvent<HTMLElement>) {
      if (onControl(e)) return;
      void win.toggleMaximize().catch(() => {});
    },
  };
}
