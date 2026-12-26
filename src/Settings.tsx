import { useState } from "react";
import { api } from "./api";
import { KeyRecorder } from "./Editor";
import type { Config, Snapshot, Status } from "./types";

const MODES: [Config["mode"], string, string][] = [
  ["agent", "Agent 模式", "按键对应快捷键、语音和审批，可以按软件切换配置。"],
  ["mouse", "鼠标模式", "整个手柄当作一只鼠标，控制整个电脑屏幕。"],
];

interface Props {
  info: Snapshot;
  config: Config;
  status: Status;
  update: (c: Config) => void;
  replace: (c: Config) => void;
  report: (m: string) => void;
}

export function Settings({ info, config, status, update, replace, report }: Props) {
  const [autostart, setAutostart] = useState(info.autostart);
  const [resetting, setResetting] = useState(false);
  const set = (change: Partial<Config>) => update({ ...config, ...change });
  const fail = (e: unknown) => report(String(e));
  const windows = info.platform === "windows";
  const range = (label: string, key: "hold_ms" | "double_ms" | "trigger_threshold" | "deadzone", min: number, max: number, step: number) => (
    <label className="field">
      <span>{label}</span>
      <input type="range" min={min} max={max} step={step} value={config[key]} onChange={(e) => set({ [key]: Number(e.target.value) })} />
    </label>
  );
  // The speed belongs to whichever stick does the job.
  const speed = (label: string, mode: "mouse" | "scroll") => {
    const side = (["left_stick", "right_stick"] as const).find((s) => config.mouse[s].mode === mode);
    if (!side) return null;
    const stick = config.mouse[side];
    return (
      <label className="field">
        <span>{label} {stick.speed.toFixed(1)} 倍</span>
        <input type="range" min={0.2} max={3} step={0.1} value={stick.speed} onChange={(e) => set({ mouse: { ...config.mouse, [side]: { ...stick, speed: Number(e.target.value) } } })} />
      </label>
    );
  };
  return (
    <div className="page">
      <h1>设置</h1>
      <section className="card">
        <h2>手柄模式</h2>
        <div className="modes" role="radiogroup" aria-label="手柄模式">
          {MODES.map(([mode, name, text]) => (
            <label key={mode} className={config.mode === mode ? "current" : undefined}>
              <input type="radio" name="mode" checked={config.mode === mode} onChange={() => set({ mode })} />
              <b>{name}</b>
              <span>{text}</span>
            </label>
          ))}
        </div>
        {config.mode === "mouse" && (
          <>
            {speed("指针速度", "mouse")}
            {speed("滚动速度", "scroll")}
            <p className="note">左摇杆移动指针，右摇杆滚动。A 或 RT 是左键，按住不放可以拖动；B 是右键，按下左摇杆是中键。有 Agent 审批时按 Y 同意、X 拒绝。这些键都可以在“键位”页修改。鼠标模式在所有软件里都一样，包括这个窗口，所以用手柄就能切换回来。</p>
          </>
        )}
      </section>
      <section className="card">
        <h2>语音输入</h2>
        {windows && (
          <label className="field">
            <span>方式</span>
            <select value={config.voice.mode} onChange={(e) => set({ voice: { ...config.voice, mode: e.target.value as Config["voice"]["mode"] } })}>
              <option value="doubao">豆包输入法：用着别的输入法也能直接说</option>
              <option value="keys">其他输入法：按住快捷键</option>
            </select>
          </label>
        )}
        {config.voice.mode === "doubao" ? (
          <p className="note">不用先切换到豆包，工具栏没有显示也可以：按下时自动换成豆包，说完换回原来的输入法。需要在豆包设置里打开“全局唤起语音”。豆包以管理员身份运行，因此语音组件也需要你在系统弹窗里允许一次，退出软件后它会一起关闭。</p>
        ) : (
          <div className="field">
            <span>语音快捷键，手柄按住多久它就按住多久</span>
            <KeyRecorder keys={config.voice.keys} onChange={(keys) => set({ voice: { ...config.voice, keys } })} />
          </div>
        )}
        <label className="check">
          <input type="checkbox" checked={config.voice.focus_input} onChange={(e) => set({ voice: { ...config.voice, focus_input: e.target.checked } })} />
          说话前自动选中输入框
        </label>
        <p className="note">没有选中任何输入框时，先选中当前窗口的主输入框，再开始录音。已经选中的输入框不会变。</p>
      </section>
      <section className="card">
        <h2>手柄</h2>
        <label className="field">
          <span>使用哪个手柄</span>
          <select value={status.chosen_pad ?? ""} onChange={(e) => api.choosePad(e.target.value === "" ? null : Number(e.target.value))}>
            <option value="">自动（最近按过的那个）</option>
            {status.pads.map((p) => <option key={p.id} value={p.id}>{p.name} #{p.id + 1}</option>)}
          </select>
        </label>
        {range(`按住 ${config.hold_ms} 毫秒算“按住”`, "hold_ms", 100, 800, 10)}
        {range(`${config.double_ms} 毫秒内再按一次算“双击”`, "double_ms", 150, 600, 10)}
        {range(`扳机按到 ${Math.round(config.trigger_threshold * 100)}% 时触发`, "trigger_threshold", 0.1, 0.95, 0.05)}
        {range(`摇杆死区 ${Math.round(config.deadzone * 100)}%（摇杆会自己漂移就调大）`, "deadzone", 0.05, 0.5, 0.01)}
        <label className="check">
          <input type="checkbox" checked={config.rumble} onChange={(e) => set({ rumble: e.target.checked })} />
          震动反馈
          <button type="button" className="quiet" onClick={() => api.testRumble()}>试一下</button>
        </label>
      </section>
      <section className="card">
        <h2>启动和退出</h2>
        <label className="check">
          <input
            type="checkbox"
            checked={autostart}
            onChange={(e) => {
              const on = e.target.checked;
              api.setAutostart(on).then(() => setAutostart(on)).catch(fail);
            }}
          />
          开机时在后台启动
        </label>
        <label className="check">
          <input type="checkbox" checked={config.close_to_tray} onChange={(e) => set({ close_to_tray: e.target.checked })} />
          关闭窗口后继续在托盘运行
        </label>
        <p className="note">{config.close_to_tray ? "关闭窗口后手柄、语音和审批照常工作。左键点托盘图标可以重新打开窗口；要完全退出，请右键托盘图标选“退出”。" : "关闭窗口就会完全退出，手柄马上恢复成普通手柄。"}</p>
      </section>
      <section className="card">
        <h2>备份</h2>
        <div className="actions">
          <button type="button" onClick={() => api.exportConfig().then((ok) => ok && report("配置已导出")).catch(fail)}>导出配置</button>
          <button type="button" onClick={() => api.importConfig().then((c) => { if (c) { replace(c); report("配置已导入"); } }).catch(fail)}>导入配置</button>
          {resetting ? (
            <>
              <button type="button" className="danger" onClick={() => { setResetting(false); api.resetConfig().then((c) => { replace(c); report("已恢复默认设置"); }).catch(fail); }}>确认，覆盖现有键位</button>
              <button type="button" onClick={() => setResetting(false)}>取消</button>
            </>
          ) : (
            <button type="button" onClick={() => setResetting(true)}>恢复默认设置</button>
          )}
        </div>
        <p className="note">版本 {info.version}</p>
      </section>
    </div>
  );
}
