export type Control =
  | "a" | "b" | "x" | "y" | "lb" | "rb" | "lt" | "rt" | "back" | "start" | "ls_click" | "rs_click"
  | "dpad_up" | "dpad_down" | "dpad_left" | "dpad_right"
  | "ls_up" | "ls_down" | "ls_left" | "ls_right" | "rs_up" | "rs_down" | "rs_left" | "rs_right";

export type MouseButton = "left" | "right" | "middle";

export type Action =
  | { type: "none" }
  | { type: "keys"; keys: string[] }
  | { type: "text"; text: string }
  | { type: "click"; button: MouseButton }
  | { type: "voice" }
  | { type: "approve" }
  | { type: "reject" }
  | { type: "switch_profile"; profile: string }
  | { type: "toggle_pause" };

export type Slot = "press" | "hold" | "double";
export type Binding = Record<Slot, Action>;
export type StickMode = "off" | "scroll" | "mouse" | "buttons";
export interface Stick { mode: StickMode; speed: number; invert: boolean }
export type StickSide = "left_stick" | "right_stick";

export interface Profile {
  id: string;
  name: string;
  apps: string[];
  bindings: Partial<Record<Control, Binding>>;
  left_stick: Stick;
  right_stick: Stick;
  approve_keys: string[];
  reject_keys: string[];
}

export interface Config {
  version: number;
  mode: "agent" | "mouse";
  /** The only profile used in mouse mode. */
  mouse: Profile;
  default_profile: string;
  profiles: Profile[];
  voice: { mode: "doubao" | "keys"; keys: string[]; focus_input: boolean };
  hold_ms: number;
  double_ms: number;
  trigger_threshold: number;
  deadzone: number;
  rumble: boolean;
  approval_wait_secs: number;
  approval_recent_minutes: number;
  close_to_tray: boolean;
  grok_bot: boolean;
  antigravity_all_commands: boolean;
}

export interface Status {
  pads: { id: number; name: string }[];
  pad: number | null;
  chosen_pad: number | null;
  pressed: Control[];
  axes: [number, number, number, number, number, number];
  paused: boolean;
  preview: boolean;
  profile: string;
  forced_profile: string | null;
  app: string;
  helper: "off" | "starting" | "ready" | "denied";
  toolbar: boolean;
  talking: boolean;
}

export interface Approval { id: number; agent: string; project: string; title: string; detail: string; truncated: boolean; more: number }

export interface Snapshot {
  config: Config;
  status: Status;
  approval: Approval | null;
  warning: string | null;
  autostart: boolean;
  platform: string;
  version: string;
}

export interface AgentInfo {
  agent: "claude" | "codex" | "antigravity" | "dsh";
  file: string;
  connected: boolean;
  outdated: boolean;
  preview: string;
  error: string | null;
}
