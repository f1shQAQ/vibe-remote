import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import { api, on } from "./api";
import { isEmpty, CONTROLS, bindingOf } from "./labels";
import type { Action, Approval, Config, Control } from "./types";
import "./overlay.css";

/** Which buttons answer, in the profile in use. */
function buttonsFor(config: Config, profile: string, type: Action["type"]): string {
  const p = config.profiles.find((x) => x.id === profile) ?? config.profiles[0];
  return (Object.keys(CONTROLS) as Control[]).filter((c) => {
    const b = bindingOf(p, c);
    return b.press.type === type || (isEmpty(b.press) && b.hold.type === type);
  }).map((c) => CONTROLS[c]).join(" / ");
}

function Overlay() {
  const [approval, setApproval] = useState<Approval | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [buttons, setButtons] = useState({ allow: "", deny: "" });
  const root = useRef<HTMLDivElement>(null);

  useEffect(() => {
    api.snapshot().then((s) => setApproval(s.approval));
    const offs = [on<Approval | null>("approval", setApproval), on<string>("notice", setNotice)];
    return () => offs.forEach((off) => off());
  }, []);
  useEffect(() => {
    if (!notice) return;
    const t = setTimeout(() => setNotice(null), Math.max(3200, notice.length * 120));
    return () => clearTimeout(t);
  }, [notice]);
  useEffect(() => {
    if (approval) api.snapshot().then((s) => setButtons({ allow: buttonsFor(s.config, s.status.profile, "approve"), deny: buttonsFor(s.config, s.status.profile, "reject") }));
  }, [approval?.id]);
  // The window takes the size of its content; it is hidden while there is nothing to say.
  useLayoutEffect(() => {
    if (approval || notice) api.showOverlay(Math.ceil(root.current!.getBoundingClientRect().height));
    else api.hideOverlay();
  }, [approval, notice, buttons]);

  return (
    <div className="overlay" ref={root}>
      {notice && <p className="notice">{notice}</p>}
      {approval && (
        <article>
          <header>
            <strong>{approval.agent} 想要{approval.title}</strong>
            <span>{approval.project}{approval.more > 0 && ` · 后面还有 ${approval.more} 条`}</span>
          </header>
          {approval.detail && <pre key={approval.id}>{approval.detail}</pre>}
          {approval.truncated && <p className="warn">内容太长，这里没有显示完整，请到 Agent 窗口查看。</p>}
          <footer>
            <button type="button" onClick={() => api.decide(approval.id, true)}>同意{buttons.allow && <kbd>{buttons.allow}</kbd>}</button>
            <button type="button" onClick={() => api.decide(approval.id, false)}>拒绝{buttons.deny && <kbd>{buttons.deny}</kbd>}</button>
          </footer>
        </article>
      )}
    </div>
  );
}

createRoot(document.getElementById("root")!).render(<Overlay />);
