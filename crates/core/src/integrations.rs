//! Connects agents through their official hooks.
use crate::antigravity;
use crate::bridge::{Decision, Request};
use crate::dsh;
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
    Antigravity,
    Dsh,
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
    pub const ALL: [Agent; 4] = [Agent::Claude, Agent::Codex, Agent::Antigravity, Agent::Dsh];

    /// The agents that start our hook program. DSH loads a plugin instead.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "claude" => Some(Agent::Claude),
            "codex" => Some(Agent::Codex),
            "antigravity" => Some(Agent::Antigravity),
            _ => None,
        }
    }

    pub fn file(self) -> PathBuf {
        if self == Agent::Dsh {
            return dsh::file();
        }
        if self == Agent::Antigravity {
            return crate::paths::home_dir().join(".gemini").join("config").join("hooks.json");
        }
        let (var, dir, file) = match self {
            Agent::Claude => ("CLAUDE_CONFIG_DIR", ".claude", "settings.json"),
            _ => ("CODEX_HOME", ".codex", "hooks.json"),
        };
        std::env::var_os(var).filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| crate::paths::home_dir().join(dir)).join(file)
    }

    /// What connecting adds: our handlers, wrapped the way the agent's file wants them.
    fn addition(self, hook: &Path) -> Value {
        let shell = |arg: &str| json!({ "type": "command", "command": format!("{} {arg}", shell_path(hook)), "timeout": TIMEOUT });
        match self {
            // With `args` Claude Code starts the program directly, without a shell.
            Agent::Claude => {
                let handler = json!({ "type": "command", "command": hook.to_string_lossy(), "args": ["claude"], "timeout": TIMEOUT });
                json!({ "hooks": { "PermissionRequest": [{ "hooks": [handler] }] } })
            }
            Agent::Codex => json!({ "hooks": { "PermissionRequest": [{ "hooks": [shell("codex")] }] } }),
            Agent::Antigravity => {
                json!({ antigravity::NAME: { "PreToolUse": [{ "matcher": antigravity::MATCHER, "hooks": [shell("antigravity")] }] } })
            }
            Agent::Dsh => Value::Null,
        }
    }
}

/// Agents that use a shell start it in their own way, and quotes do not survive every one of them on Windows. The short
/// form of a path has no spaces, so it does not need any.
fn shell_path(path: &Path) -> String {
    let text = path.to_string_lossy().into_owned();
    if !text.contains(' ') {
        return text;
    }
    #[cfg(windows)]
    {
        use windows::{core::HSTRING, Win32::Storage::FileSystem::GetShortPathNameW};
        let mut buf = [0u16; 1024];
        let n = unsafe { GetShortPathNameW(&HSTRING::from(path.as_os_str()), Some(&mut buf)) } as usize;
        let short = String::from_utf16_lossy(&buf[..n.min(buf.len())]);
        // The file name has to stay recognisable, or disconnecting would not find the entry.
        if n > 0 && !short.contains(' ') {
            if let Some((dir, _)) = short.rsplit_once('\\') {
                return format!("{dir}\\{}", path.file_name().unwrap_or_default().to_string_lossy());
            }
        }
    }
    format!("\"{text}\"")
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
fn strip(agent: Agent, settings: &mut Value) -> bool {
    if agent == Agent::Antigravity {
        return settings.as_object_mut().is_some_and(|s| s.shift_remove(antigravity::NAME).is_some());
    }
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

fn add(agent: Agent, settings: &mut Value, addition: Value) -> Result<(), String> {
    strip(agent, settings);
    let bad = || "现有的 hooks 配置格式不符合预期，没有改动它".to_string();
    let settings = settings.as_object_mut().ok_or_else(bad)?;
    if agent == Agent::Antigravity {
        settings.insert(antigravity::NAME.into(), addition[antigravity::NAME].clone());
        return Ok(());
    }
    let hooks = settings.entry("hooks").or_insert_with(|| json!({}));
    let groups = hooks.as_object_mut().ok_or_else(bad)?.entry("PermissionRequest").or_insert_with(|| json!([]));
    groups.as_array_mut().ok_or_else(bad)?.push(addition["hooks"]["PermissionRequest"][0].clone());
    Ok(())
}

fn write(file: &Path, settings: &Value) -> Result<(), String> {
    write_text(file, &(serde_json::to_string_pretty(settings).map_err(|e| e.to_string())? + "\n"))
}

fn write_text(file: &Path, text: &str) -> Result<(), String> {
    if file.exists() {
        let mut backup = file.as_os_str().to_os_string();
        backup.push(".vibe-remote.bak");
        std::fs::copy(file, backup).map_err(|e| format!("备份失败，没有改动原文件：{e}"))?;
    }
    crate::paths::write_atomic(file, text).map_err(|e| format!("写入 {} 失败：{e}", file.display()))
}

fn read_text(file: &Path) -> Result<String, String> {
    match std::fs::read_to_string(file) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        r => r.map_err(|e| format!("读取 {} 失败：{e}", file.display())),
    }
}

fn dsh_info(file: &Path) -> Info {
    let plugin = std::fs::read_to_string(dsh::plugin_file(file)).ok();
    let state = read_text(file).and_then(|t| {
        let connected = dsh::is_connected(&t).map_err(|e| format!("{}：{e}", file.display()))?;
        Ok((connected, connected && !dsh::is_current(&t, plugin.as_deref())))
    });
    let (connected, outdated) = *state.as_ref().unwrap_or(&(false, false));
    Info { agent: Agent::Dsh, file: file.display().to_string(), connected, outdated, preview: dsh::addition(), error: state.err() }
}

fn connect_dsh(file: &Path) -> Result<(), String> {
    let text = dsh::add(&read_text(file)?).map_err(|e| format!("{}：{e}", file.display()))?;
    // The plugin goes first: DSH would stumble over an entry without its file.
    let plugin = dsh::plugin_file(file);
    crate::paths::write_atomic(&plugin, dsh::PLUGIN).map_err(|e| format!("写入 {} 失败：{e}", plugin.display()))?;
    write_text(file, &text)
}

fn disconnect_dsh(file: &Path) -> Result<(), String> {
    match dsh::remove(&read_text(file)?).map_err(|e| format!("{}：{e}", file.display()))? {
        Some(text) if text.is_empty() => std::fs::remove_file(file).map_err(|e| format!("删除 {} 失败：{e}", file.display()))?,
        Some(text) => write_text(file, &text)?,
        None => {}
    }
    let plugin = dsh::plugin_file(file);
    let _ = std::fs::remove_file(&plugin);
    // Only if it is empty.
    let _ = plugin.parent().map(std::fs::remove_dir);
    Ok(())
}

pub fn info(agent: Agent, file: &Path, hook: &Path) -> Info {
    if agent == Agent::Dsh {
        return dsh_info(file);
    }
    let addition = agent.addition(hook);
    let (mut connected, mut outdated, mut error) = (false, false, None);
    match read(file) {
        Ok(v) if agent == Agent::Antigravity => {
            let ours = &v[antigravity::NAME];
            connected = !ours.is_null();
            outdated = connected && *ours != addition[antigravity::NAME];
        }
        Ok(v) => {
            let groups = v["hooks"]["PermissionRequest"].as_array().into_iter().flatten();
            let ours: Vec<&Value> = groups.flat_map(|g| g["hooks"].as_array().into_iter().flatten()).filter(|h| is_ours(h)).collect();
            connected = !ours.is_empty();
            outdated = connected && !ours.iter().any(|h| **h == addition["hooks"]["PermissionRequest"][0]["hooks"][0]);
        }
        Err(e) => error = Some(e),
    }
    let preview = serde_json::to_string_pretty(&addition).unwrap_or_default();
    Info { agent, file: file.display().to_string(), connected, outdated, preview, error }
}

pub fn connect(agent: Agent, file: &Path, hook: &Path) -> Result<(), String> {
    if agent == Agent::Dsh {
        return connect_dsh(file);
    }
    if !hook.exists() {
        return Err(format!("找不到审批组件：{}", hook.display()));
    }
    let mut v = read(file)?;
    add(agent, &mut v, agent.addition(hook))?;
    write(file, &v)
}

pub fn disconnect(agent: Agent, file: &Path) -> Result<(), String> {
    if agent == Agent::Dsh {
        return disconnect_dsh(file);
    }
    let mut v = read(file)?;
    if strip(agent, &mut v) {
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
        disconnect(Agent::Claude, &file).unwrap();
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
        disconnect(Agent::Codex, &file).unwrap();
        assert_eq!(read(&file).unwrap(), json!({}));
    }

    #[test]
    fn antigravity_keeps_its_other_hooks() {
        let (_dir, file, hook) = fixture();
        let original = r#"{"my-linter":{"PostToolUse":[]},"other":{"enabled":false}}"#;
        std::fs::write(&file, original).unwrap();
        connect(Agent::Antigravity, &file, &hook).unwrap();
        connect(Agent::Antigravity, &file, &hook).unwrap();
        let v = read(&file).unwrap();
        assert_eq!(v.as_object().unwrap().len(), 3);
        assert!(v["vibe-remote"]["PreToolUse"][0]["hooks"][0]["command"].as_str().unwrap().ends_with(" antigravity"));
        assert!(info(Agent::Antigravity, &file, &hook).connected && !info(Agent::Antigravity, &file, &hook).outdated);
        disconnect(Agent::Antigravity, &file).unwrap();
        assert_eq!(serde_json::to_string(&read(&file).unwrap()).unwrap(), original);
    }

    #[test]
    fn dsh_gets_a_plugin_and_an_entry() {
        let (dir, _, hook) = fixture();
        let file = dir.path().join(".dsh").join("cordis.patch.yml");
        assert!(!info(Agent::Dsh, &file, &hook).connected);
        disconnect(Agent::Dsh, &file).unwrap();
        connect(Agent::Dsh, &file, &hook).unwrap();
        let i = info(Agent::Dsh, &file, &hook);
        assert!(i.connected && !i.outdated && i.error.is_none());
        std::fs::write(dsh::plugin_file(&file), "older").unwrap();
        assert!(info(Agent::Dsh, &file, &hook).outdated);
        connect(Agent::Dsh, &file, &hook).unwrap();
        assert!(!info(Agent::Dsh, &file, &hook).outdated);
        disconnect(Agent::Dsh, &file).unwrap();
        assert!(!file.exists() && !dsh::plugin_file(&file).parent().unwrap().exists());

        std::fs::write(&file, "a: 1\n").unwrap();
        assert!(connect(Agent::Dsh, &file, &hook).is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "a: 1\n");
        assert!(!dsh::plugin_file(&file).exists());
    }

    #[test]
    fn commands_for_a_shell_need_no_quotes() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("My Apps 免安装");
        std::fs::create_dir(&folder).unwrap();
        let hook = folder.join("vibe-remote-hook.exe");
        std::fs::write(&hook, "").unwrap();
        let text = shell_path(&hook);
        assert!(text.contains(MARK), "{text}");
        // Short names can be switched off per drive; then it stays quoted.
        assert!(!text.contains(' ') || text.starts_with('"'), "{text}");
        assert!(text.starts_with('"') || Path::new(&text).exists(), "{text}");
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
