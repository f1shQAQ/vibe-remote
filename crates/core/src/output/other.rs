use super::Backend;
use crate::config::MouseButton;
use crate::keys::Key;
use enigo::{Axis, Button, Coordinate, Direction, Keyboard, Mouse, Settings};

pub struct Enigo {
    enigo: enigo::Enigo,
    rest: (i32, i32),
}

impl Enigo {
    pub fn new() -> Result<Self, String> {
        // On macOS this also asks for the Accessibility permission.
        let enigo = enigo::Enigo::new(&Settings::default()).map_err(|e| format!("无法模拟键盘：{e}"))?;
        Ok(Self { enigo, rest: (0, 0) })
    }
}

impl Backend for Enigo {
    fn key(&mut self, key: &Key, down: bool) {
        // X11 key codes are evdev codes plus 8.
        let code = if cfg!(target_os = "macos") { key.mac } else { key.evdev + 8 };
        let _ = self.enigo.raw(code, if down { Direction::Press } else { Direction::Release });
    }

    fn text(&mut self, text: &str) {
        let _ = self.enigo.text(text);
    }

    fn scroll(&mut self, x: i32, y: i32) {
        // Whole lines only, so keep the remainder. Three lines make a notch.
        self.rest.0 += x;
        self.rest.1 += y;
        let (lx, ly) = (self.rest.0 / 40, self.rest.1 / 40);
        self.rest.0 -= lx * 40;
        self.rest.1 -= ly * 40;
        if lx != 0 {
            let _ = self.enigo.scroll(lx, Axis::Horizontal);
        }
        if ly != 0 {
            let _ = self.enigo.scroll(-ly, Axis::Vertical);
        }
    }

    fn move_mouse(&mut self, x: i32, y: i32) {
        let _ = self.enigo.move_mouse(x, y, Coordinate::Rel);
    }

    fn button(&mut self, button: MouseButton, down: bool) {
        let button = match button {
            MouseButton::Left => Button::Left,
            MouseButton::Right => Button::Right,
            MouseButton::Middle => Button::Middle,
        };
        let _ = self.enigo.button(button, if down { Direction::Press } else { Direction::Release });
    }
}
