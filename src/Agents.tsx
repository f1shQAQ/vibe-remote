import { useEffect, useState } from "react";
import { api } from "./api";
import type { AgentInfo, Config } from "./types";

const NAMES = { claude: "Claude Code 和 Claude 桌面端", codex: "Codex" };

export function Agents({ config, update, report }: { config: Config; update: (c: Config) => void; report: (m: string) => void }) {
  const [agents, setAgents] = useState<AgentInfo[]>([]);
  const [confirming, setConfirming] = useState<string | null>(null);
  useEffect(() => {
    api.agents().then(setAgents).catch((e) => report(String(e)));
  }, [report]);
  const connect = (agent: string, on: boolean) => {
    setConfirming(null);
    api.connectAgent(agent, on).then(setAgents).catch((e) => report(String(e)));
  };
  return (
    <div className="page">
      <h1>Agent 审批</h1>
      <p>接入后，Agent 请求权限时屏幕右上角会弹出内容，手柄也会震动。按“同意”或“拒绝”直接答复，Agent 的窗口不用在前台。</p>
      {agents.map((a) => (
        <section className="card" key={a.agent}>
          <div className="card-head">
            <div>
              <h2>{NAMES[a.agent]}</h2>
              <code>{a.file}</code>
            </div>
            {a.connected && <span className={a.outdated ? "dot warn" : "dot good"}>{a.outdated ? "需要更新" : "已接入"}</span>}
            {(!a.connected || a.outdated) && confirming !== a.agent && (
              <button type="button" className="primary" disabled={!!a.error} onClick={() => setConfirming(a.agent)}>{a.outdated ? "更新" : "接入"}</button>
            )}
            {a.connected && <button type="button" onClick={() => connect(a.agent, false)}>移除</button>}
          </div>
          {a.error && <p className="error">{a.error}</p>}
          {confirming === a.agent && (
            <div className="confirm">
              <p>会在上面的文件里加入这一项，其他内容不变。修改前会在同一个文件夹里留一份备份。</p>
              <pre>{a.preview}</pre>
              <button type="button" className="primary" onClick={() => connect(a.agent, true)}>确认写入</button>
              <button type="button" onClick={() => setConfirming(null)}>取消</button>
            </div>
          )}
          {a.agent === "codex" && a.connected && <p className="note">Codex 要求手动信任一次：在 Codex 命令行输入 <code>/hooks</code>，或在桌面端的设置里打开 Hooks，确认 VibeRemote 这一项。</p>}
          {a.agent === "claude" && a.connected && <p className="note">已经打开的会话可能要重新开始后才会生效。</p>}
        </section>
      ))}
      <section className="card">
        <h2>等待规则</h2>
        <label className="field">
          <span>最多等 {config.approval_wait_secs} 秒，之后由 Agent 自己询问</span>
          <input type="range" min={10} max={300} step={5} value={config.approval_wait_secs} onChange={(e) => update({ ...config, approval_wait_secs: Number(e.target.value) })} />
        </label>
        <label className="field">
          <span>超过 {config.approval_recent_minutes} 分钟没碰手柄，就不再发到手柄</span>
          <input type="range" min={1} max={60} value={config.approval_recent_minutes} onChange={(e) => update({ ...config, approval_recent_minutes: Number(e.target.value) })} />
        </label>
        <p className="note">手柄没连接、映射已暂停或软件没有运行时，Agent 会照常自己询问，不会自动同意。</p>
      </section>
    </div>
  );
}
