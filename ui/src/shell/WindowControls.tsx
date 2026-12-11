import { useEffect, useState } from "react";
import { useAppInfo, useBackend } from "../backend/context";
import { labels } from "../lib/platform";

/**
 * Close, minimise and maximise, drawn like a Mac's. On macOS the system draws
 * the real ones in this spot, so this renders nothing there.
 */
export function WindowControls() {
  const backend = useBackend();
  const mac = labels(useAppInfo().platform).trafficLights;
  const [maximized, setMaximized] = useState(false);

  useEffect(() => {
    if (mac) return;
    let live = true;
    const refresh = () =>
      void backend.window
        .isMaximized()
        .then((m) => live && setMaximized(m))
        .catch(() => {});
    refresh();
    const off = backend.window.onResized(refresh);
    return () => {
      live = false;
      off();
    };
  }, [backend, mac]);

  if (mac) return null;
  const run = (f: () => Promise<void>) => () => void f().catch(() => {});
  const max = maximized ? "Restore" : "Maximise";
  return (
    <div className="wc" role="group" aria-label="Window">
      <button type="button" className="wc-close" aria-label="Close" title="Close" onClick={run(() => backend.window.close())}>
        <Glyph d="M3 3l4 4M7 3l-4 4" />
      </button>
      <button type="button" className="wc-min" aria-label="Minimise" title="Minimise" onClick={run(() => backend.window.minimize())}>
        <Glyph d="M2.5 5h5" />
      </button>
      <button type="button" className="wc-max" aria-label={max} title={max} onClick={run(() => backend.window.toggleMaximize())}>
        <Glyph d={maximized ? "M3 5h4" : "M5 2.5v5M2.5 5h5"} />
      </button>
    </div>
  );
}

function Glyph({ d }: { d: string }) {
  return (
    <svg viewBox="0 0 10 10" width="8" height="8" aria-hidden="true">
      <path d={d} stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" fill="none" />
    </svg>
  );
}
