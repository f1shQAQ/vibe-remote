import { useCallback, useEffect, useRef, useState } from "react";
import { Agents } from "./Agents";
import { api, on } from "./api";
import { Controller, type Target } from "./Controller";
import { Editor, KeyRecorder } from "./Editor";
import { bindingOf, CONTROLS, GROUPS, isEmpty, STICK_MODES, summary } from "./labels";
import { Settings } from "./Settings";
import type { Config, Control, Profile, Snapshot, Status } from "./types";

type Page = "mapping" | "agents" | "settings";
const PAGES: [Page, string][] = [["mapping", "键位"], ["agents", "Agent 审批"], ["settings", "设置"]];

/** Keeps the config on screen and writes changes shortly after the last one. */
function useConfig(report: (message: string) => void) {
  const [config, setConfig] = useState<Config | null>(null);
  const pending = useRef<Config | null>(null);
  const timer = useRef(0);
  const flush = useCallback(() => {
    clearTimeout(timer.current);
    const next = pending.current;
    pending.current = null;
    if (next) api.saveConfig(next).catch((e) => report(String(e)));
  }, [report]);
  const update = useCallback((next: Config) => {
    setConfig(next);
    pending.current = next;
    clearTimeout(timer.current);
    timer.current = window.setTimeout(flush, 250);
  }, [flush]);
  useEffect(() => {
    window.addEventListener("blur", flush);
    return () => window.removeEventListener("blur", flush);
  }, [flush]);
  return { config, setConfig, update };
}

export function App() {
  const [info, setInfo] = useState<Snapshot | null>(null);
  const [status, setStatus] = useState<Status | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [page, setPage] = useState<Page>("mapping");
  const { config, setConfig, update } = useConfig(setMessage);

  useEffect(() => {
    let live = true;
    const offStatus = on<Status>("status", setStatus);
    const offNotice = on<string>("notice", setMessage);
    api.snapshot().then((s) => {
      if (!live) return;
      setInfo(s);
      setConfig(s.config);
      setStatus((newer) => newer ?? s.status);
      if (s.warning) setMessage(s.warning);
    }).catch((e) => setMessage(String(e)));
    return () => {
      live = false;
      offStatus();
      offNotice();
    };
  }, [setConfig]);

  useEffect(() => {
    if (!message) return;
    const t = setTimeout(() => setMessage(null), 6000);
    return () => clearTimeout(t);
  }, [message]);

  if (!info || !status || !config) return <div className="loading">{message ?? "正在启动…"}</div>;
  const pad = status.pads.find((p) => p.id === status.pad);
  return (
    <div className="app">
      <header>
        <nav>
          {PAGES.map(([id, name]) => (
            <button type="button" key={id} aria-current={page === id ? "page" : undefined} onClick={() => setPage(id)}>{name}</button>
          ))}
        </nav>
        <div className="state">
          <span className={pad ? "dot good" : "dot"}>{pad ? "手柄已连接" : "没有检测到手柄"}</span>
          {config.mode === "mouse" && <span className="dot good">鼠标模式</span>}
          {config.voice.mode === "doubao" && <VoiceState status={status} />}
          <button type="button" className={status.paused ? "primary" : ""} onClick={() => api.togglePause()}>{status.paused ? "恢复映射" : "暂停映射"}</button>
        </div>
      </header>
      <main>
        {page === "mapping" && <Mapping config={config} status={status} update={update} />}
        {page === "agents" && <Agents platform={info.platform} config={config} update={update} report={setMessage} />}
        {page === "settings" && <Settings info={info} config={config} status={status} update={update} replace={setConfig} report={setMessage} />}
      </main>
      {message && <div className="toast" role="status">{message}<button type="button" className="quiet" onClick={() => setMessage(null)}>关闭</button></div>}
    </div>
  );
}

function VoiceState({ status }: { status: Status }) {
  if (status.talking) return <span className="dot live">正在听</span>;
  if (status.helper === "ready") return status.toolbar ? <span className="dot good">语音就绪</span> : <span className="dot warn">豆包输入法没有运行</span>;
  if (status.helper === "starting") return <span className="dot warn">等待允许语音组件</span>;
  return <button type="button" onClick={() => api.launchVoice()}>启用语音</button>;
}

function Mapping({ config, status, update }: { config: Config; status: Status; update: (c: Config) => void }) {
  const [profileId, setProfileId] = useState(status.profile);
  const [target, setTarget] = useState<Target>("a");
  const mouse = config.mode === "mouse";
  const profile = mouse ? config.mouse : config.profiles.find((p) => p.id === profileId) ?? config.profiles[0];
  const change = (p: Profile) => update(mouse ? { ...config, mouse: p } : { ...config, profiles: config.profiles.map((x) => (x.id === p.id ? p : x)) });

  // Pressing a button on the pad selects it here.
  const before = useRef<Control[]>(status.pressed);
  useEffect(() => {
    const fresh = status.pressed.filter((c) => !before.current.includes(c));
    before.current = status.pressed;
    if (status.preview && fresh.length) setTarget(fresh[fresh.length - 1]);
  }, [status.pressed, status.preview]);

  const bound = (t: Target) => {
    if (t === "left_stick" || t === "right_stick") return profile[t].mode !== "off";
    const b = bindingOf(profile, t);
    return !isEmpty(b.press) || !isEmpty(b.hold) || !isEmpty(b.double);
  };
  const add = () => {
    const id = crypto.randomUUID();
    update({ ...config, profiles: [...config.profiles, { ...structuredClone(profile), id, name: `${profile.name} 副本`, apps: [] }] });
    setProfileId(id);
  };
  return (
    <div className="mapping">
      <div className="left">
        {mouse ? <p className="note">正在使用鼠标模式，所有软件共用这一套键位。想改回 Agent 模式的键位，请先在“设置”里切换。</p> : <div className="profiles" role="tablist">
          {config.profiles.map((p) => (
            <button type="button" role="tab" key={p.id} aria-selected={p.id === profile.id} onClick={() => setProfileId(p.id)}>
              {p.name}{p.id === status.profile && <small>使用中</small>}
            </button>
          ))}
          <button type="button" className="quiet" onClick={add}>复制一份</button>
        </div>}
        <Controller status={status} selected={target} bound={bound} onSelect={setTarget} />
        <p className="note center">{mouse ? "在图上点一个键就能修改。鼠标模式下，手柄在这个窗口里也是鼠标。" : "按一下手柄上的键，或在图上点它，就能修改。这个窗口在前台时，手柄只显示按键，不会触发动作。"}</p>
        <div className="overview">
          {GROUPS.map((g) => (
            <div key={g.name}>
              <h3>{g.name}</h3>
              {g.controls.map((c) => (
                <button type="button" key={c} className={c === target ? "row current" : "row"} onClick={() => setTarget(c)}>
                  <b>{CONTROLS[c]}</b><span>{summary(profile, c, config)}</span>
                </button>
              ))}
            </div>
          ))}
          <div>
            <h3>摇杆</h3>
            {(["left_stick", "right_stick"] as const).map((s) => (
              <button type="button" key={s} className={s === target ? "row current" : "row"} onClick={() => setTarget(s)}>
                <b>{s === "left_stick" ? "左摇杆" : "右摇杆"}</b><span>{STICK_MODES[profile[s].mode]}</span>
              </button>
            ))}
          </div>
        </div>
      </div>
      <aside>
        <Editor target={target} config={config} profile={profile} onChange={change} onSelect={setTarget} />
        {!mouse && <ProfileEditor config={config} profile={profile} status={status} update={update} change={change} onRemoved={() => setProfileId(config.default_profile)} />}
      </aside>
    </div>
  );
}

interface ProfileProps {
  config: Config;
  profile: Profile;
  status: Status;
  update: (c: Config) => void;
  change: (p: Profile) => void;
  onRemoved: () => void;
}

function ProfileEditor({ config, profile, status, update, change, onRemoved }: ProfileProps) {
  const isDefault = profile.id === config.default_profile;
  const [app, setApp] = useState("");
  const addApp = (name: string) => {
    const n = name.trim().toLowerCase().replace(/\.exe$/, "");
    if (n && !profile.apps.includes(n)) change({ ...profile, apps: [...profile.apps, n] });
    setApp("");
  };
  const forced = status.forced_profile === profile.id;
  return (
    <section className="editor">
      <h2>配置：{profile.name}</h2>
      <label className="field"><span>名称</span><input value={profile.name} onChange={(e) => change({ ...profile, name: e.target.value })} /></label>
      {isDefault ? (
        <p className="note">这是默认配置，没有匹配到其他配置时使用。想给某个软件单独设置，先点上面的“复制一份”。</p>
      ) : (
        <div className="field">
          <span>这些软件在前台时自动使用</span>
          <div className="chips">
            {profile.apps.map((a) => (
              <button type="button" key={a} title="移除" onClick={() => change({ ...profile, apps: profile.apps.filter((x) => x !== a) })}>{a} ×</button>
            ))}
            {status.app && !profile.apps.includes(status.app) && <button type="button" className="quiet" onClick={() => addApp(status.app)}>添加刚才的 {status.app}</button>}
          </div>
          <form onSubmit={(e) => { e.preventDefault(); addApp(app); }}>
            <input value={app} placeholder="或输入程序名，例如 codex" onChange={(e) => setApp(e.target.value)} />
            <button type="submit">添加</button>
          </form>
        </div>
      )}
      <div className="field"><span>没有 Agent 审批在等待时，“同意”按什么键</span><KeyRecorder keys={profile.approve_keys} onChange={(k) => change({ ...profile, approve_keys: k })} /></div>
      <div className="field"><span>“拒绝”按什么键</span><KeyRecorder keys={profile.reject_keys} onChange={(k) => change({ ...profile, reject_keys: k })} /></div>
      <div className="actions">
        {config.profiles.length > 1 && <button type="button" onClick={() => api.forceProfile(forced ? null : profile.id)}>{forced ? "恢复自动切换" : "固定使用这个配置"}</button>}
        {!isDefault && (
          <button
            type="button"
            className="danger"
            onClick={() => {
              update({ ...config, profiles: config.profiles.filter((p) => p.id !== profile.id) });
              onRemoved();
            }}
          >
            删除这个配置
          </button>
        )}
      </div>
    </section>
  );
}
