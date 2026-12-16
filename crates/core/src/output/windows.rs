use super::Backend;
use crate::config::MouseButton;
use crate::keys::Key;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SWAPBUTTON};

pub struct Windows;

fn send(inputs: &[INPUT]) {
    unsafe { SendInput(inputs, std::mem::size_of::<INPUT>() as i32) };
}

fn keyboard(scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wScan: scan, dwFlags: flags, ..Default::default() } } }
}

fn mouse(dx: i32, dy: i32, data: i32, flags: MOUSE_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 { mi: MOUSEINPUT { dx, dy, mouseData: data as u32, dwFlags: flags, ..Default::default() } },
    }
}

impl Backend for Windows {
    fn key(&mut self, key: &Key, down: bool) {
        let mut flags = KEYEVENTF_SCANCODE;
        if key.extended {
            flags |= KEYEVENTF_EXTENDEDKEY;
        }
        if !down {
            flags |= KEYEVENTF_KEYUP;
        }
        send(&[keyboard(key.scan, flags)]);
    }

    fn text(&mut self, text: &str) {
        let inputs: Vec<INPUT> = text
            .replace("\r\n", "\n")
            .encode_utf16()
            .flat_map(|u| {
                // A line break as a real Enter; most programs ignore it as a character.
                let (scan, flags) = if u == 10 { (0x1C, KEYEVENTF_SCANCODE) } else { (u, KEYEVENTF_UNICODE) };
                [keyboard(scan, flags), keyboard(scan, flags | KEYEVENTF_KEYUP)]
            })
            .collect();
        for chunk in inputs.chunks(64) {
            send(chunk);
        }
    }

    fn scroll(&mut self, x: i32, y: i32) {
        if y != 0 {
            send(&[mouse(0, 0, y, MOUSEEVENTF_WHEEL)]);
        }
        if x != 0 {
            send(&[mouse(0, 0, x, MOUSEEVENTF_HWHEEL)]);
        }
    }

    fn move_mouse(&mut self, x: i32, y: i32) {
        send(&[mouse(x, y, 0, MOUSEEVENTF_MOVE)]);
    }

    fn button(&mut self, button: MouseButton, down: bool) {
        // Injected buttons are physical ones, so a left-handed setup would swap them.
        let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
        let button = match button {
            MouseButton::Left if swapped => MouseButton::Right,
            MouseButton::Right if swapped => MouseButton::Left,
            b => b,
        };
        let flags = match (button, down) {
            (MouseButton::Left, true) => MOUSEEVENTF_LEFTDOWN,
            (MouseButton::Left, false) => MOUSEEVENTF_LEFTUP,
            (MouseButton::Right, true) => MOUSEEVENTF_RIGHTDOWN,
            (MouseButton::Right, false) => MOUSEEVENTF_RIGHTUP,
            (MouseButton::Middle, true) => MOUSEEVENTF_MIDDLEDOWN,
            (MouseButton::Middle, false) => MOUSEEVENTF_MIDDLEUP,
        };
        send(&[mouse(0, 0, 0, flags)]);
    }
}
