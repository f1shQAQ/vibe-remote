//! The pad loop: reads the pad, runs the mapping and carries out the actions.
use crate::bridge::{Hub, Press};
use crate::cards;
use crate::config::{Action, Config, Control, Mode, Profile, Stick, StickMode, VoiceMode};
use crate::engine::{hysteresis, stick_curve, Effect, Engine};
use crate::focus;
use crate::foreground::{self, Foreground};
use crate::output::{Backend, Keyboard};
use crate::voice::{self, Helper, HelperState, VoiceEvent};
use gilrs::ff::{BaseEffect, BaseEffectType, Effect as Rumble, EffectBuilder, Replay, Ticks};
use gilrs::{Axis, Button, EventType, GamepadId, Gilrs};
use serde::Serialize;
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Pad {
    pub id: usize,
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Status {
    pub pads: Vec<Pad>,
    /// The pad whose input is used: the chosen one, or the last one touched.
    pub pad: Option<usize>,
    pub chosen_pad: Option<usize>,
    pub pressed: BTreeSet<Control>,
    /// Left x/y, right x/y, left and right trigger, in hundredths.
    pub axes: [i32; 6],
    pub paused: bool,
    /// Our own window is in front: input is shown, not carried out.
    pub preview: bool,
    pub profile: String,
    pub forced_profile: Option<String>,
    /// The last program in front other than this one.
    pub app: String,
    pub helper: HelperState,
    pub toolbar: bool,
    pub talking: bool,
}

pub enum Event {
    Status(Status),
    Notice(String),
}

pub enum Command {
    Config(Box<Config>),
    TogglePause,
    ForceProfile(Option<String>),
    ChoosePad(Option<usize>),
    LaunchVoice,
    Voice(Option<VoiceEvent>),
    Card(cards::Outcome),
    /// The search for a text field is over.
    Focused(Arc<AtomicBool>),
    Rumble,
    Quit,
}

#[derive(Clone)]
pub struct Handle(Sender<Command>);

impl Handle {
    pub fn send(&self, c: Command) {
        let _ = self.0.send(c);
    }
}

/// Starts the loop on its own thread. Join the thread after `Quit` to be sure that every key is up.
pub fn spawn(config: Config, hub: Arc<Hub>, on_event: impl Fn(Event) + Send + 'static) -> (Handle, std::thread::JoinHandle<()>) {
    let (tx, rx) = mpsc::channel();
    let handle = Handle(tx);
    let (h, commands) = (handle.clone(), handle.clone());
    let helper = Helper::new(move |e| h.send(Command::Voice(e)));
    let body = move || run(config, hub, helper, rx, commands, on_event);
    let thread = std::thread::Builder::new().name("pad".into()).spawn(body).expect("start pad thread");
    (handle, thread)
}

const STICK_BUTTONS: [(usize, f32, Control); 8] = [
    (0, -1.0, Control::LsLeft),
    (0, 1.0, Control::LsRight),
    (1, 1.0, Control::LsUp),
    (1, -1.0, Control::LsDown),
    (2, -1.0, Control::RsLeft),
    (2, 1.0, Control::RsRight),
    (3, 1.0, Control::RsUp),
    (3, -1.0, Control::RsDown),
];
const STICK_BUTTON_AT: f32 = 0.55;
const REPEAT_AFTER: u64 = 420;
const REPEAT_EVERY: u64 = 45;

/// Everything after "which buttons are down", separate from the pad so it can be tested.
pub struct Mapper {
    pub config: Config,
    pub status: Status,
    engine: Engine,
    keyboard: Keyboard,
    hub: Arc<Hub>,
    helper: Helper,
    foreground: Foreground,
    own_window: bool,
    repeating: Vec<(Control, String, u64)>,
    scroll_rest: [(f32, f32); 2],
    mouse_rest: [(f32, f32); 2],
    /// Approval cards to answer, carried out on another thread because looking for the buttons takes a moment.
    card_presses: Vec<bool>,
    /// The recording waits for a text field, until this time at the latest. The flag turns false when it no longer does.
    focusing: Option<(Arc<AtomicBool>, u64)>,
    /// Searches to start, also on another thread.
    searches: Vec<Arc<AtomicBool>>,
    notices: Vec<String>,
    rumbles: Vec<(u16, u32)>,
}

impl Mapper {
    pub fn new(config: Config, backend: Box<dyn Backend>, hub: Arc<Hub>, helper: Helper) -> Self {
        let mut m = Self {
            config: Config::default(),
            status: Status::default(),
            engine: Engine::default(),
            keyboard: Keyboard::new(backend),
            hub,
            helper,
            foreground: Foreground::default(),
            own_window: false,
            repeating: vec![],
            scroll_rest: Default::default(),
            mouse_rest: Default::default(),
            card_presses: vec![],
            focusing: None,
            searches: vec![],
            notices: vec![],
            rumbles: vec![],
        };
        m.set_config(config);
        m
    }

    pub fn set_config(&mut self, config: Config) {
        self.hub.wait_secs.store(config.approval_wait_secs, Relaxed);
        // A voice key held under the old settings would not be released under the new ones.
        if self.config.voice != config.voice || self.config.mode != config.mode {
            self.release_all();
        }
        self.config = config;
        self.refresh_preview();
        self.refresh_profile();
    }

    fn profile(&self) -> &Profile {
        self.config.resolve(self.status.forced_profile.as_deref(), &self.foreground.app)
    }

    fn refresh_profile(&mut self) {
        if self.status.forced_profile.as_deref().is_some_and(|id| self.config.profile(id).is_none()) {
            self.status.forced_profile = None;
        }
        self.status.profile = self.profile().id.clone();
    }

    pub fn force_profile(&mut self, id: Option<String>) {
        self.status.forced_profile = id;
        self.refresh_profile();
    }

    /// A mouse has to work in our own window too, or the pad could not even switch the mode back.
    fn refresh_preview(&mut self) {
        let preview = self.own_window && self.config.mode != Mode::Mouse;
        if preview && !self.status.preview {
            self.release_all();
        }
        self.status.preview = preview;
    }

    pub fn set_foreground(&mut self, f: Foreground) {
        self.own_window = f.pid == std::process::id();
        self.refresh_preview();
        if self.own_window {
            return;
        }
        if !f.app.is_empty() {
            // Keep the last real program while our own window is in front, so the UI can offer it.
            self.status.app = f.app.clone();
            self.foreground = f;
            self.refresh_profile();
        }
    }

    pub fn release_all(&mut self) {
        let mut out = vec![];
        self.engine.release_all(&mut out);
        self.carry_out(out, 0);
        self.repeating.clear();
        self.keyboard.release_all();
    }

    pub fn toggle_pause(&mut self) {
        self.status.paused = !self.status.paused;
        if self.status.paused {
            self.release_all();
        }
        self.notices.push(if self.status.paused { "手柄映射已暂停" } else { "手柄映射已恢复" }.into());
        self.rumble(0.5, 120);
    }

    fn rumble(&mut self, strength: f32, ms: u32) {
        if self.config.rumble {
            self.rumbles.push(((strength * 65535.0) as u16, ms));
        }
    }

    pub fn button(&mut self, c: Control, down: bool, now: u64) {
        let changed = if down { self.status.pressed.insert(c) } else { self.status.pressed.remove(&c) };
        if !changed || self.status.preview {
            return;
        }
        let mut out = vec![];
        if down {
            let binding = self.profile().bindings.get(&c).cloned().unwrap_or_default();
            // While paused only the button that ends the pause works.
            let resumes = [&binding.press, &binding.hold, &binding.double].contains(&&Action::TogglePause);
            if !self.status.paused || resumes {
                self.engine.press(c, &binding, now, &mut out);
            }
        } else {
            self.engine.release(c, now, self.config.double_ms, &mut out);
        }
        self.carry_out(out, now);
    }

    /// `axes` are the raw stick positions and triggers; `dt` is in seconds.
    pub fn tick(&mut self, axes: [f32; 6], now: u64, dt: f32) {
        self.status.axes = axes.map(|v| (v * 100.0).round() as i32);
        for (c, v) in [(Control::Lt, axes[4]), (Control::Rt, axes[5])] {
            let on = hysteresis(self.status.pressed.contains(&c), v, self.config.trigger_threshold);
            self.button(c, on, now);
        }
        let sticks = {
            let p = self.profile();
            [p.left_stick.clone(), p.right_stick.clone()]
        };
        for (axis, sign, c) in STICK_BUTTONS {
            let on = sticks[axis / 2].mode == StickMode::Buttons
                && hysteresis(self.status.pressed.contains(&c), axes[axis] * sign, STICK_BUTTON_AT);
            self.button(c, on, now);
        }
        let mut out = vec![];
        self.engine.tick(now, self.config.hold_ms, &mut out);
        self.carry_out(out, now);
        if self.focusing.as_ref().is_some_and(|(_, until)| now >= *until) {
            self.stop_waiting();
            self.record(true);
        }
        for (_, code, next) in &mut self.repeating {
            if now >= *next {
                *next = now + REPEAT_EVERY;
                self.keyboard.repeat(code);
            }
        }
        if !self.status.paused && !self.status.preview {
            for (i, stick) in sticks.iter().enumerate() {
                self.stick(i, stick, axes[i * 2], axes[i * 2 + 1], dt);
            }
        }
    }

    fn stick(&mut self, i: usize, stick: &Stick, x: f32, y: f32, dt: f32) {
        let (x, y) = (stick_curve(x, self.config.deadzone), stick_curve(y, self.config.deadzone));
        let y = if stick.invert { -y } else { y };
        // Sends whole units and carries the rest over to the next tick.
        let whole = |rest: &mut f32, add: f32, unit: f32| {
            *rest = if add == 0.0 { 0.0 } else { *rest + add };
            let n = (*rest / unit).trunc() * unit;
            *rest -= n;
            n as i32
        };
        match stick.mode {
            StickMode::Scroll => {
                // Full tilt is about 25 notches a second.
                let speed = 3000.0 * stick.speed * dt;
                let rest = &mut self.scroll_rest[i];
                let (sx, sy) = (whole(&mut rest.0, x * speed, 30.0), whole(&mut rest.1, y * speed, 30.0));
                if sx != 0 || sy != 0 {
                    self.keyboard.backend.scroll(sx, sy);
                }
            }
            StickMode::Mouse => {
                let speed = 1400.0 * stick.speed * dt;
                let rest = &mut self.mouse_rest[i];
                let (mx, my) = (whole(&mut rest.0, x * speed, 1.0), whole(&mut rest.1, -y * speed, 1.0));
                if mx != 0 || my != 0 {
                    self.keyboard.backend.move_mouse(mx, my);
                }
            }
            StickMode::Off | StickMode::Buttons => {}
        }
    }

    fn carry_out(&mut self, effects: Vec<Effect>, now: u64) {
        for e in effects {
            match e {
                Effect::Start(c, a) => self.start(c, a, now),
                Effect::Stop(c, a) => self.stop(c, a),
            }
        }
    }

    fn start(&mut self, c: Control, action: Action, now: u64) {
        match action {
            Action::None => {}
            Action::Keys { keys } => {
                self.keyboard.down(&keys);
                if let Some(k) = keys.last().filter(|k| crate::keys::repeats(k)) {
                    self.repeating.push((c, k.clone(), now + REPEAT_AFTER));
                }
            }
            Action::Click { button } => self.keyboard.click(button, true),
            Action::Text { text } => self.keyboard.backend.text(&text),
            Action::Voice => self.voice(now),
            Action::Approve => self.answer(true),
            Action::Reject => self.answer(false),
            Action::SwitchProfile { profile } => {
                let forced = (self.status.forced_profile.as_ref() != Some(&profile)).then_some(profile);
                self.force_profile(forced);
                let name = self.profile().name.clone();
                self.notices.push(format!("当前配置：{name}"));
                self.rumble(0.4, 90);
            }
            Action::TogglePause => self.toggle_pause(),
        }
    }

    fn stop(&mut self, c: Control, action: Action) {
        match action {
            Action::Keys { keys } => {
                self.repeating.retain(|(r, ..)| *r != c);
                self.keyboard.up(&keys);
            }
            Action::Click { button } => self.keyboard.click(button, false),
            // Released while still waiting: nothing has started.
            Action::Voice if self.stop_waiting() => {}
            Action::Voice => self.record(false),
            _ => {}
        }
    }

    fn answer(&mut self, allow: bool) {
        match self.hub.press(allow) {
            Press::Decided if allow => self.rumble(0.4, 80),
            Press::Decided => self.rumble(0.8, 180),
            Press::Ignored => {}
            Press::Free => {
                let p = self.profile();
                let keys = if allow { p.approve_keys.clone() } else { p.reject_keys.clone() };
                if keys.is_empty() && self.config.grok_bot && cards::may_be_in_front(&self.foreground.app) {
                    self.card_presses.push(allow);
                }
                self.keyboard.down(&keys);
                self.keyboard.up(&keys);
            }
        }
    }

    pub fn on_card(&mut self, outcome: cards::Outcome) {
        let notice = match outcome {
            cards::Outcome::Pressed => return self.rumble(0.4, 80),
            cards::Outcome::NotInFront => return,
            cards::Outcome::NoCard => "没有在 Grok Bot 里看到等待审批的卡片",
            cards::Outcome::Several => "屏幕上有多张审批卡片，请用鼠标选择",
            cards::Outcome::Failed => "没能按到 Grok Bot 的按钮，请用鼠标点击",
        };
        self.notices.push(notice.into());
        self.rumble(0.8, 180);
    }

    fn voice(&mut self, now: u64) {
        if !self.config.voice.focus_input {
            return self.record(true);
        }
        self.stop_waiting();
        let wanted = Arc::new(AtomicBool::new(true));
        self.searches.push(wanted.clone());
        self.focusing = Some((wanted, now + focus::MAX_WAIT_MS));
    }

    /// Returns whether the recording was still waiting for a text field.
    fn stop_waiting(&mut self) -> bool {
        self.focusing.take().inspect(|(wanted, _)| wanted.store(false, Relaxed)).is_some()
    }

    pub fn on_focused(&mut self, search: &Arc<AtomicBool>) {
        // An earlier press may have left a search behind.
        if self.focusing.as_ref().is_some_and(|(wanted, _)| Arc::ptr_eq(wanted, search)) {
            self.stop_waiting();
            self.record(true);
        }
    }

    fn record(&mut self, start: bool) {
        if self.config.voice.mode == VoiceMode::Keys {
            let keys = self.config.voice.keys.clone();
            if start {
                self.keyboard.down(&keys);
            } else {
                self.keyboard.up(&keys);
            }
            self.status.talking = start;
        } else if !self.helper.send(start) && start {
            if self.helper.state() != HelperState::Starting {
                self.helper.launch();
            }
            self.notices.push("语音组件还没启动，请在系统弹窗里选择“是”，然后再按一次".into());
            self.rumble(0.8, 180);
        }
    }

    pub fn on_voice(&mut self, event: Option<VoiceEvent>) {
        match event {
            Some(VoiceEvent::Started) => {
                self.status.talking = true;
                self.rumble(0.35, 70);
            }
            Some(VoiceEvent::Stopped) => self.status.talking = false,
            Some(VoiceEvent::Failed { message }) => {
                self.status.talking = false;
                self.notices.push(message);
                self.rumble(0.8, 180);
            }
            None => {}
        }
        self.status.helper = self.helper.state();
    }

    pub fn launch_voice_if_needed(&self) {
        if self.config.voice.mode == VoiceMode::Doubao && self.config.uses_voice() {
            self.helper.launch();
        }
    }
}

/// The triggers are missing here: they are read as analog values.
const BUTTONS: [(Button, Control); 14] = [
    (Button::South, Control::A),
    (Button::East, Control::B),
    (Button::West, Control::X),
    (Button::North, Control::Y),
    (Button::LeftTrigger, Control::Lb),
    (Button::RightTrigger, Control::Rb),
    (Button::Select, Control::Back),
    (Button::Start, Control::Start),
    (Button::LeftThumb, Control::LsClick),
    (Button::RightThumb, Control::RsClick),
    (Button::DPadUp, Control::DpadUp),
    (Button::DPadDown, Control::DpadDown),
    (Button::DPadLeft, Control::DpadLeft),
    (Button::DPadRight, Control::DpadRight),
];

fn control(b: Button) -> Option<Control> {
    BUTTONS.iter().find(|(x, _)| *x == b).map(|(_, c)| *c)
}

fn axes(g: &Gilrs, id: Option<GamepadId>) -> [f32; 6] {
    let Some(pad) = id.and_then(|id| g.connected_gamepad(id)) else { return [0.0; 6] };
    let trigger = |b: Button, a: Axis| pad.button_data(b).map(|d| d.value()).unwrap_or(0.0).max(pad.value(a)).clamp(0.0, 1.0);
    [
        pad.value(Axis::LeftStickX),
        pad.value(Axis::LeftStickY),
        pad.value(Axis::RightStickX),
        pad.value(Axis::RightStickY),
        trigger(Button::LeftTrigger2, Axis::LeftZ),
        trigger(Button::RightTrigger2, Axis::RightZ),
    ]
}

fn play(g: &mut Gilrs, id: GamepadId, magnitude: u16, ms: u32) -> Option<Rumble> {
    if !g.connected_gamepad(id)?.is_ff_supported() {
        return None;
    }
    let effect = EffectBuilder::new()
        .add_effect(BaseEffect {
            kind: BaseEffectType::Strong { magnitude },
            scheduling: Replay { play_for: Ticks::from_ms(ms), ..Default::default() },
            envelope: Default::default(),
        })
        .repeat(gilrs::ff::Repeat::For(Ticks::from_ms(ms)))
        .gamepads(&[id])
        .finish(g)
        .ok()?;
    effect.play().ok()?;
    Some(effect)
}

fn run(config: Config, hub: Arc<Hub>, helper: Helper, rx: Receiver<Command>, commands: Handle, on_event: impl Fn(Event)) {
    let backend = match crate::output::system() {
        Ok(b) => b,
        Err(e) => return on_event(Event::Notice(e)),
    };
    let mut g = match Gilrs::new() {
        Ok(g) | Err(gilrs::Error::NotImplemented(g)) => g,
        Err(e) => return on_event(Event::Notice(format!("无法读取手柄：{e}"))),
    };
    let mut m = Mapper::new(config, backend, hub.clone(), helper);
    m.launch_voice_if_needed();

    let start = Instant::now();
    let mut pad: Option<GamepadId> = None;
    let mut last_tick = Instant::now();
    let mut last_slow: Option<Instant> = None;
    let mut last_input: Option<Instant> = None;
    let mut last_sent = (Instant::now(), None::<Status>);
    let mut playing: Vec<(Instant, Rumble)> = vec![];

    let mut answering = false;
    let mut in_front = String::new();

    'main: loop {
        while let Ok(c) = rx.try_recv() {
            match c {
                Command::Config(c) => {
                    m.set_config(*c);
                    if m.helper.state() == HelperState::Off {
                        m.launch_voice_if_needed();
                    }
                }
                Command::TogglePause => m.toggle_pause(),
                Command::ForceProfile(id) => m.force_profile(id),
                Command::ChoosePad(id) => m.status.chosen_pad = id,
                Command::LaunchVoice => m.helper.launch(),
                Command::Voice(e) => m.on_voice(e),
                Command::Card(o) => {
                    answering = false;
                    m.on_card(o);
                }
                Command::Focused(search) => m.on_focused(&search),
                Command::Rumble => m.rumble(0.7, 160),
                Command::Quit => break 'main,
            }
        }

        let idle = if m.status.pads.is_empty() { 40 } else { 8 };
        let mut next = g.next_event_blocking(Some(Duration::from_millis(idle)));
        let now = start.elapsed().as_millis() as u64;
        while let Some(e) = next {
            let allowed = m.status.chosen_pad.is_none_or(|c| c == usize::from(e.id));
            match e.event {
                EventType::ButtonPressed(b, _) if allowed => {
                    last_input = Some(Instant::now());
                    if pad != Some(e.id) {
                        m.release_all();
                        m.status.pressed.clear();
                        pad = Some(e.id);
                    }
                    if let Some(c) = control(b) {
                        m.button(c, true, now);
                    }
                }
                EventType::ButtonReleased(b, _) if pad == Some(e.id) => {
                    if let Some(c) = control(b) {
                        m.button(c, false, now);
                    }
                }
                EventType::Disconnected if pad == Some(e.id) => {
                    m.release_all();
                    m.status.pressed.clear();
                    pad = None;
                }
                _ => {}
            }
            next = g.next_event();
        }

        // Choose a pad when there is none, or when the choice changed.
        let wanted = m.status.chosen_pad;
        if pad.is_none_or(|p| g.connected_gamepad(p).is_none() || wanted.is_some_and(|w| w != usize::from(p))) {
            let found = g.gamepads().map(|(id, _)| id).find(|id| wanted.is_none_or(|w| w == usize::from(*id)));
            if found != pad {
                m.release_all();
                m.status.pressed.clear();
                pad = found;
            }
        }
        // An event can get lost, for example while the computer sleeps. The pad's own state has the last word.
        if let Some(p) = pad.and_then(|id| g.connected_gamepad(id)) {
            let stuck: Vec<Control> =
                BUTTONS.iter().filter(|(b, c)| !p.is_pressed(*b) && m.status.pressed.contains(c)).map(|(_, c)| *c).collect();
            for c in stuck {
                m.button(c, false, now);
            }
        }

        let a = axes(&g, pad);
        if a.iter().any(|v| v.abs() > 0.4) {
            last_input = Some(Instant::now());
        }
        let dt = last_tick.elapsed().as_secs_f32().min(0.05);
        last_tick = Instant::now();
        m.tick(a, now, dt);

        if last_slow.is_none_or(|t| t.elapsed() > Duration::from_millis(250)) {
            last_slow = Some(Instant::now());
            let before = std::mem::take(&mut in_front);
            m.set_foreground(foreground::current());
            in_front = if m.own_window { String::new() } else { m.foreground.app.clone() };
            if m.config.grok_bot && in_front == cards::GROK_BOT && before != in_front {
                std::thread::spawn(cards::prepare);
            }
            if m.config.voice.focus_input && m.config.uses_voice() && !in_front.is_empty() && before != in_front {
                std::thread::spawn(focus::prepare);
            }
            m.status.pads = g.gamepads().map(|(id, p)| Pad { id: id.into(), name: p.name().to_string() }).collect();
            m.status.toolbar = m.config.voice.mode == VoiceMode::Doubao && voice::toolbar_visible();
            m.status.helper = m.helper.state();
        }
        m.status.pad = pad.map(usize::from);
        let recent = Duration::from_secs(m.config.approval_recent_minutes * 60);
        let available = pad.is_some() && !m.status.paused && last_input.is_some_and(|t| t.elapsed() < recent);
        hub.available.store(available, Relaxed);

        playing.retain(|(until, _)| *until > Instant::now());
        for (magnitude, ms) in std::mem::take(&mut m.rumbles) {
            if let Some(e) = pad.and_then(|id| play(&mut g, id, magnitude, ms)) {
                playing.push((Instant::now() + Duration::from_millis(ms as u64 + 60), e));
            }
        }
        for allow in std::mem::take(&mut m.card_presses) {
            // One at a time: a second press must not land on the card that comes next.
            if !std::mem::replace(&mut answering, true) {
                let commands = commands.clone();
                std::thread::spawn(move || commands.send(Command::Card(cards::answer(cards::GROK_BOT, allow))));
            }
        }
        for wanted in std::mem::take(&mut m.searches) {
            let commands = commands.clone();
            std::thread::spawn(move || {
                focus::focus_input(&wanted);
                commands.send(Command::Focused(wanted));
            });
        }
        for n in std::mem::take(&mut m.notices) {
            on_event(Event::Notice(n));
        }
        if last_sent.0.elapsed() > Duration::from_millis(33) && last_sent.1.as_ref() != Some(&m.status) {
            last_sent = (Instant::now(), Some(m.status.clone()));
            on_event(Event::Status(m.status.clone()));
        }
    }

    hub.available.store(false, Relaxed);
    m.release_all();
    m.helper.close();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Binding;
    use crate::output::fake::Log;

    fn mapper() -> (Mapper, Log) {
        let log = Log::default();
        let hub = Hub::new(|_, _| {});
        (Mapper::new(Config::default(), Box::new(log.clone()), hub, Helper::new(|_| {})), log)
    }

    fn other_app(m: &mut Mapper, app: &str) {
        m.set_foreground(Foreground { app: app.into(), pid: 0 });
    }

    #[test]
    fn default_buttons_press_their_keys() {
        let (mut m, log) = mapper();
        m.button(Control::Lb, true, 0);
        m.button(Control::Lb, false, 50);
        assert_eq!(log.take(), ["+ShiftLeft", "+Tab", "-Tab", "-ShiftLeft"]);
    }

    #[test]
    fn held_arrow_repeats_and_stops() {
        let (mut m, log) = mapper();
        m.button(Control::DpadDown, true, 0);
        for now in (0..=600).step_by(10) {
            m.tick([0.0; 6], now, 0.01);
        }
        m.button(Control::DpadDown, false, 600);
        m.tick([0.0; 6], 1200, 0.01);
        let l = log.take();
        assert!(l.len() > 4 && l.iter().filter(|x| *x == "-ArrowDown").count() == 1 && l.last().unwrap() == "-ArrowDown", "{l:?}");
    }

    #[test]
    fn approve_without_a_request_only_uses_the_profile_keys() {
        let (mut m, log) = mapper();
        m.button(Control::B, true, 0);
        m.button(Control::B, false, 50);
        assert!(log.take().is_empty(), "must not guess a key");
        let mut c = m.config.clone();
        c.profiles[0].approve_keys = vec!["Enter".into()];
        m.set_config(c);
        m.button(Control::B, true, 100);
        assert_eq!(log.take(), ["+Enter", "-Enter"]);
    }

    #[test]
    fn approval_cards_are_only_for_grok_bot() {
        let (mut m, log) = mapper();
        let press = |m: &mut Mapper, c| {
            m.button(c, true, 0);
            m.button(c, false, 10);
            std::mem::take(&mut m.card_presses)
        };
        other_app(&mut m, "chrome");
        assert!(press(&mut m, Control::B).is_empty());
        other_app(&mut m, "Grok Bot.exe".to_lowercase().trim_end_matches(".exe"));
        assert_eq!(press(&mut m, Control::B), [true]);
        assert_eq!(press(&mut m, Control::X), [false]);
        m.config.grok_bot = false;
        assert!(press(&mut m, Control::B).is_empty());
        assert!(log.take().is_empty());
    }

    #[test]
    fn pausing_releases_keys_and_ignores_the_rest() {
        let (mut m, log) = mapper();
        m.button(Control::Rb, true, 0);
        m.button(Control::RsClick, true, 10);
        assert_eq!(log.take(), ["+Tab", "-Tab"]);
        m.button(Control::RsClick, false, 20);
        m.button(Control::Start, true, 30);
        m.button(Control::Start, false, 40);
        m.tick([0.0, 1.0, 0.0, 0.0, 0.0, 0.0], 50, 0.05);
        assert!(log.take().is_empty());
        m.button(Control::RsClick, true, 60);
        m.button(Control::Start, true, 70);
        assert_eq!(log.take(), ["+Enter"]);
    }

    #[test]
    fn own_window_shows_input_without_acting() {
        let (mut m, log) = mapper();
        m.button(Control::Rb, true, 0);
        m.set_foreground(Foreground { app: "vibe-remote".into(), pid: std::process::id() });
        assert_eq!(log.take(), ["+Tab", "-Tab"]);
        m.button(Control::Start, true, 10);
        assert!(m.status.pressed.contains(&Control::Start) && log.take().is_empty());
        other_app(&mut m, "codex");
        m.button(Control::Start, false, 20);
        assert!(log.take().is_empty());
    }

    #[test]
    fn key_held_across_a_profile_change_is_released_as_pressed() {
        let (mut m, log) = mapper();
        let mut c = m.config.clone();
        let bindings = [(Control::Rb, Binding { press: Action::keys(&["KeyZ"]), ..Default::default() })].into_iter().collect();
        c.profiles.push(Profile { id: "codex".into(), apps: vec!["codex".into()], bindings, ..Default::default() });
        m.set_config(c);
        m.button(Control::Rb, true, 0);
        other_app(&mut m, "codex");
        m.button(Control::Rb, false, 10);
        m.button(Control::Rb, true, 20);
        m.button(Control::Rb, false, 30);
        assert_eq!(log.take(), ["+Tab", "-Tab", "+KeyZ", "-KeyZ"]);
    }

    #[test]
    fn sticks_scroll_and_act_as_buttons() {
        let (mut m, log) = mapper();
        for i in 0..10 {
            m.tick([0.0, 1.0, 0.0, 0.0, 0.0, 0.0], i * 10, 0.01);
        }
        let l = log.take();
        assert!(!l.is_empty() && l.iter().all(|x| x.starts_with("scroll 0 ") && !x.contains('-')), "{l:?}");
        let mut c = m.config.clone();
        c.profiles[0].right_stick.mode = StickMode::Buttons;
        c.profiles[0].bindings.insert(Control::RsLeft, Binding { press: Action::keys(&["KeyQ"]), ..Default::default() });
        m.set_config(c);
        m.tick([0.0, 0.0, -0.9, 0.0, 0.0, 0.0], 200, 0.01);
        m.tick([0.0; 6], 210, 0.01);
        assert_eq!(log.take(), ["+KeyQ", "-KeyQ"]);
    }

    fn mouse_mode(m: &mut Mapper) {
        let mut c = m.config.clone();
        c.mode = Mode::Mouse;
        m.set_config(c);
    }

    #[test]
    fn mouse_mode_moves_scrolls_and_drags() {
        let (mut m, log) = mapper();
        mouse_mode(&mut m);
        other_app(&mut m, "codex");
        m.tick([1.0, 1.0, 0.0, 0.0, 0.0, 0.0], 0, 0.01);
        assert_eq!(log.take(), ["move 14 -14"]);
        m.button(Control::A, true, 10);
        m.tick([1.0, 0.0, 0.0, 0.0, 0.0, 0.0], 20, 0.01);
        m.button(Control::A, false, 30);
        assert_eq!(log.take(), ["+Left", "move 14 0", "-Left"]);
        m.tick([0.0, 0.0, 0.0, -1.0, 0.0, 0.0], 40, 0.01);
        assert_eq!(log.take(), ["scroll 0 -30"]);
        m.tick([0.0, 0.0, 0.0, 0.0, 0.0, 1.0], 50, 0.01);
        m.tick([0.0; 6], 60, 0.01);
        assert_eq!(log.take(), ["+Left", "-Left"]);
    }

    #[test]
    fn mouse_mode_works_in_our_own_window() {
        let (mut m, log) = mapper();
        let own = Foreground { app: "vibe-remote".into(), pid: std::process::id() };
        m.set_foreground(own.clone());
        assert!(m.status.preview);
        mouse_mode(&mut m);
        assert!(!m.status.preview);
        m.button(Control::B, true, 0);
        m.button(Control::B, false, 10);
        assert_eq!(log.take(), ["+Right", "-Right"]);
        // Back to agent mode by clicking in the window: the button that did it must not stay down.
        m.button(Control::A, true, 20);
        let mut c = m.config.clone();
        c.mode = Mode::Agent;
        m.set_config(c);
        assert_eq!(log.take(), ["+Left", "-Left"]);
        assert!(m.status.preview);
    }

    #[test]
    fn pausing_lets_go_of_a_drag() {
        let (mut m, log) = mapper();
        mouse_mode(&mut m);
        m.button(Control::A, true, 0);
        m.toggle_pause();
        assert_eq!(log.take(), ["+Left", "-Left"]);
        m.button(Control::A, false, 10);
        m.tick([1.0, 0.0, 0.0, 0.0, 0.0, 0.0], 20, 0.01);
        assert!(log.take().is_empty());
    }

    fn voice_keys(m: &mut Mapper, focus_input: bool) {
        let mut c = m.config.clone();
        c.voice.mode = VoiceMode::Keys;
        c.voice.focus_input = focus_input;
        m.set_config(c);
    }

    #[test]
    fn voice_waits_for_the_text_field() {
        let (mut m, log) = mapper();
        voice_keys(&mut m, true);
        m.button(Control::A, true, 0);
        m.tick([0.0; 6], 300, 0.01);
        let search = m.searches.pop().unwrap();
        assert!(log.take().is_empty() && !m.status.talking);
        m.on_focused(&search);
        assert!(m.status.talking);
        m.tick([0.0; 6], 5000, 0.01);
        m.button(Control::A, false, 5100);
        assert_eq!(log.take(), ["+AltRight", "-AltRight"]);
    }

    #[test]
    fn voice_starts_anyway_when_the_search_takes_too_long() {
        let (mut m, log) = mapper();
        voice_keys(&mut m, true);
        m.button(Control::A, true, 0);
        m.tick([0.0; 6], 300, 0.01);
        let search = m.searches.pop().unwrap();
        m.tick([0.0; 6], 300 + focus::MAX_WAIT_MS, 0.01);
        assert!(!search.load(Relaxed), "the focus must not move any more");
        m.on_focused(&search);
        assert_eq!(log.take(), ["+AltRight"]);
    }

    #[test]
    fn releasing_or_pausing_before_the_field_is_found_records_nothing() {
        let (mut m, log) = mapper();
        voice_keys(&mut m, true);
        m.button(Control::A, true, 0);
        m.tick([0.0; 6], 300, 0.01);
        m.button(Control::A, false, 310);
        let old = m.searches.pop().unwrap();
        m.button(Control::A, true, 400);
        m.tick([0.0; 6], 700, 0.01);
        let new = m.searches.pop().unwrap();
        m.on_focused(&old);
        assert!(!old.load(Relaxed) && new.load(Relaxed) && log.take().is_empty());
        m.toggle_pause();
        m.on_focused(&new);
        m.tick([0.0; 6], 9000, 0.01);
        assert!(!new.load(Relaxed) && log.take().is_empty());
    }

    #[test]
    fn voice_by_shortcut_is_held() {
        let (mut m, log) = mapper();
        voice_keys(&mut m, false);
        m.button(Control::A, true, 0);
        m.tick([0.0; 6], 300, 0.01);
        assert!(m.status.talking);
        m.button(Control::A, false, 900);
        assert_eq!(log.take(), ["+AltRight", "-AltRight"]);
    }
}
