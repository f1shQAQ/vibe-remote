//! Connects agents through their official `PermissionRequest` hooks.
use crate::bridge::{Decision, Request};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

const MARK: &str = "vibe-remote-hook";
/// Longer than the longest wait the settings allow. Fixed, because Codex asks for trust again after every change.
const TIMEOUT: u64 = 320;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Agent {
    Claude,
    Codex,
}

#[derive(Clone, Debug, Serialize)]
pub struct Info {
    pub agent: Agent,
    pub file: String,
    pub connected: bool,
    /// Connected, but to a copy of the program in another place.
    pub outdated: bool,
    /// What connecting adds to the file.
    pub preview: String,
    pub error: Option<String>,
}

impl Agent {
    pub const ALL: [Agent; 2] = [Agent::Claude, Agent::Codex];

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "claude" => Some(Agent::Claude),
            "codex" => Some(Agent::Codex),
            _ => None,
        }
    }

    pub fn file(self) -> PathBuf {
        let (var, dir, file) = match self {
            Agent::Claude => ("CLAUDE_CONFIG_DIR", ".claude", "settings.json"),
            Agent::Codex => ("CODEX_HOME", ".codex", "hooks.json"),
        };
        std::env::var_os(var).filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| crate::paths::home_dir().join(dir)).join(file)
    }

    fn entry(self, hook: &Path) -> Value {
        let path = hook.to_string_lossy();
        let handler = match self {
            // With `args` Claude Code starts the program directly, without a shell.
            Agent::Claude => json!({ "type": "command", "command": path, "args": ["claude"], "timeout": TIMEOUT }),
            Agent::Codex => {
                let path = if path.contains(' ') { format!("\"{path}\"") } else { path.into_owned() };
                json!({ "type": "command", "command": format!("{path} codex"), "timeout": TIMEOUT })
            }
        };
        json!({ "hooks": [handler] })
    }
}

fn read(file: &Path) -> Result<Value, String> {
    match std::fs::read_to_string(file) {
        Ok(t) if t.trim().is_empty() => Ok(json!({})),
        Ok(t) => {
            let v: Value = serde_json::from_str(t.trim_start_matches('\u{feff}'))
                .map_err(|e| format!("{} 不是有效的 JSON，没有改动它：{e}", file.display()))?;
            if v.is_object() {
                Ok(v)
            } else {
                Err(format!("{} 的内容不是预期的格式，没有改动它", file.display()))
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(json!({})),
        Err(e) => Err(format!("读取 {} 失败：{e}", file.display())),
    }
}

fn is_ours(handler: &Value) -> bool {
    handler["command"].as_str().is_some_and(|c| c.contains(MARK))
}

/// Takes our handlers out and leaves everything else as it was. True if something was removed.
fn strip(settings: &mut Value) -> bool {
    let mut removed = false;
    let Some(hooks) = settings.get_mut("hooks").and_then(Value::as_object_mut) else { return false };
    if let Some(groups) = hooks.get_mut("PermissionRequest").and_then(Value::as_array_mut) {
        groups.retain_mut(|g| {
            let Some(list) = g.get_mut("hooks").and_then(Value::as_array_mut) else { return true };
            let before = list.len();
            list.retain(|h| !is_ours(h));
            removed |= list.len() != before;
            list.len() == before || !list.is_empty()
        });
        if removed && groups.is_empty() {
            hooks.shift_remove("PermissionRequest");
        }
    }
    if removed && hooks.is_empty() {
        settings.as_object_mut().unwrap().shift_remove("hooks");
    }
    removed
}

fn add(settings: &mut Value, entry: Value) -> Result<(), String> {
    strip(settings);
    let bad = || "现有的 hooks 配置格式不符合预期，没有改动它".to_string();
    let hooks = settings.as_object_mut().ok_or_else(bad)?.entry("hooks").or_insert_with(|| json!({}));
    let groups = hooks.as_object_mut().ok_or_else(bad)?.entry("PermissionRequest").or_insert_with(|| json!([]));
    groups.as_array_mut().ok_or_else(bad)?.push(entry);
    Ok(())
}

fn write(file: &Path, settings: &Value) -> Result<(), String> {
    if file.exists() {
        let mut backup = file.as_os_str().to_os_string();
        backup.push(".vibe-remote.bak");
        std::fs::copy(file, backup).map_err(|e| format!("备份失败，没有改动原文件：{e}"))?;
    }
    let text = serde_json::to_string_pretty(settings).map_err(|e| e.to_string())? + "\n";
    crate::paths::write_atomic(file, &text).map_err(|e| format!("写入 {} 失败：{e}", file.display()))
}

pub fn info(agent: Agent, file: &Path, hook: &Path) -> Info {
    let entry = agent.entry(hook);
    let (mut connected, mut outdated, mut error) = (false, false, None);
    match read(file) {
        Ok(v) => {
            let groups = v["hooks"]["PermissionRequest"].as_array().into_iter().flatten();
            let ours: Vec<&Value> = groups.flat_map(|g| g["hooks"].as_array().into_iter().flatten()).filter(|h| is_ours(h)).collect();
            connected = !ours.is_empty();
            outdated = connected && !ours.iter().any(|h| **h == entry["hooks"][0]);
        }
        Err(e) => error = Some(e),
    }
    let preview = serde_json::to_string_pretty(&json!({ "hooks": { "PermissionRequest": [entry] } })).unwrap_or_default();
    Info { agent, file: file.display().to_string(), connected, outdated, preview, error }
}

pub fn connect(agent: Agent, file: &Path, hook: &Path) -> Result<(), String> {
    if !hook.exists() {
        return Err(format!("找不到审批组件：{}", hook.display()));
    }
    let mut v = read(file)?;
    add(&mut v, agent.entry(hook))?;
    write(file, &v)
}

pub fn disconnect(file: &Path) -> Result<(), String> {
    let mut v = read(file)?;
    if strip(&mut v) {
        write(file, &v)?;
    }
    Ok(())
}

/// What the agent wants to do, in words for the overlay. `None` leaves the request to the agent's own prompt.
pub fn describe(agent: Agent, input: &Value) -> Option<Request> {
    if input["hook_event_name"] != "PermissionRequest" {
        return None;
    }
    let tool = input["tool_name"].as_str().unwrap_or_default();
    // These need an answer or a read-through, not a yes or no.
    if matches!(tool, "AskUserQuestion" | "ExitPlanMode") {
        return None;
    }
    let args = &input["tool_input"];
    let text = |k: &str| args[k].as_str().map(str::to_string);
    let detail = text("command").or_else(|| text("url")).unwrap_or_else(|| match args {
        Value::Null => String::new(),
        _ => serde_json::to_string_pretty(args).unwrap_or_default(),
    });
    let title = match tool {
        "Bash" | "PowerShell" | "shell" => "运行命令".into(),
        "Write" => "写入文件".into(),
        "Edit" | "MultiEdit" | "NotebookEdit" | "apply_patch" => "修改文件".into(),
        "WebFetch" => "访问网页".into(),
        _ => format!("使用 {tool}"),
    };
    let cwd = input["cwd"].as_str().unwrap_or_default().trim_end_matches(['/', '\\']);
    Some(Request {
        agent: if agent == Agent::Claude { "Claude" } else { "Codex" }.into(),
        project: cwd.rsplit(['/', '\\']).next().unwrap_or_default().into(),
        title,
        detail,
    })
}

/// The hook's answer. `None` prints nothing, and the agent asks by itself.
pub fn answer(decision: Decision) -> Option<Value> {
    let decision = match decision {
        Decision::Allow => json!({ "behavior": "allow" }),
        Decision::Deny => json!({ "behavior": "deny", "message": "用户在手柄上拒绝了这次操作。" }),
        Decision::None => return None,
    };
    Some(json!({ "hookSpecificOutput": { "hookEventName": "PermissionRequest", "decision": decision } }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let hook = dir.path().join("vibe-remote-hook.exe");
        std::fs::write(&hook, "").unwrap();
        let file = dir.path().join("settings.json");
        (dir, file, hook)
    }

    #[test]
    fn connecting_and_disconnecting_restores_the_settings() {
        let (_dir, file, hook) = fixture();
        let original = r#"{"zeta":1,"hooks":{"Stop":[{"hooks":[{"type":"command","command":"beep"}]}],"PermissionRequest":[{"matcher":"Bash","hooks":[{"type":"command","command":"mine"}]}]},"alpha":[1]}"#;
        std::fs::write(&file, original).unwrap();
        connect(Agent::Claude, &file, &hook).unwrap();
        connect(Agent::Claude, &file, &hook).unwrap();
        let v = read(&file).unwrap();
        assert_eq!(v["hooks"]["PermissionRequest"].as_array().unwrap().len(), 2, "connecting twice adds one entry");
        assert_eq!(v["hooks"]["PermissionRequest"][1]["hooks"][0]["args"], json!(["claude"]));
        let i = info(Agent::Claude, &file, &hook);
        assert!(i.connected && !i.outdated);
        assert!(info(Agent::Claude, &file, Path::new("/elsewhere/vibe-remote-hook")).outdated);
        disconnect(&file).unwrap();
        // Same content and the same key order.
        assert_eq!(serde_json::to_string(&read(&file).unwrap()).unwrap(), original);
    }

    #[test]
    fn new_file_is_left_empty_after_disconnecting() {
        let (_dir, file, hook) = fixture();
        assert!(!info(Agent::Codex, &file, &hook).connected);
        connect(Agent::Codex, &file, &hook).unwrap();
        let v = read(&file).unwrap();
        let command = v["hooks"]["PermissionRequest"][0]["hooks"][0]["command"].as_str().unwrap();
        assert!(command.ends_with(" codex"), "{command}");
        disconnect(&file).unwrap();
        assert_eq!(read(&file).unwrap(), json!({}));
    }

    #[test]
    fn unreadable_settings_are_not_touched() {
        let (_dir, file, hook) = fixture();
        for text in ["{ // comment\n}", r#"{"hooks":[]}"#, "[]"] {
            std::fs::write(&file, text).unwrap();
            assert!(connect(Agent::Claude, &file, &hook).is_err());
            assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
        }
    }

    #[test]
    fn describes_requests_and_answers() {
        let mut input = json!({ "hook_event_name": "PermissionRequest", "tool_name": "Bash", "cwd": "D:\\File\\demo\\", "tool_input": { "command": "npm test" } });
        let r = describe(Agent::Claude, &input).unwrap();
        assert_eq!((r.project.as_str(), r.title.as_str(), r.detail.as_str()), ("demo", "运行命令", "npm test"));
        input["tool_name"] = "AskUserQuestion".into();
        assert!(describe(Agent::Claude, &input).is_none());
        assert!(answer(Decision::None).is_none());
        assert_eq!(answer(Decision::Allow).unwrap()["hookSpecificOutput"]["decision"], json!({ "behavior": "allow" }));
        assert_eq!(answer(Decision::Deny).unwrap()["hookSpecificOutput"]["decision"]["behavior"], "deny");
    }
}
