//! Physical keys, named like `KeyboardEvent.code`, so recording in the UI and sending agree on every layout.

#[derive(Debug, Clone, Copy)]
pub struct Key {
    pub code: &'static str,
    /// Windows set 1 scan code, and whether it carries the E0 prefix.
    pub scan: u16,
    pub extended: bool,
    pub mac: u16,
    pub evdev: u16,
}

pub fn find(code: &str) -> Option<&'static Key> {
    KEYS.iter().find(|k| k.code == code)
}

/// Keys a real keyboard repeats usefully while held. Injected keys do not repeat by themselves.
pub fn repeats(code: &str) -> bool {
    matches!(code, "ArrowUp" | "ArrowDown" | "ArrowLeft" | "ArrowRight" | "Backspace" | "Delete" | "PageUp" | "PageDown" | "Space" | "Tab")
}

const fn k(code: &'static str, scan: u16, extended: bool, mac: u16, evdev: u16) -> Key {
    Key { code, scan, extended, mac, evdev }
}

#[rustfmt::skip]
pub static KEYS: &[Key] = &[
    k("KeyQ", 0x10, false, 12, 16),
    k("KeyW", 0x11, false, 13, 17),
    k("KeyE", 0x12, false, 14, 18),
    k("KeyR", 0x13, false, 15, 19),
    k("KeyT", 0x14, false, 17, 20),
    k("KeyY", 0x15, false, 16, 21),
    k("KeyU", 0x16, false, 32, 22),
    k("KeyI", 0x17, false, 34, 23),
    k("KeyO", 0x18, false, 31, 24),
    k("KeyP", 0x19, false, 35, 25),
    k("KeyA", 0x1E, false, 0, 30),
    k("KeyS", 0x1F, false, 1, 31),
    k("KeyD", 0x20, false, 2, 32),
    k("KeyF", 0x21, false, 3, 33),
    k("KeyG", 0x22, false, 5, 34),
    k("KeyH", 0x23, false, 4, 35),
    k("KeyJ", 0x24, false, 38, 36),
    k("KeyK", 0x25, false, 40, 37),
    k("KeyL", 0x26, false, 37, 38),
    k("KeyZ", 0x2C, false, 6, 44),
    k("KeyX", 0x2D, false, 7, 45),
    k("KeyC", 0x2E, false, 8, 46),
    k("KeyV", 0x2F, false, 9, 47),
    k("KeyB", 0x30, false, 11, 48),
    k("KeyN", 0x31, false, 45, 49),
    k("KeyM", 0x32, false, 46, 50),
    k("Digit1", 0x02, false, 18, 2),
    k("Digit2", 0x03, false, 19, 3),
    k("Digit3", 0x04, false, 20, 4),
    k("Digit4", 0x05, false, 21, 5),
    k("Digit5", 0x06, false, 23, 6),
    k("Digit6", 0x07, false, 22, 7),
    k("Digit7", 0x08, false, 26, 8),
    k("Digit8", 0x09, false, 28, 9),
    k("Digit9", 0x0A, false, 25, 10),
    k("Digit0", 0x0B, false, 29, 11),
    k("Escape", 0x01, false, 53, 1),
    k("Minus", 0x0C, false, 27, 12),
    k("Equal", 0x0D, false, 24, 13),
    k("Backspace", 0x0E, false, 51, 14),
    k("Tab", 0x0F, false, 48, 15),
    k("BracketLeft", 0x1A, false, 33, 26),
    k("BracketRight", 0x1B, false, 30, 27),
    k("Enter", 0x1C, false, 36, 28),
    k("ControlLeft", 0x1D, false, 59, 29),
    k("Semicolon", 0x27, false, 41, 39),
    k("Quote", 0x28, false, 39, 40),
    k("Backquote", 0x29, false, 50, 41),
    k("ShiftLeft", 0x2A, false, 56, 42),
    k("Backslash", 0x2B, false, 42, 43),
    k("Comma", 0x33, false, 43, 51),
    k("Period", 0x34, false, 47, 52),
    k("Slash", 0x35, false, 44, 53),
    k("ShiftRight", 0x36, false, 60, 54),
    k("AltLeft", 0x38, false, 58, 56),
    k("Space", 0x39, false, 49, 57),
    k("CapsLock", 0x3A, false, 57, 58),
    k("F1", 0x3B, false, 122, 59),
    k("F2", 0x3C, false, 120, 60),
    k("F3", 0x3D, false, 99, 61),
    k("F4", 0x3E, false, 118, 62),
    k("F5", 0x3F, false, 96, 63),
    k("F6", 0x40, false, 97, 64),
    k("F7", 0x41, false, 98, 65),
    k("F8", 0x42, false, 100, 66),
    k("F9", 0x43, false, 101, 67),
    k("F10", 0x44, false, 109, 68),
    k("F11", 0x57, false, 103, 87),
    k("F12", 0x58, false, 111, 88),
    k("F13", 0x64, false, 105, 183),
    k("F14", 0x65, false, 107, 184),
    k("F15", 0x66, false, 113, 185),
    k("F16", 0x67, false, 106, 186),
    k("F17", 0x68, false, 64, 187),
    k("F18", 0x69, false, 79, 188),
    k("F19", 0x6A, false, 80, 189),
    k("F20", 0x6B, false, 90, 190),
    k("ControlRight", 0x1D, true, 62, 97),
    k("AltRight", 0x38, true, 61, 100),
    k("Home", 0x47, true, 115, 102),
    k("ArrowUp", 0x48, true, 126, 103),
    k("PageUp", 0x49, true, 116, 104),
    k("ArrowLeft", 0x4B, true, 123, 105),
    k("ArrowRight", 0x4D, true, 124, 106),
    k("End", 0x4F, true, 119, 107),
    k("ArrowDown", 0x50, true, 125, 108),
    k("PageDown", 0x51, true, 121, 109),
    k("Insert", 0x52, true, 114, 110),
    k("Delete", 0x53, true, 117, 111),
    k("MetaLeft", 0x5B, true, 55, 125),
    k("MetaRight", 0x5C, true, 54, 126),
    k("AudioVolumeMute", 0x20, true, 74, 113),
    k("AudioVolumeDown", 0x2E, true, 73, 114),
    k("AudioVolumeUp", 0x30, true, 72, 115),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn left_and_right_alt_differ() {
        let (l, r) = (find("AltLeft").unwrap(), find("AltRight").unwrap());
        assert_eq!(l.scan, r.scan);
        assert!(!l.extended && r.extended && l.mac != r.mac && l.evdev != r.evdev);
        assert!(find("Nope").is_none());
    }

    #[test]
    fn no_two_keys_share_a_code() {
        for (i, a) in KEYS.iter().enumerate() {
            for b in &KEYS[i + 1..] {
                assert!(
                    a.code != b.code && (a.scan, a.extended) != (b.scan, b.extended) && a.mac != b.mac && a.evdev != b.evdev,
                    "{} {}",
                    a.code,
                    b.code
                );
            }
        }
    }
}
