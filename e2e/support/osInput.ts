// Real operating-system input for the frameless window. WebDriver clicks are
// events inside the page: they can press our buttons, but they can't drag or
// resize a window, which needs the OS to see a real held mouse button.
// Linux: xdotool under Xvfb with a window manager (Openbox, see ci.yml).
// Windows: win-input.ps1 (SetCursorPos + SendInput).
import { spawnSync } from "node:child_process";
import path from "node:path";

export interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}
export interface Point {
  x: number;
  y: number;
}

const win = process.platform === "win32";
const ps1 = path.join(import.meta.dirname, "win-input.ps1");

/** Longest one OS-input step may take. `xdotool search --sync` waits for a
 *  window forever, and spawnSync blocks the test's own timers, so a missing
 *  window would otherwise hang the job instead of failing the test. */
const STEP_MS = 20_000;

function run(cmd: string, args: string[]): string {
  const r = spawnSync(cmd, args, { encoding: "utf8", timeout: STEP_MS, killSignal: "SIGKILL" });
  if (r.error || r.signal || r.status !== 0) {
    const why = r.signal ? `timed out after ${STEP_MS / 1000} s` : r.stderr || r.error;
    throw new Error(`${cmd} ${args.join(" ")} failed: ${why}`);
  }
  return r.stdout.trim();
}

const ps = (...args: (string | number)[]) => run("powershell", ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", ps1, ...args.map(String)]);
const xdo = (...args: (string | number)[]) => run("xdotool", args.map(String));

/** The Drakos window's X id (Linux). */
const xid = () => xdo("search", "--sync", "--name", "^Drakos$").split("\n")[0]!;

/** The window's content area in screen pixels. */
export function windowRect(): Rect {
  if (win) return JSON.parse(ps("rect")) as Rect;
  const g = Object.fromEntries(
    xdo("getwindowgeometry", "--shell", xid())
      .split("\n")
      .map((l) => l.split("=") as [string, string]),
  );
  return { x: Number(g.X), y: Number(g.Y), width: Number(g.WIDTH), height: Number(g.HEIGHT) };
}

/** Press, move in steps, release: a real drag. */
export function drag(from: Point, to: Point) {
  if (win) return void ps("drag", from.x, from.y, to.x, to.y);
  const steps: (string | number)[] = [];
  for (let i = 1; i <= 20; i++) {
    steps.push("mousemove", Math.round(from.x + ((to.x - from.x) * i) / 20), Math.round(from.y + ((to.y - from.y) * i) / 20), "sleep", 0.02);
  }
  // A first small step past the app's 4 px drag threshold, then a pause while the
  // window manager's move or resize starts, then the rest of the way.
  const first = [from.x + Math.sign(to.x - from.x) * 4, from.y + Math.sign(to.y - from.y) * 4];
  xdo("mousemove", from.x, from.y, "sleep", 0.15, "mousedown", 1, "sleep", 0.15, "mousemove", ...first, "sleep", 0.4, ...steps, "sleep", 0.15, "mouseup", 1, "sleep", 0.3);
}

export function doubleClick(at: Point) {
  if (win) return void ps("dblclick", at.x, at.y);
  xdo("mousemove", at.x, at.y, "sleep", 0.15, "click", "--repeat", 2, "--delay", 60, 1, "sleep", 0.3);
}

/** Minimised and maximised, as the OS (or window manager) sees them. */
export function windowState(): { minimized: boolean; maximized: boolean } {
  if (win) return JSON.parse(ps("state")) as { minimized: boolean; maximized: boolean };
  const state = run("xprop", ["-id", xid(), "_NET_WM_STATE"]);
  return { minimized: state.includes("_NET_WM_STATE_HIDDEN"), maximized: state.includes("_NET_WM_STATE_MAXIMIZED_VERT") };
}

/** Windows only: what's under each point (window class, owner, hit-test), for failure reports. */
export function probe(points: Point[]): string {
  return win ? ps("probe", ...points.flatMap((p) => [p.x, p.y])) : "";
}

/** Bring a minimised window back. */
export function restore() {
  if (win) return void ps("restore");
  xdo("windowactivate", "--sync", xid());
}
