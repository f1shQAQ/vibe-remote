import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { AgentInfo, Approval, Config, Snapshot, Status } from "./types";

/** In a plain browser (`pnpm dev`) the UI runs on sample data. */
const demo = import.meta.env.DEV && !isTauri() ? import("./demo") : null;

async function call<T>(name: string, args?: Record<string, unknown>): Promise<T> {
  if (demo) return (await demo).call(name, args) as T;
  return invoke<T>(name, args);
}

export function on<T>(event: "status" | "approval" | "notice", handler: (payload: T) => void): () => void {
  if (demo) {
    const off = demo.then((d) => d.on(event, handler as (p: unknown) => void));
    return () => void off.then((f) => f());
  }
  const off = listen<T>(event, (e) => handler(e.payload));
  return () => void off.then((f) => f());
}

export const api = {
  snapshot: () => call<Snapshot>("snapshot"),
  saveConfig: (config: Config) => call<Config>("save_config", { config }),
  resetConfig: () => call<Config>("reset_config"),
  exportConfig: () => call<boolean>("export_config"),
  importConfig: () => call<Config | null>("import_config"),
  togglePause: () => call<void>("toggle_pause"),
  forceProfile: (id: string | null) => call<void>("force_profile", { id }),
  choosePad: (id: number | null) => call<void>("choose_pad", { id }),
  launchVoice: () => call<void>("launch_voice"),
  testRumble: () => call<void>("test_rumble"),
  decide: (id: number, allow: boolean) => call<boolean>("decide", { id, allow }),
  setAutostart: (on: boolean) => call<void>("set_autostart", { on }),
  agents: () => call<AgentInfo[]>("agents"),
  connectAgent: (agent: string, on: boolean) => call<AgentInfo[]>("connect_agent", { agent, on }),
  showOverlay: (height: number) => call<void>("show_overlay", { height }),
  hideOverlay: () => call<void>("hide_overlay"),
};

export type { AgentInfo, Approval, Config, Snapshot, Status };
