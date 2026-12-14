import type { SetupAgent } from "../backend/types";

/** What to run once so an agent starts `drakos mcp`. */
export const SETUP_COMMANDS: Record<SetupAgent, string> = {
  "Claude Code": "claude mcp add drakos -- drakos mcp",
  Codex: "codex mcp add drakos -- drakos mcp",
};

/** The file name of a program path, Windows or Unix. */
export const programName = (path: string) => path.split(/[\\/]/).pop() || path;
