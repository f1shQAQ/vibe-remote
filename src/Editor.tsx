import { useEffect, useRef, useState } from "react";
import type { Target } from "./Controller";
import { bindingOf, CLICKS, comboName, CONTROLS, isEmpty, isKey, KEY_CODES, keyName, NONE, sortKeys, STICK_CONTROLS, STICK_MODES } from "./labels";
import type { Action, Config, Control, MouseButton, Profile, Slot, StickMode } from "./types";

/** Records a shortcut. Keys the system keeps for itself can be added from the list. */
export function KeyRecorder({ keys, onChange }: { keys: string[]; onChange: (keys: string[]) => void }) {
  const [recording, setRecording] = useState(false);
  const held = useRef<string[]>([]);
  const [live, setLive] = useState<string[]>([]);
  const done = useRef(onChange);
  done.current = onChange;

  useEffect(() => {
    if (!recording) return;
    held.current = [];
    setLive([]);
    const down = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (isKey(e.code) && !held.current.includes(e.code)) {
        held.current = sortKeys([...held.current, e.code]);
        setLive(held.current);
      }
    };
    // The first release ends it, with everything that was down at that moment.
    const up = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (held.current.length) done.current(held.current);
      setRecording(false);
    };
    const stop = () => setRecording(false);
    window.addEventListener("keydown", down, true);
    window.addEventListener("keyup", up, true);
    window.addEventListener("blur", stop);
    return () => {
      window.removeEventListener("keydown", down, true);
      window.removeEventListener("keyup", up, true);
      window.removeEventListener("blur", stop);
    };
  }, [recording]);

  return (
    <div className="recorder">
      <button type="button" className={recording ? "record recording" : "record"} onClick={() => setRecording(!recording)}>
        {recording ? comboName(live) || "请按下快捷键…" : keys.length ? comboName(keys) : "点击录制快捷键"}
      </button>
      <select
        aria-label="手动添加按键"
        value=""
        onChange={(e) => onChange(sortKeys([...keys.filter((k) => k !== e.target.value), e.target.value]))}
      >
        <option value="" disabled>添加按键</option>
        {KEY_CODES.map((k) => <option key={k} value={k}>{keyName(k)}</option>)}
      </select>
      {keys.length > 0 && <button type="button" className="quiet" onClick={() => onChange([])}>清除</button>}
    </div>
  );
}

const TYPES: [Action["type"], string][] = [
  ["none", "无"],
  ["keys", "按键或快捷键"],
  ["click", "鼠标点击"],
  ["voice", "语音输入"],
  ["approve", "同意审批"],
  ["reject", "拒绝审批"],
  ["text", "输入一段文字"],
  ["switch_profile", "切换配置"],
  ["toggle_pause", "暂停 / 恢复映射"],
];

function ActionEditor({ action, config, profile, onChange }: { action: Action; config: Config; profile: Profile; onChange: (a: Action) => void }) {
  const pick = (type: Action["type"]) => {
    if (type === "keys") onChange({ type, keys: [] });
    else if (type === "text") onChange({ type, text: "" });
    else if (type === "click") onChange({ type, button: "left" });
    else if (type === "switch_profile") onChange({ type, profile: (config.profiles.find((p) => p.id !== profile.id) ?? profile).id });
    else onChange({ type });
  };
  return (
    <>
      <select value={action.type} onChange={(e) => pick(e.target.value as Action["type"])}>
        {TYPES.filter(([t]) => t !== "switch_profile" || config.mode !== "mouse" || action.type === t).map(([t, name]) => <option key={t} value={t}>{name}</option>)}
      </select>
      {action.type === "keys" && <KeyRecorder keys={action.keys} onChange={(keys) => onChange({ type: "keys", keys })} />}
      {action.type === "click" && (
        <select aria-label="鼠标按键" value={action.button} onChange={(e) => onChange({ type: "click", button: e.target.value as MouseButton })}>
          {Object.entries(CLICKS).map(([b, name]) => <option key={b} value={b}>{name}</option>)}
        </select>
      )}
      {action.type === "text" && (
        <textarea rows={3} value={action.text} placeholder="例如：继续" onChange={(e) => onChange({ type: "text", text: e.target.value })} />
      )}
      {action.type === "switch_profile" && (
        <select value={action.profile} onChange={(e) => onChange({ type: "switch_profile", profile: e.target.value })}>
          {config.profiles.map((p) => <option key={p.id} value={p.id}>{p.name}</option>)}
        </select>
      )}
    </>
  );
}

const SLOTS: [Slot, string][] = [["press", "按下"], ["hold", "按住"], ["double", "双击"]];

function ButtonEditor({ control, config, profile, onChange }: { control: Control; config: Config; profile: Profile; onChange: (p: Profile) => void }) {
  const binding = bindingOf(profile, control);
  const set = (slot: Slot, a: Action) => onChange({ ...profile, bindings: { ...profile.bindings, [control]: { ...binding, [slot]: a } } });
  const separate = !isEmpty(binding.hold) || !isEmpty(binding.double);
  return (
    <>
      {SLOTS.map(([slot, name]) => (
        <fieldset key={slot} className={isEmpty(binding[slot]) ? "slot" : "slot filled"}>
          <legend>{name}</legend>
          <ActionEditor action={binding[slot]} config={config} profile={profile} onChange={(a) => set(slot, a)} />
        </fieldset>
      ))}
      <p className="note">
        {separate
          ? "设置了“按住”或“双击”后，“按下”的动作会在松手后才执行，用来区分这几种操作。"
          : "只设置“按下”时，按键会一直按到你松手，和真键盘一样。"}
      </p>
      {(separate || !isEmpty(binding.press)) && (
        <button type="button" className="quiet" onClick={() => onChange({ ...profile, bindings: { ...profile.bindings, [control]: { press: NONE, hold: NONE, double: NONE } } })}>
          清空这个键
        </button>
      )}
    </>
  );
}

interface EditorProps {
  target: Target;
  config: Config;
  profile: Profile;
  onChange: (p: Profile) => void;
  onSelect: (t: Target) => void;
}

export function Editor({ target, config, profile, onChange, onSelect }: EditorProps) {
  if (target !== "left_stick" && target !== "right_stick") {
    return (
      <section className="editor" key={target}>
        <h2>{CONTROLS[target]}</h2>
        <ButtonEditor control={target} config={config} profile={profile} onChange={onChange} />
      </section>
    );
  }
  const stick = profile[target];
  const set = (change: Partial<typeof stick>) => onChange({ ...profile, [target]: { ...stick, ...change } });
  return (
    <section className="editor">
      <h2>{target === "left_stick" ? "左摇杆" : "右摇杆"}</h2>
      <label className="field">
        <span>用途</span>
        <select value={stick.mode} onChange={(e) => set({ mode: e.target.value as StickMode })}>
          {Object.entries(STICK_MODES).map(([m, name]) => <option key={m} value={m}>{name}</option>)}
        </select>
      </label>
      {(stick.mode === "scroll" || stick.mode === "mouse") && (
        <>
          <label className="field">
            <span>速度 {stick.speed.toFixed(1)} 倍</span>
            <input type="range" min={0.2} max={3} step={0.1} value={stick.speed} onChange={(e) => set({ speed: Number(e.target.value) })} />
          </label>
          <label className="check">
            <input type="checkbox" checked={stick.invert} onChange={(e) => set({ invert: e.target.checked })} />
            上下方向反过来
          </label>
        </>
      )}
      {stick.mode === "buttons" && (
        <div className="directions">
          {STICK_CONTROLS[target].map((c) => <button type="button" key={c} onClick={() => onSelect(c)}>{CONTROLS[c]}</button>)}
        </div>
      )}
      {stick.mode === "buttons" && <p className="note">点一个方向，为它设置动作。</p>}
    </section>
  );
}
