//! Turns button edges into started and stopped actions. No clocks and no I/O, so it can be tested directly.
use crate::config::{Action, Binding, Control};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    Start(Control, Action),
    Stop(Control, Action),
}

#[derive(Debug)]
enum State {
    /// Down, and not yet known whether this is a tap or a hold.
    Pending { since: u64, binding: Binding },
    /// Released once, waiting for a possible second press.
    AwaitSecond { until: u64, binding: Binding },
    /// The action runs until the button is released. It keeps its own copy, so a profile change while the
    /// button is held cannot leave a key stuck.
    Active(Action),
}

#[derive(Debug, Default)]
pub struct Engine {
    states: BTreeMap<Control, State>,
}

impl Engine {
    pub fn press(&mut self, c: Control, binding: &Binding, now: u64, out: &mut Vec<Effect>) {
        match self.states.remove(&c) {
            Some(State::AwaitSecond { binding, until }) if now < until => return self.activate(c, binding.double, out),
            Some(State::AwaitSecond { binding, .. }) => tap(c, binding.press, out),
            Some(s @ (State::Pending { .. } | State::Active(_))) => {
                self.states.insert(c, s);
                return;
            }
            None => {}
        }
        if binding.hold.is_none() && binding.double.is_none() {
            self.activate(c, binding.press.clone(), out);
        } else {
            self.states.insert(c, State::Pending { since: now, binding: binding.clone() });
        }
    }

    pub fn release(&mut self, c: Control, now: u64, double_ms: u64, out: &mut Vec<Effect>) {
        match self.states.remove(&c) {
            Some(State::Active(a)) => out.push(Effect::Stop(c, a)),
            Some(State::Pending { binding, .. }) if !binding.double.is_none() => {
                self.states.insert(c, State::AwaitSecond { until: now + double_ms, binding });
            }
            Some(State::Pending { binding, .. }) => tap(c, binding.press, out),
            Some(s @ State::AwaitSecond { .. }) => {
                self.states.insert(c, s);
            }
            None => {}
        }
    }

    pub fn tick(&mut self, now: u64, hold_ms: u64, out: &mut Vec<Effect>) {
        let due: Vec<Control> = self
            .states
            .iter()
            .filter(|(_, s)| match s {
                State::Pending { since, .. } => now >= since + hold_ms,
                State::AwaitSecond { until, .. } => now >= *until,
                State::Active(_) => false,
            })
            .map(|(c, _)| *c)
            .collect();
        for c in due {
            match self.states.remove(&c) {
                Some(State::Pending { binding, .. }) => {
                    let action = if binding.hold.is_none() { binding.press } else { binding.hold };
                    self.activate(c, action, out);
                }
                Some(State::AwaitSecond { binding, .. }) => tap(c, binding.press, out),
                _ => {}
            }
        }
    }

    /// Stops everything. Buttons still held do nothing until they are pressed again.
    pub fn release_all(&mut self, out: &mut Vec<Effect>) {
        for (c, s) in std::mem::take(&mut self.states) {
            if let State::Active(a) = s {
                out.push(Effect::Stop(c, a));
            }
        }
    }

    fn activate(&mut self, c: Control, action: Action, out: &mut Vec<Effect>) {
        if !action.is_none() {
            out.push(Effect::Start(c, action.clone()));
            self.states.insert(c, State::Active(action));
        }
    }
}

fn tap(c: Control, action: Action, out: &mut Vec<Effect>) {
    if !action.is_none() {
        out.push(Effect::Start(c, action.clone()));
        out.push(Effect::Stop(c, action));
    }
}

/// On/off with a gap between the two thresholds, so a trigger or stick resting on the edge does not chatter.
pub fn hysteresis(was_on: bool, value: f32, threshold: f32) -> bool {
    value >= if was_on { threshold * 0.75 } else { threshold }
}

/// Removes the dead zone and gives fine control near the centre.
pub fn stick_curve(value: f32, deadzone: f32) -> f32 {
    let v = value.abs().min(1.0);
    if v <= deadzone {
        return 0.0;
    }
    let t = (v - deadzone) / (1.0 - deadzone);
    (t * t * 0.8 + t * 0.2).copysign(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use Control::{A, B};

    const HOLD: u64 = 200;
    const DOUBLE: u64 = 250;

    fn key(k: &str) -> Action {
        Action::keys(&[k])
    }
    fn start(a: Action) -> Effect {
        Effect::Start(A, a)
    }
    fn stop(a: Action) -> Effect {
        Effect::Stop(A, a)
    }

    /// Runs (time, pressed) edges with a tick every 10 ms.
    fn run(binding: &Binding, edges: &[(u64, bool)], end: u64) -> Vec<(u64, Effect)> {
        let (mut e, mut log) = (Engine::default(), vec![]);
        for now in (0..=end).step_by(10) {
            let mut out = vec![];
            for (_, down) in edges.iter().filter(|(t, _)| *t == now) {
                if *down {
                    e.press(A, binding, now, &mut out);
                } else {
                    e.release(A, now, DOUBLE, &mut out);
                }
            }
            e.tick(now, HOLD, &mut out);
            log.extend(out.into_iter().map(|x| (now, x)));
        }
        log
    }

    #[test]
    fn plain_press_follows_the_button() {
        let b = Binding { press: key("Tab"), ..Default::default() };
        assert_eq!(run(&b, &[(10, true), (900, false)], 1000), [(10, start(key("Tab"))), (900, stop(key("Tab")))]);
    }

    #[test]
    fn tap_and_hold_are_told_apart() {
        let b = Binding { press: key("Enter"), hold: Action::Voice, ..Default::default() };
        assert_eq!(run(&b, &[(0, true), (100, false)], 600), [(100, start(key("Enter"))), (100, stop(key("Enter")))]);
        assert_eq!(run(&b, &[(0, true), (500, false)], 600), [(200, start(Action::Voice)), (500, stop(Action::Voice))]);
    }

    #[test]
    fn short_tap_of_a_hold_only_button_does_nothing() {
        let b = Binding { hold: Action::Voice, ..Default::default() };
        assert!(run(&b, &[(0, true), (100, false)], 600).is_empty());
    }

    #[test]
    fn double_press_replaces_the_single_one() {
        let b = Binding { press: key("KeyA"), double: key("KeyB"), ..Default::default() };
        assert_eq!(
            run(&b, &[(0, true), (50, false), (150, true), (200, false)], 900),
            [(150, start(key("KeyB"))), (200, stop(key("KeyB")))]
        );
        assert_eq!(run(&b, &[(0, true), (50, false)], 900), [(300, start(key("KeyA"))), (300, stop(key("KeyA")))]);
        // Held without a hold action: the normal action is held instead.
        assert_eq!(run(&b, &[(0, true), (500, false)], 900), [(200, start(key("KeyA"))), (500, stop(key("KeyA")))]);
    }

    #[test]
    fn release_all_stops_active_actions_once() {
        let (mut e, mut out) = (Engine::default(), vec![]);
        e.press(A, &Binding { press: key("AltRight"), ..Default::default() }, 0, &mut out);
        e.press(B, &Binding { press: key("Tab"), hold: Action::Voice, ..Default::default() }, 0, &mut out);
        out.clear();
        e.release_all(&mut out);
        assert_eq!(out, [stop(key("AltRight"))]);
        out.clear();
        e.release(A, 10, DOUBLE, &mut out);
        e.release(B, 10, DOUBLE, &mut out);
        e.tick(1000, HOLD, &mut out);
        assert!(out.is_empty());
    }

    #[test]
    fn analog_helpers() {
        assert!(!hysteresis(false, 0.3, 0.35) && hysteresis(true, 0.3, 0.35) && !hysteresis(true, 0.2, 0.35));
        assert_eq!(stick_curve(0.1, 0.18), 0.0);
        assert!((stick_curve(-1.0, 0.18) + 1.0).abs() < 1e-5);
        assert!(stick_curve(0.5, 0.18) < 0.5);
    }
}
