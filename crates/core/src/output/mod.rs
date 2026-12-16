//! Keyboard and mouse output.
use crate::config::MouseButton;
use crate::keys::{self, Key};
use std::collections::BTreeMap;

#[cfg(not(windows))]
mod other;
#[cfg(windows)]
mod windows;

pub trait Backend {
    fn key(&mut self, key: &Key, down: bool);
    fn text(&mut self, text: &str);
    /// Positive is up / right. 120 units are one wheel notch.
    fn scroll(&mut self, x: i32, y: i32);
    fn move_mouse(&mut self, x: i32, y: i32);
    fn button(&mut self, button: MouseButton, down: bool);
}

pub fn system() -> Result<Box<dyn Backend>, String> {
    #[cfg(windows)]
    return Ok(Box::new(windows::Windows));
    #[cfg(not(windows))]
    other::Enigo::new().map(|e| Box::new(e) as Box<dyn Backend>)
}

/// Counts who holds each key and mouse button: two buttons may share a modifier, and every key must come up in the end.
pub struct Keyboard {
    pub backend: Box<dyn Backend>,
    held: BTreeMap<&'static str, u32>,
    clicks: BTreeMap<MouseButton, u32>,
}

impl Keyboard {
    pub fn new(backend: Box<dyn Backend>) -> Self {
        Self { backend, held: BTreeMap::new(), clicks: BTreeMap::new() }
    }

    pub fn down(&mut self, codes: &[String]) {
        for key in codes.iter().filter_map(|c| keys::find(c)) {
            let n = self.held.entry(key.code).or_default();
            *n += 1;
            if *n == 1 {
                self.backend.key(key, true);
            }
        }
    }

    pub fn up(&mut self, codes: &[String]) {
        for key in codes.iter().rev().filter_map(|c| keys::find(c)) {
            match self.held.get_mut(key.code) {
                Some(n) if *n > 1 => *n -= 1,
                Some(_) => {
                    self.held.remove(key.code);
                    self.backend.key(key, false);
                }
                None => {}
            }
        }
    }

    pub fn click(&mut self, button: MouseButton, down: bool) {
        let n = self.clicks.entry(button).or_default();
        match (down, *n) {
            (true, 0) | (false, 1) => self.backend.button(button, down),
            (false, 0) => return,
            _ => {}
        }
        *n = if down { *n + 1 } else { *n - 1 };
    }

    pub fn repeat(&mut self, code: &str) {
        if let Some(key) = keys::find(code).filter(|k| self.held.contains_key(k.code)) {
            self.backend.key(key, true);
        }
    }

    pub fn release_all(&mut self) {
        for code in std::mem::take(&mut self.held).into_keys() {
            if let Some(key) = keys::find(code) {
                self.backend.key(key, false);
            }
        }
        for (button, n) in std::mem::take(&mut self.clicks) {
            if n > 0 {
                self.backend.button(button, false);
            }
        }
    }
}

impl Drop for Keyboard {
    fn drop(&mut self) {
        self.release_all();
    }
}

#[cfg(test)]
pub mod fake {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Default)]
    pub struct Log(pub Arc<Mutex<Vec<String>>>);

    impl Log {
        pub fn take(&self) -> Vec<String> {
            std::mem::take(&mut self.0.lock().unwrap())
        }
    }

    impl Backend for Log {
        fn key(&mut self, key: &Key, down: bool) {
            self.0.lock().unwrap().push(format!("{}{}", if down { "+" } else { "-" }, key.code));
        }
        fn text(&mut self, text: &str) {
            self.0.lock().unwrap().push(format!("text {text}"));
        }
        fn scroll(&mut self, x: i32, y: i32) {
            self.0.lock().unwrap().push(format!("scroll {x} {y}"));
        }
        fn move_mouse(&mut self, x: i32, y: i32) {
            self.0.lock().unwrap().push(format!("move {x} {y}"));
        }
        fn button(&mut self, button: MouseButton, down: bool) {
            self.0.lock().unwrap().push(format!("{}{button:?}", if down { "+" } else { "-" }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn codes(c: &[&str]) -> Vec<String> {
        c.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn shared_modifier_stays_down_until_the_last_release() {
        let log = fake::Log::default();
        let mut k = Keyboard::new(Box::new(log.clone()));
        k.down(&codes(&["ShiftLeft", "Tab"]));
        k.down(&codes(&["ShiftLeft", "KeyA"]));
        k.up(&codes(&["ShiftLeft", "Tab"]));
        assert_eq!(log.take(), ["+ShiftLeft", "+Tab", "+KeyA", "-Tab"]);
        k.up(&codes(&["ShiftLeft", "KeyA"]));
        k.up(&codes(&["KeyA"]));
        assert_eq!(log.take(), ["-KeyA", "-ShiftLeft"]);
    }

    #[test]
    fn mouse_button_held_twice_goes_down_once() {
        let log = fake::Log::default();
        let mut k = Keyboard::new(Box::new(log.clone()));
        k.click(MouseButton::Left, true);
        k.click(MouseButton::Left, true);
        k.click(MouseButton::Left, false);
        assert_eq!(log.take(), ["+Left"]);
        k.click(MouseButton::Left, false);
        k.click(MouseButton::Left, false);
        assert_eq!(log.take(), ["-Left"]);
        k.click(MouseButton::Right, true);
        drop(k);
        assert_eq!(log.take(), ["+Right", "-Right"]);
    }

    #[test]
    fn dropping_releases_held_keys() {
        let log = fake::Log::default();
        let mut k = Keyboard::new(Box::new(log.clone()));
        k.down(&codes(&["AltRight", "Unknown"]));
        drop(k);
        assert_eq!(log.take(), ["+AltRight", "-AltRight"]);
    }
}
