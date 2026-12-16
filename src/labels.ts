import type { Action, Binding, Config, Control, MouseButton, Profile, StickMode } from "./types";

export const CONTROLS: Record<Control, string> = {
  a: "A", b: "B", x: "X", y: "Y", lb: "LB", rb: "RB", lt: "LT 扳机", rt: "RT 扳机", back: "Back", start: "Start",
  ls_click: "左摇杆按下", rs_click: "右摇杆按下",
  dpad_up: "十字键 上", dpad_down: "十字键 下", dpad_left: "十字键 左", dpad_right: "十字键 右",
  ls_up: "左摇杆 上", ls_down: "左摇杆 下", ls_left: "左摇杆 左", ls_right: "左摇杆 右",
  rs_up: "右摇杆 上", rs_down: "右摇杆 下", rs_left: "右摇杆 左", rs_right: "右摇杆 右",
};

export const GROUPS: { name: string; controls: Control[] }[] = [
  { name: "主按键", controls: ["a", "b", "x", "y"] },
  { name: "肩键和扳机", controls: ["lb", "rb", "lt", "rt"] },
  { name: "十字键", controls: ["dpad_up", "dpad_down", "dpad_left", "dpad_right"] },
  { name: "中间和摇杆按下", controls: ["back", "start", "ls_click", "rs_click"] },
];

export const STICK_CONTROLS = {
  left_stick: ["ls_up", "ls_down", "ls_left", "ls_right"],
  right_stick: ["rs_up", "rs_down", "rs_left", "rs_right"],
} as const satisfies Record<string, readonly Control[]>;

export const STICK_MODES: Record<StickMode, string> = { off: "不使用", scroll: "滚动页面", mouse: "移动鼠标", buttons: "当作四个按键" };

export const CLICKS: Record<MouseButton, string> = { left: "鼠标左键", right: "鼠标右键", middle: "鼠标中键" };

const mac = typeof navigator !== "undefined" && navigator.userAgent.includes("Mac");
const NAMES: Record<string, string> = {
  ControlLeft: "左 Ctrl", ControlRight: "右 Ctrl", ShiftLeft: "左 Shift", ShiftRight: "右 Shift",
  AltLeft: mac ? "左 Option" : "左 Alt", AltRight: mac ? "右 Option" : "右 Alt",
  MetaLeft: mac ? "左 Command" : "左 Win", MetaRight: mac ? "右 Command" : "右 Win",
  ArrowUp: "↑", ArrowDown: "↓", ArrowLeft: "←", ArrowRight: "→", Escape: "Esc", Space: "空格", Enter: "Enter", Tab: "Tab",
  Backspace: "退格", Delete: "Delete", Insert: "Insert", Home: "Home", End: "End", PageUp: "PageUp", PageDown: "PageDown", CapsLock: "CapsLock",
  Minus: "-", Equal: "=", BracketLeft: "[", BracketRight: "]", Semicolon: ";", Quote: "'", Backquote: "`", Backslash: "\\", Comma: ",", Period: ".", Slash: "/",
  AudioVolumeMute: "静音", AudioVolumeDown: "音量减", AudioVolumeUp: "音量加",
};

/** Every key the app can send; the same list as `keys.rs`. */
export const KEY_CODES: string[] = [
  ...Object.keys(NAMES),
  ..."ABCDEFGHIJKLMNOPQRSTUVWXYZ".split("").map((c) => `Key${c}`),
  ..."1234567890".split("").map((c) => `Digit${c}`),
  ...Array.from({ length: 20 }, (_, i) => `F${i + 1}`),
];
const KNOWN = new Set(KEY_CODES);
export const isKey = (code: string) => KNOWN.has(code);
export const keyName = (code: string) => NAMES[code] ?? code.replace(/^(Key|Digit)/, "");

const MODIFIER = /^(Control|Shift|Alt|Meta)/;
export const isModifier = (code: string) => MODIFIER.test(code);
/** Modifiers first, so they are down before the key they modify. */
export const sortKeys = (keys: string[]) => [...keys.filter(isModifier), ...keys.filter((k) => !isModifier(k))];
export const comboName = (keys: string[]) => keys.map(keyName).join(" + ");

export const NONE: Action = { type: "none" };
/** The profile in use, given its id from the status. */
export const profileInUse = (config: Config, id: string): Profile =>
  config.mode === "mouse" ? config.mouse : config.profiles.find((p) => p.id === id) ?? config.profiles[0];
export const bindingOf = (p: Profile, c: Control): Binding => p.bindings[c] ?? { press: NONE, hold: NONE, double: NONE };

export function isEmpty(a: Action): boolean {
  return a.type === "none" || (a.type === "keys" && a.keys.length === 0) || (a.type === "text" && a.text === "");
}

export function actionName(a: Action, config: Config): string {
  switch (a.type) {
    case "none": return "无";
    case "keys": return a.keys.length ? comboName(a.keys) : "未设置按键";
    case "text": return a.text ? `输入“${a.text.length > 12 ? a.text.slice(0, 12) + "…" : a.text}”` : "未设置文字";
    case "click": return CLICKS[a.button];
    case "voice": return "语音输入";
    case "approve": return "同意";
    case "reject": return "拒绝";
    case "switch_profile": return `切换到 ${config.profiles.find((p) => p.id === a.profile)?.name ?? "（已删除）"}`;
    case "toggle_pause": return "暂停 / 恢复映射";
  }
}

export function summary(p: Profile, c: Control, config: Config): string {
  const b = bindingOf(p, c);
  const parts = [
    !isEmpty(b.press) && actionName(b.press, config),
    !isEmpty(b.hold) && `按住：${actionName(b.hold, config)}`,
    !isEmpty(b.double) && `双击：${actionName(b.double, config)}`,
  ].filter(Boolean);
  return parts.join("，") || "—";
}
