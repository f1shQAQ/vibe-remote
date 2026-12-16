import { useEffect, useState } from "react";
import { api } from "./api";
import type { AgentInfo, Config } from "./types";

const NAMES = { claude: "Claude Code 和 Claude 桌面端", codex: "Codex", antigravity: "Google Antigravity", dsh: "DeepSeek Harness" };

interface Props { config: Config; platform: string; update: (c: Config) => void; report: (m: string) => void }

export function Agents({ config, platform, update, report }: Props) {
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
              <p>会在上面的文件里加入这一项，其他内容不变。修改前会在同一个文件夹里留一份备份。{a.agent === "dsh" && "审批插件会放在旁边的 vibe-remote 文件夹里。"}</p>
              <pre>{a.preview}</pre>
              <button type="button" className="primary" onClick={() => connect(a.agent, true)}>确认写入</button>
              <button type="button" onClick={() => setConfirming(null)}>取消</button>
            </div>
          )}
          {a.agent === "codex" && a.connected && <p className="note">Codex 要求手动信任一次：在 Codex 命令行输入 <code>/hooks</code>，或在桌面端的设置里打开 Hooks，确认 VibeRemote 这一项。</p>}
          {a.agent === "claude" && a.connected && <p className="note">已经打开的会话可能要重新开始后才会生效。</p>}
          {a.agent === "dsh" && a.connected && <p className="note">对所有 DSH 配置（profile）生效，正在运行的 DSH 可能要重启。只有 DSH 自己要询问的操作才会发到手柄；权限设为完全访问时，它本来就不会问。手柄没有答复时，会回到 DSH 自己的确认界面。DSH 还是预览版，更新后如果不再发到手柄，需要等 VibeRemote 适配。</p>}
          {a.agent === "antigravity" && a.connected && (
            <>
              <p className="note">只把 Antigravity 通常会询问的操作发到手柄：在沙盒外运行命令、读写项目外的文件、使用 MCP 工具。你设过“始终允许”的不会再问，你设的禁止规则也照样有效。</p>
              <label className="check">
                <input type="checkbox" checked={config.antigravity_all_commands} onChange={(e) => update({ ...config, antigravity_all_commands: e.target.checked })} />
                沙盒里的命令也逐条发到手柄
              </label>
            </>
          )}
        </section>
      ))}
      <section className="card">
        <h2>Grok Bot</h2>
        <label className="check">
          <input type="checkbox" checked={config.grok_bot} onChange={(e) => update({ ...config, grok_bot: e.target.checked })} />
          用手柄答复 Grok Bot 的审批卡片
        </label>
        <p className="note">Grok Bot 没有开放审批接口，所以由手柄替你按卡片上的按钮。需要先把 Grok Bot 切到前台，让卡片显示在屏幕上。“同意”只按“允许一次”或“允许”，不会按“始终允许”。有些卡片的“允许”在这一轮对话里都有效，请看清卡片上的说明。屏幕上有多张卡片，或者是购买、发送这类卡片时，需要你自己点。</p>
        {platform === "macos" && <p className="note">需要在“系统设置 → 隐私与安全性 → 辅助功能”里允许 VibeRemote，和模拟按键是同一项权限。</p>}
        {platform === "linux" && <p className="note">如果提示没有看到卡片，请给 Grok Bot 加上启动参数 <code>--force-renderer-accessibility</code> 再试。</p>}
      </section>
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
