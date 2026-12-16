// Sample data for working on the UI in a browser. Not part of the packaged app.
import type { AgentInfo, Binding, Config, Control, Profile, Snapshot } from "./types";

const none = { type: "none" } as const;
const press = (a: Binding["press"]): Binding => ({ press: a, hold: none, double: none });
const keys = (...k: string[]) => press({ type: "keys", keys: k });
const click = (button: "left" | "right" | "middle") => press({ type: "click", button });
const mouse: Profile = {
  id: "mouse-mode", name: "鼠标模式", apps: [], approve_keys: [], reject_keys: [],
  left_stick: { mode: "mouse", speed: 1, invert: false }, right_stick: { mode: "scroll", speed: 1, invert: false },
  bindings: {
    a: click("left"), rt: click("left"), b: click("right"), ls_click: click("middle"), y: press({ type: "approve" }), x: press({ type: "reject" }),
    lt: { press: none, hold: { type: "voice" }, double: none }, lb: keys("ShiftLeft", "Tab"), rb: keys("Tab"), start: keys("Enter"), back: keys("Escape"),
    dpad_up: keys("ArrowUp"), dpad_down: keys("ArrowDown"), dpad_left: keys("ArrowLeft"), dpad_right: keys("ArrowRight"), rs_click: press({ type: "toggle_pause" }),
  },
};
const config: Config = {
  version: 3, mode: "agent", mouse, default_profile: "default", voice: { mode: "doubao", keys: ["AltRight"], focus_input: true },
  hold_ms: 220, double_ms: 260, trigger_threshold: 0.35, deadzone: 0.18, rumble: true,
  approval_wait_secs: 45, approval_recent_minutes: 5, close_to_tray: true, grok_bot: true, antigravity_all_commands: false,
  profiles: [
    {
      id: "default", name: "默认", apps: [], approve_keys: [], reject_keys: [],
      left_stick: { mode: "scroll", speed: 1, invert: false }, right_stick: { mode: "off", speed: 1, invert: false },
      bindings: {
        a: { press: none, hold: { type: "voice" }, double: none }, b: press({ type: "approve" }), y: press({ type: "approve" }), x: press({ type: "reject" }),
        lb: keys("ShiftLeft", "Tab"), rb: keys("Tab"), start: keys("Enter"), back: keys("Escape"),
        dpad_up: keys("ArrowUp"), dpad_down: keys("ArrowDown"), dpad_left: keys("ArrowLeft"), dpad_right: keys("ArrowRight"), rs_click: press({ type: "toggle_pause" }),
      },
    },
    { id: "codex", name: "Codex", apps: ["codex"], approve_keys: ["Enter"], reject_keys: ["Escape"], bindings: {}, left_stick: { mode: "scroll", speed: 1, invert: false }, right_stick: { mode: "buttons", speed: 1, invert: false } },
  ],
};
const snapshot: Snapshot = {
  config, warning: null, autostart: false, platform: "windows", version: "0.3.0",
  approval: { id: 1, agent: "Claude", project: "vibe-remote", title: "运行命令", detail: "pnpm test && cargo test -p vibe-remote-core", truncated: false, more: 1 },
  status: { pads: [{ id: 0, name: "Xbox Controller" }], pad: 0, chosen_pad: null, pressed: [], axes: [0, 0, 0, 0, 0, 0], paused: false, preview: true, profile: "default", forced_profile: null, app: "codex", helper: "ready", toolbar: true, talking: false },
};
let agents: AgentInfo[] = [
  { agent: "claude", file: "C:\\Users\\me\\.claude\\settings.json", connected: true, outdated: false, preview: '{\n  "hooks": { "PermissionRequest": [] }\n}', error: null },
  { agent: "codex", file: "C:\\Users\\me\\.codex\\hooks.json", connected: false, outdated: false, preview: '{\n  "hooks": { "PermissionRequest": [] }\n}', error: null },
  { agent: "antigravity", file: "C:\\Users\\me\\.gemini\\config\\hooks.json", connected: true, outdated: false, preview: "{}", error: null },
  { agent: "dsh", file: "C:\\Users\\me\\.dsh\\cordis.patch.yml", connected: false, outdated: false, preview: "- insert:\n    - id: vibe-remote-approval\n      name: './vibe-remote/approval.mjs'\n", error: null },
];
const handlers = new Map<string, Set<(p: unknown) => void>>();
const emit = (event: string, payload: unknown) => handlers.get(event)?.forEach((h) => h(payload));
const status = (change: Partial<Snapshot["status"]>) => emit("status", (snapshot.status = { ...snapshot.status, ...change }));

export function on(event: string, handler: (p: unknown) => void) {
  if (!handlers.has(event)) handlers.set(event, new Set());
  handlers.get(event)!.add(handler);
  return () => void handlers.get(event)!.delete(handler);
}

export async function call(name: string, args: Record<string, unknown> = {}): Promise<unknown> {
  switch (name) {
    case "snapshot": return structuredClone(snapshot);
    case "save_config": return (snapshot.config = args.config as Config);
    case "agents": return agents;
    case "connect_agent": return (agents = agents.map((a) => (a.agent === args.agent ? { ...a, connected: args.on as boolean } : a)));
    case "toggle_pause": return status({ paused: !snapshot.status.paused });
    case "force_profile": return status({ forced_profile: args.id as string | null, profile: (args.id as string | null) ?? "default" });
    case "decide": return emit("approval", null);
    default: return null;
  }
}

Object.assign(window, { demoPress: (c: Control[]) => status({ pressed: c }), demoNotice: (t: string) => emit("notice", t) });
