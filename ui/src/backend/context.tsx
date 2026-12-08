import { createContext, useContext, type ReactNode } from "react";
import type { Backend } from "./types";
import type { AppInfo } from "../lib/appInfo";

interface Ctx {
  backend: Backend;
  info: AppInfo;
}

const BackendContext = createContext<Ctx | null>(null);

export function BackendProvider({ backend, info, children }: Ctx & { children: ReactNode }) {
  return <BackendContext.Provider value={{ backend, info }}>{children}</BackendContext.Provider>;
}

function useCtx(): Ctx {
  const ctx = useContext(BackendContext);
  if (!ctx) throw new Error("BackendProvider missing");
  return ctx;
}

export const useBackend = () => useCtx().backend;
export const useAppInfo = () => useCtx().info;
