//! UI Automation.
use super::{choose, kind, Kind, Outcome};

/// Answers the card in the window in front, provided that it belongs to `app`.
pub fn answer(app: &str, allow: bool) -> Outcome {
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    let (window, mut pid) = (unsafe { GetForegroundWindow() }, 0);
    unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
    if crate::foreground::process_name(pid).as_deref() != Some(app) {
        return Outcome::NotInFront;
    }
    answer_in(window.0 as isize, allow)
}

/// Chromium builds its accessibility tree when it is first asked. Asking as soon as the program comes to the front means
/// that a later press finds the card at once.
pub fn prepare() {
    let window = unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() };
    let _ = buttons_in(window.0 as isize);
}

/// The answer buttons that can be seen and used in a window.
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
fn answer_in(window: isize, allow: bool) -> Outcome {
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
