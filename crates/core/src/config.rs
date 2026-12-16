use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// 2: closing the window keeps the app in the tray by default. 3: mouse mode.
pub const VERSION: u32 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Control {
    A,
    B,
    X,
    Y,
    Lb,
    Rb,
    Lt,
    Rt,
    Back,
    Start,
    LsClick,
    RsClick,
    DpadUp,
    DpadDown,
    DpadLeft,
    DpadRight,
    LsUp,
    LsDown,
    LsLeft,
    LsRight,
    RsUp,
    RsDown,
    RsLeft,
    RsRight,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Action {
    #[default]
    None,
    /// Held for as long as the button is held. Names are `KeyboardEvent.code` values.
    Keys {
        keys: Vec<String>,
    },
    Text {
        text: String,
    },
    /// A mouse button, held for as long as the pad button is held.
    Click {
        button: MouseButton,
    },
    Voice,
    Approve,
    Reject,
    /// Switches to a profile; pressing it again goes back to automatic.
    SwitchProfile {
        profile: String,
    },
    TogglePause,
}

impl Action {
    pub fn is_none(&self) -> bool {
        match self {
            Action::None => true,
            Action::Keys { keys } => keys.is_empty(),
            Action::Text { text } => text.is_empty(),
            _ => false,
        }
    }

    pub fn keys(keys: &[&str]) -> Self {
        Action::Keys { keys: keys.iter().map(|k| k.to_string()).collect() }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Binding {
    pub press: Action,
    pub hold: Action,
    pub double: Action,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StickMode {
    #[default]
    Off,
    Scroll,
    Mouse,
    /// The four directions act as buttons with their own bindings.
    Buttons,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stick {
    pub mode: StickMode,
    /// 1.0 is the normal speed.
    pub speed: f32,
    pub invert: bool,
}

impl Default for Stick {
    fn default() -> Self {
        Self { mode: StickMode::Off, speed: 1.0, invert: false }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub id: String,
    pub name: String,
    /// Program names (without `.exe`) for which this profile is picked automatically.
    pub apps: Vec<String>,
    pub bindings: BTreeMap<Control, Binding>,
    pub left_stick: Stick,
    pub right_stick: Stick,
    /// Keys sent for approve / reject when no agent request is waiting. Empty sends nothing.
    pub approve_keys: Vec<String>,
    pub reject_keys: Vec<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// Control agents, with profiles per program.
    #[default]
    Agent,
    /// The pad is a mouse, the same everywhere.
    Mouse,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoiceMode {
    /// Press the microphone button on the Doubao toolbar (Windows).
    Doubao,
    /// Hold a shortcut.
    Keys,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Voice {
    pub mode: VoiceMode,
    pub keys: Vec<String>,
    /// Put the focus into the main text field first if it is not in one.
    pub focus_input: bool,
}

impl Default for Voice {
    fn default() -> Self {
        Self { mode: if cfg!(windows) { VoiceMode::Doubao } else { VoiceMode::Keys }, keys: vec!["AltRight".into()], focus_input: true }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub version: u32,
    pub mode: Mode,
    /// The only profile used in mouse mode. Its id, name and programs mean nothing.
    pub mouse: Profile,
    pub default_profile: String,
    pub profiles: Vec<Profile>,
    pub voice: Voice,
    pub hold_ms: u64,
    pub double_ms: u64,
    pub trigger_threshold: f32,
    pub deadzone: f32,
    pub rumble: bool,
    /// How long an agent waits for the pad before its own prompt takes over.
    pub approval_wait_secs: u64,
    /// Requests are only sent to the pad if it was used this recently.
    pub approval_recent_minutes: u64,
    /// Closing the window only hides it; "quit" in the tray menu ends the app.
    pub close_to_tray: bool,
    /// Approve and reject press the buttons on Grok Bot's approval cards while it is in front.
    pub grok_bot: bool,
    /// Send every Antigravity command to the pad, not just those it would ask about.
    pub antigravity_all_commands: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            version: VERSION,
            mode: Mode::Agent,
            mouse: mouse_profile(),
            default_profile: "default".into(),
            profiles: vec![default_profile()],
            voice: Voice::default(),
            hold_ms: 220,
            double_ms: 260,
            trigger_threshold: 0.35,
            deadzone: 0.18,
            rumble: true,
            approval_wait_secs: 45,
            approval_recent_minutes: 5,
            close_to_tray: true,
            grok_bot: true,
            antigravity_all_commands: false,
        }
    }
}

pub fn default_profile() -> Profile {
    use Control::*;
    let press = |a: Action| Binding { press: a, ..Default::default() };
    let bindings = [
        (A, Binding { hold: Action::Voice, ..Default::default() }),
        (B, press(Action::Approve)),
        (Y, press(Action::Approve)),
        (X, press(Action::Reject)),
        (Lb, press(Action::keys(&["ShiftLeft", "Tab"]))),
        (Rb, press(Action::keys(&["Tab"]))),
        (Start, press(Action::keys(&["Enter"]))),
        (Back, press(Action::keys(&["Escape"]))),
        (DpadUp, press(Action::keys(&["ArrowUp"]))),
        (DpadDown, press(Action::keys(&["ArrowDown"]))),
        (DpadLeft, press(Action::keys(&["ArrowLeft"]))),
        (DpadRight, press(Action::keys(&["ArrowRight"]))),
        (RsClick, press(Action::TogglePause)),
    ];
    Profile {
        id: "default".into(),
        name: "默认".into(),
        bindings: bindings.into_iter().collect(),
        left_stick: Stick { mode: StickMode::Scroll, ..Default::default() },
        ..Default::default()
    }
}

/// Never the id of an ordinary profile.
pub const MOUSE_PROFILE: &str = "mouse-mode";

pub fn mouse_profile() -> Profile {
    use Control::*;
    let press = |a: Action| Binding { press: a, ..Default::default() };
    let click = |button| press(Action::Click { button });
    let mut p = default_profile();
    p.id = MOUSE_PROFILE.into();
    p.name = "鼠标模式".into();
    p.left_stick.mode = StickMode::Mouse;
    p.right_stick.mode = StickMode::Scroll;
    p.bindings.extend([
        (A, click(MouseButton::Left)),
        (Rt, click(MouseButton::Left)),
        (B, click(MouseButton::Right)),
        (LsClick, click(MouseButton::Middle)),
        (Lt, Binding { hold: Action::Voice, ..Default::default() }),
    ]);
    p
}

impl Config {
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut config: Config = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| format!("配置格式不正确：{e}"))?;
        if config.version > VERSION {
            return Err("这份配置来自更新的版本，请先升级软件".into());
        }
        // Version 1 always wrote its default of `false`, so that value was not a choice.
        if config.version < 2 {
            config.close_to_tray = true;
        }
        Ok(config.sanitized())
    }

    /// Clamps values and repairs references, so the rest of the app can rely on them.
    pub fn sanitized(mut self) -> Self {
        let clamp = |v: f32, lo: f32, hi: f32, or: f32| if v.is_finite() { v.clamp(lo, hi) } else { or };
        self.version = VERSION;
        self.hold_ms = self.hold_ms.clamp(100, 2000);
        self.double_ms = self.double_ms.clamp(120, 1000);
        self.trigger_threshold = clamp(self.trigger_threshold, 0.1, 0.95, 0.35);
        self.deadzone = clamp(self.deadzone, 0.05, 0.8, 0.18);
        self.approval_wait_secs = self.approval_wait_secs.clamp(5, 300);
        self.approval_recent_minutes = self.approval_recent_minutes.clamp(1, 240);
        if self.profiles.is_empty() {
            self.profiles.push(default_profile());
        }
        self.mouse.id = MOUSE_PROFILE.into();
        self.mouse.name = "鼠标模式".into();
        self.mouse.apps.clear();
        let mut seen = std::collections::HashSet::from([MOUSE_PROFILE.to_string()]);
        for (i, p) in self.profiles.iter_mut().enumerate() {
            if p.id.is_empty() || !seen.insert(p.id.clone()) {
                p.id = format!("profile-{i}-{}", seen.len());
                seen.insert(p.id.clone());
            }
            for a in &mut p.apps {
                *a = normalize_app(a);
            }
            p.apps.retain(|a| !a.is_empty());
        }
        for p in self.profiles.iter_mut().chain([&mut self.mouse]) {
            for s in [&mut p.left_stick, &mut p.right_stick] {
                s.speed = clamp(s.speed, 0.1, 5.0, 1.0);
            }
        }
        if !self.profiles.iter().any(|p| p.id == self.default_profile) {
            self.default_profile = self.profiles[0].id.clone();
        }
        self
    }

    pub fn profile(&self, id: &str) -> Option<&Profile> {
        self.profiles.iter().find(|p| p.id == id)
    }

    /// Mouse mode has one profile. Otherwise a manual choice wins, then the program in front, then the default profile.
    pub fn resolve(&self, forced: Option<&str>, app: &str) -> &Profile {
        if self.mode == Mode::Mouse {
            return &self.mouse;
        }
        let app = normalize_app(app);
        forced
            .and_then(|id| self.profile(id))
            .or_else(|| self.profiles.iter().find(|p| !app.is_empty() && p.apps.contains(&app)))
            .or_else(|| self.profile(&self.default_profile))
            .unwrap_or(&self.profiles[0])
    }

    pub fn uses_voice(&self) -> bool {
        let profiles = self.profiles.iter().chain((self.mode == Mode::Mouse).then_some(&self.mouse));
        profiles.flat_map(|p| p.bindings.values()).any(|b| [&b.press, &b.hold, &b.double].contains(&&Action::Voice))
    }

    /// Loads the file. An unreadable file is set aside, never overwritten.
    pub fn load(path: &Path) -> (Self, Option<String>) {
        let text = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (Self::default(), None),
            Err(e) => return (Self::default(), Some(format!("读取配置失败：{e}"))),
        };
        match Self::parse(&text) {
            Ok(c) => (c, None),
            Err(e) => {
                let backup = path.with_extension("broken.json");
                let _ = std::fs::copy(path, &backup);
                (Self::default(), Some(format!("{e}。已改用默认配置，原文件备份在 {}", backup.display())))
            }
        }
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        crate::paths::write_atomic(path, &text).map_err(|e| format!("保存配置失败：{e}"))
    }
}

pub fn normalize_app(name: &str) -> String {
    let name = name.trim().to_lowercase();
    name.strip_suffix(".exe").unwrap_or(&name).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_and_fills_missing_fields() {
        let c = Config::default();
        assert_eq!(Config::parse(&serde_json::to_string(&c).unwrap()).unwrap(), c);
        let sparse = Config::parse(r#"{"version":1,"hold_ms":5}"#).unwrap();
        assert_eq!(sparse.hold_ms, 100);
        assert_eq!(sparse.profiles.len(), 1);
        assert!(Config::parse(r#"{"version":3,"voice":{"mode":"keys","keys":["AltRight"]}}"#).unwrap().voice.focus_input);
    }

    #[test]
    fn version_1_moves_to_the_tray_once() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        std::fs::write(&path, r#"{"version":1,"close_to_tray":false,"rumble":false}"#).unwrap();
        let (mut c, warning) = Config::load(&path);
        assert!(c.close_to_tray && !c.rumble && warning.is_none());
        assert_eq!(c.version, VERSION);
        // Turned off afterwards, it stays off.
        c.close_to_tray = false;
        c.sanitized().save(&path).unwrap();
        assert!(!Config::load(&path).0.close_to_tray);
    }

    #[test]
    fn version_2_keeps_the_choice() {
        assert!(!Config::parse(r#"{"version":2,"close_to_tray":false}"#).unwrap().close_to_tray);
        assert!(Config::parse(r#"{"version":2}"#).unwrap().close_to_tray);
    }

    #[test]
    fn repairs_ids_and_default() {
        let c = Config::parse(r#"{"default_profile":"gone","profiles":[{"id":"a"},{"id":"a","apps":[" Codex.EXE ",""]}]}"#).unwrap();
        assert_eq!(c.default_profile, "a");
        assert_ne!(c.profiles[0].id, c.profiles[1].id);
        assert_eq!(c.profiles[1].apps, ["codex"]);
    }

    #[test]
    fn picks_profile_by_choice_then_app_then_default() {
        let mut c = Config::default();
        c.profiles.push(Profile { id: "codex".into(), apps: vec!["codex".into()], ..Default::default() });
        assert_eq!(c.resolve(None, "Codex.exe").id, "codex");
        assert_eq!(c.resolve(None, "chrome").id, "default");
        assert_eq!(c.resolve(Some("default"), "codex").id, "default");
        assert_eq!(c.resolve(Some("missing"), "").id, "default");
    }

    #[test]
    fn mouse_mode_is_off_for_older_files_and_applies_everywhere_when_on() {
        let mut c = Config::parse(r#"{"version":2,"profiles":[{"id":"mouse-mode","apps":["codex"]}]}"#).unwrap();
        assert_eq!((c.mode, &c.mouse), (Mode::Agent, &mouse_profile()));
        assert_ne!(c.profiles[0].id, MOUSE_PROFILE);
        let own = c.profiles[0].id.clone();
        assert_eq!(c.resolve(None, "codex").id, own);
        c.mode = Mode::Mouse;
        assert_eq!(c.resolve(Some(&own), "codex").id, MOUSE_PROFILE);
        c.mouse.left_stick.speed = 99.0;
        assert_eq!(c.sanitized().mouse.left_stick.speed, 5.0);
    }

    #[test]
    fn broken_file_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        std::fs::write(&path, "{ nope").unwrap();
        let (c, warning) = Config::load(&path);
        assert_eq!(c, Config::default());
        assert!(warning.is_some());
        assert_eq!(std::fs::read_to_string(dir.path().join("config.broken.json")).unwrap(), "{ nope");
    }
}
