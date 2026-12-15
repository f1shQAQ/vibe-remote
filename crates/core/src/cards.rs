//! Grok Bot has no approval interface. Its approval cards have ordinary buttons, though, and Windows' accessibility
//! interface can press them. This only happens while Grok Bot is in front, so the card is on screen when the pad
//! button is pressed. Verified against the labels of Grok Bot 1.11.3 in English and Chinese.

/// Lower-case program name, as in `foreground`.
pub const GROK_BOT: &str = "grok bot";

// Never "Always allow", and nothing that buys, sends or books: those cards use labels of their own.
const ALLOW: &[&str] = &["allow once", "allow", "允许一次", "允许"];
const DENY: &[&str] = &["deny", "deny once", "skip", "not now", "拒绝", "拒绝一次", "跳过", "暂不"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Allow,
    Deny,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Pressed,
    NoCard,
    /// More than one card is on screen, and guessing which one is meant would be wrong.
    Several,
    Failed,
}

pub fn kind(label: &str) -> Option<Kind> {
    let label = label.trim().to_lowercase();
    // "Deny once (Esc)" names its key.
    let label = label.strip_suffix("(esc)").unwrap_or(&label).trim();
    if ALLOW.contains(&label) {
        Some(Kind::Allow)
    } else if DENY.contains(&label) {
        Some(Kind::Deny)
    } else {
        None
    }
}

/// Picks the button to press. A card has exactly one of each kind; anything else is not clearly one card.
pub fn choose(kinds: &[Kind], allow: bool) -> Result<usize, Outcome> {
    let count = |k| kinds.iter().filter(|x| **x == k).count();
    match (count(Kind::Allow), count(Kind::Deny)) {
        (1, 1) => Ok(kinds.iter().position(|k| (*k == Kind::Allow) == allow).unwrap()),
        (0, _) | (_, 0) => Err(Outcome::NoCard),
        _ => Err(Outcome::Several),
    }
}

/// Answers the card in the window in front, provided that it belongs to `app`.
#[cfg(windows)]
pub fn answer(app: &str, allow: bool) -> Outcome {
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    let (window, mut pid) = (unsafe { GetForegroundWindow() }, 0);
    unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
    if crate::foreground::process_name(pid).as_deref() != Some(app) {
        return Outcome::NoCard;
    }
    answer_in(window.0 as isize, allow)
}

/// Chromium builds its accessibility tree when it is first asked. Asking as soon as the program comes to the front means
/// that a later press finds the card at once.
#[cfg(windows)]
pub fn prepare() {
    let window = unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() };
    let _ = buttons_in(window.0 as isize);
}

/// The answer buttons that can be seen and used in a window.
#[cfg(windows)]
fn buttons_in(window: isize) -> windows::core::Result<Vec<(Kind, windows::Win32::UI::Accessibility::IUIAutomationElement)>> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
    use windows::Win32::UI::Accessibility::*;
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let automation: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
        let root = automation.ElementFromHandle(HWND(window as *mut _))?;
        let is_button = automation.CreatePropertyCondition(UIA_ControlTypePropertyId, &UIA_ButtonControlTypeId.0.into())?;
        let all = root.FindAll(TreeScope_Descendants, &is_button)?;
        let mut found = vec![];
        for i in 0..all.Length()? {
            let b = all.GetElement(i)?;
            let Some(k) = kind(&b.CurrentName()?.to_string()) else { continue };
            if b.CurrentIsEnabled()?.as_bool() && !b.CurrentIsOffscreen()?.as_bool() {
                found.push((k, b));
            }
        }
        Ok(found)
    }
}

/// Answers the card in one window, given by its handle. Looks only once: a card that appears a moment after the press
/// has not been read yet, and must not be answered by it.
#[cfg(windows)]
pub fn answer_in(window: isize, allow: bool) -> Outcome {
    use windows::Win32::UI::Accessibility::{IUIAutomationInvokePattern, UIA_InvokePatternId};
    let Ok(buttons) = buttons_in(window) else { return Outcome::Failed };
    let kinds: Vec<Kind> = buttons.iter().map(|(k, _)| *k).collect();
    match choose(&kinds, allow) {
        Err(outcome) => outcome,
        Ok(i) => {
            let press =
                unsafe { buttons[i].1.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId).and_then(|b| b.Invoke()) };
            if press.is_ok() {
                Outcome::Pressed
            } else {
                Outcome::Failed
            }
        }
    }
}

#[cfg(not(windows))]
pub fn prepare() {}

#[cfg(not(windows))]
pub fn answer(_: &str, _: bool) -> Outcome {
    Outcome::Failed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_the_one_time_buttons_only() {
        for l in ["Allow once", "Allow", "允许一次", " 允许 "] {
            assert_eq!(kind(l), Some(Kind::Allow), "{l}");
        }
        for l in ["Deny", "Deny once (Esc)", "Skip", "Not now", "拒绝一次 (Esc)", "暂不"] {
            assert_eq!(kind(l), Some(Kind::Deny), "{l}");
        }
        for l in [
            "Always allow",
            "始终允许",
            "Always allow next time",
            "Never",
            "从不",
            "Allow all",
            "Allow one purchase",
            "Send",
            "Allowed once",
            "",
        ] {
            assert_eq!(kind(l), None, "{l}");
        }
    }

    #[test]
    fn acts_only_on_a_single_card() {
        use Kind::*;
        assert_eq!(choose(&[Allow, Deny], true), Ok(0));
        assert_eq!(choose(&[Allow, Deny], false), Ok(1));
        assert_eq!(choose(&[], true), Err(Outcome::NoCard));
        assert_eq!(choose(&[Deny], false), Err(Outcome::NoCard));
        assert_eq!(choose(&[Allow, Deny, Allow, Deny], true), Err(Outcome::Several));
    }
}
