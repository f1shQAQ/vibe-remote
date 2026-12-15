//! Google Antigravity runs its `PreToolUse` hook before every tool call, also before those it would never ask about.
//! This picks out the ones it would ask about, so the pad does not buzz for every file it reads.
use crate::bridge::{Decision, Request};
use serde_json::{json, Value};
use std::path::Path;

/// Our entry in `hooks.json`.
pub const NAME: &str = "vibe-remote";
pub const MATCHER: &str = "run_command|write_file|edit_file|read_file|call_mcp_tool|mcp_.*";

/// What decides whether Antigravity asks by itself.
#[derive(Clone, Debug, Default)]
pub struct Rules {
    /// The user's "always allow" list, such as `command(git status)`.
    pub allowed: Vec<String>,
    /// Commands run in a sandbox, and only those that leave it need approval.
    pub sandbox: bool,
    pub all_commands: bool,
}

impl Rules {
    pub fn load(all_commands: bool) -> Self {
        let file = crate::paths::home_dir().join(".gemini/config/config.json");
        let config: Value = std::fs::read_to_string(file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        let list = config["userSettings"]["globalPermissionGrants"]["allow"].as_array().into_iter().flatten();
        Self { allowed: list.filter_map(Value::as_str).map(str::to_string).collect(), sandbox: has_sandbox(), all_commands }
    }

    /// Looks for a rule like `action(target)`. Antigravity checks again by itself, so a wrong yes only means that its
    /// own prompt appears, never that something is approved.
    fn allows(&self, action: &str, matches: impl Fn(&str) -> bool) -> bool {
        let targets = self.allowed.iter().filter_map(|r| r.strip_prefix(action)?.strip_prefix('(')?.strip_suffix(')'));
        targets.into_iter().any(|t| t == "*" || matches(t))
    }
}

/// Antigravity sandboxes commands on macOS, Linux and Windows 11 24H2 or later.
fn has_sandbox() -> bool {
    #[cfg(windows)]
    return windows_build().is_some_and(|b| b >= 26100);
    #[cfg(not(windows))]
    true
}

#[cfg(windows)]
fn windows_build() -> Option<u32> {
    use windows::core::w;
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
    let mut buf = [0u16; 16];
    let mut len = std::mem::size_of_val(&buf) as u32;
    let key = w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion");
    unsafe {
        RegGetValueW(HKEY_LOCAL_MACHINE, key, w!("CurrentBuildNumber"), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut len))
            .ok()
            .ok()?;
    }
    String::from_utf16_lossy(&buf).trim_end_matches('\0').parse().ok()
}

fn inside(path: &str, folder: &str) -> bool {
    let norm = |s: &str| {
        let s = s.replace('\\', "/");
        let s = s.trim_end_matches('/').to_string();
        if cfg!(windows) {
            s.to_lowercase()
        } else {
            s
        }
    };
    let (path, folder) = (norm(path), norm(folder));
    // `..` could lead out again.
    !folder.is_empty()
        && !path.split('/').any(|p| p == "..")
        && (path == folder || path.strip_prefix(&folder).is_some_and(|r| r.starts_with('/')))
}

/// `None`: Antigravity would not ask about this, or the pad cannot answer it.
pub fn describe(input: &Value, rules: &Rules) -> Option<Request> {
    let call = &input["toolCall"];
    let (tool, args) = (call["name"].as_str()?, &call["args"]);
    let cwd = input["cwd"].as_str().unwrap_or_default();
    let (title, detail) = match tool {
        "run_command" => {
            let command = args["CommandLine"].as_str()?;
            let words: Vec<&str> = command.split_whitespace().collect();
            let listed = rules.allows("command", |t| words.starts_with(&t.split_whitespace().collect::<Vec<_>>()));
            let leaves_sandbox = args["BypassSandbox"].as_bool().unwrap_or(false);
            if listed || !(leaves_sandbox || !rules.sandbox || rules.all_commands) {
                return None;
            }
            (if leaves_sandbox { "在沙盒外运行命令" } else { "运行命令" }.to_string(), command.to_string())
        }
        "write_file" | "edit_file" | "read_file" => {
            let path = args["Path"].as_str()?;
            let folders = input["workspacePaths"].as_array().into_iter().flatten().filter_map(Value::as_str);
            let own = input["artifactDirectoryPath"].as_str().into_iter().chain([cwd]);
            let temp = std::env::temp_dir();
            let usual = folders.chain(own).chain(temp.to_str()).any(|f| inside(path, f));
            let relative = !(Path::new(path).is_absolute() || path.starts_with(['/', '~']));
            let action = if tool == "read_file" { "read_file" } else { "write_file" };
            let listed =
                rules.allows(action, |t| inside(path, t)) || (action == "read_file" && rules.allows("write_file", |t| inside(path, t)));
            if usual || listed || relative && !path.contains("..") {
                return None;
            }
            let title = match tool {
                "read_file" => "读取项目外的文件",
                "write_file" => "写入项目外的文件",
                _ => "修改项目外的文件",
            };
            let text = args["Content"].as_str().or(args["Replacement"].as_str()).map(|t| format!("{path}\n\n{t}"));
            (title.to_string(), text.unwrap_or_else(|| path.to_string()))
        }
        _ => {
            let name = match (args["ServerName"].as_str(), args["ToolName"].as_str()) {
                (Some(s), Some(t)) => format!("{s}/{t}"),
                _ => tool.strip_prefix("mcp_")?.to_string(),
            };
            if rules.allows("mcp", |t| name == t || name.strip_prefix(t.trim_end_matches("/*")).is_some_and(|r| r.starts_with('/'))) {
                return None;
            }
            let shown = if args["Arguments"].is_null() { args } else { &args["Arguments"] };
            (format!("使用 {name}"), serde_json::to_string_pretty(shown).unwrap_or_default())
        }
    };
    let workspace = input["workspacePaths"][0].as_str().unwrap_or(cwd).trim_end_matches(['/', '\\']);
    Some(Request { agent: "Antigravity".into(), project: workspace.rsplit(['/', '\\']).next().unwrap_or_default().into(), title, detail })
}

/// Antigravity wants an answer every time. An empty one leaves the decision to its own permission check.
pub fn answer(decision: Decision) -> Value {
    match decision {
        // Only skips the default prompt; the user's own "ask" and "deny" rules still win.
        Decision::Allow => json!({ "decision": "auto_approve", "reason": "用户在手柄上同意了这次操作。" }),
        Decision::Deny => json!({ "decision": "deny", "reason": "用户在手柄上拒绝了这次操作。" }),
        Decision::None => json!({}),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(tool: &str, args: Value) -> Value {
        let root = if cfg!(windows) { "C:\\work\\demo" } else { "/work/demo" };
        json!({ "hookEventName": "PreToolUse", "cwd": root, "workspacePaths": [root], "toolCall": { "name": tool, "args": args } })
    }
    fn run(command: &str, bypass: bool) -> Value {
        call("run_command", json!({ "CommandLine": command, "BypassSandbox": bypass }))
    }

    #[test]
    fn commands_are_asked_about_like_antigravity_does() {
        let sandbox = Rules { sandbox: true, ..Default::default() };
        assert!(describe(&run("npm test", false), &sandbox).is_none());
        let r = describe(&run("npm install", true), &sandbox).unwrap();
        assert_eq!((r.project.as_str(), r.title.as_str(), r.detail.as_str()), ("demo", "在沙盒外运行命令", "npm install"));
        assert!(describe(&run("npm test", false), &Rules::default()).is_some(), "without a sandbox everything asks");
        assert!(describe(&run("npm test", false), &Rules { all_commands: true, ..sandbox }).is_some());
    }

    #[test]
    fn respects_the_allow_list() {
        let rules = Rules { allowed: vec!["command(git status)".into(), "mcp(files)".into()], ..Default::default() };
        assert!(describe(&run("git status --short", true), &rules).is_none());
        assert!(describe(&run("git push", true), &rules).is_some());
        assert!(describe(&run("git statusx", true), &rules).is_some());
        let mcp = |s: &str| call("call_mcp_tool", json!({ "ServerName": s, "ToolName": "go", "Arguments": { "a": 1 } }));
        assert!(describe(&mcp("files"), &rules).is_none());
        assert_eq!(describe(&mcp("mail"), &rules).unwrap().title, "使用 mail/go");
    }

    #[test]
    fn files_only_matter_outside_the_project() {
        let (inner, outer, trick) = if cfg!(windows) {
            ("c:/work/demo/src/a.ts", "C:\\work\\demo-2\\a.ts", "C:\\work\\demo\\..\\secret")
        } else {
            ("/work/demo/src/a.ts", "/work/demo-2/a.ts", "/work/demo/../secret")
        };
        let rules = Rules::default();
        assert!(describe(&call("write_file", json!({ "Path": inner, "Content": "x" })), &rules).is_none());
        assert!(describe(&call("write_file", json!({ "Path": outer, "Content": "x" })), &rules).unwrap().detail.ends_with("\n\nx"));
        assert!(describe(&call("edit_file", json!({ "Path": trick })), &rules).is_some());
        assert!(describe(&call("ask_question", json!({})), &rules).is_none());
    }

    #[test]
    fn no_decision_leaves_it_to_antigravity() {
        assert_eq!(answer(Decision::None), json!({}));
        assert_eq!(answer(Decision::Allow)["decision"], "auto_approve");
        assert_eq!(answer(Decision::Deny)["decision"], "deny");
    }
}
