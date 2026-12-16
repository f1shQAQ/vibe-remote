//! UI Automation.
use super::{Look, Rect, Screen};
use std::time::Instant;
use windows::core::Result;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId};

pub struct Front {
    automation: IUIAutomation,
    window: HWND,
    pid: u32,
}

impl Front {
    pub fn open() -> Option<Self> {
        unsafe {
            let (window, mut pid) = (GetForegroundWindow(), 0);
            GetWindowThreadProcessId(window, Some(&mut pid));
            if pid == 0 || pid == std::process::id() {
                return None;
            }
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let automation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
            Some(Self { automation, window, pid })
        }
    }

    pub fn pid(&self) -> u32 {
        self.pid
    }

    /// Chromium builds its tree when it is first asked for something in it.
    pub fn wake(&self) {
        let _ = self.fields();
    }

    /// Visible text fields that can take the focus.
    fn fields(&self) -> Result<Vec<(Rect, IUIAutomationElement)>> {
        let a = &self.automation;
        unsafe {
            let of_type = |t: UIA_CONTROLTYPE_ID| a.CreatePropertyCondition(UIA_ControlTypePropertyId, &t.0.into());
            let has_value = a.CreatePropertyCondition(UIA_IsValuePatternAvailablePropertyId, &true.into())?;
            // An editable part of a web page can be a mere group.
            let group = a.CreateAndCondition(&of_type(UIA_GroupControlTypeId)?, &has_value)?;
            let text = a.CreateOrCondition(&of_type(UIA_EditControlTypeId)?, &of_type(UIA_DocumentControlTypeId)?)?;
            let all = a.ElementFromHandle(self.window)?.FindAll(TreeScope_Descendants, &a.CreateOrCondition(&text, &group)?)?;
            let mut found = vec![];
            for i in 0..all.Length()? {
                let e = all.GetElement(i)?;
                // An element can vanish while it is looked at. That must not hide the others.
                if usable(&e).unwrap_or(false) && takes_text(&e) {
                    found.extend(e.CurrentBoundingRectangle().map(|r| (rect(r), e)));
                }
            }
            Ok(found)
        }
    }
}

fn rect(r: RECT) -> Rect {
    [r.left as f64, r.top as f64, (r.right - r.left) as f64, (r.bottom - r.top) as f64]
}

unsafe fn usable(e: &IUIAutomationElement) -> Result<bool> {
    Ok(e.CurrentIsEnabled()?.as_bool()
        && e.CurrentIsKeyboardFocusable()?.as_bool()
        && !e.CurrentIsOffscreen()?.as_bool()
        && !e.CurrentIsPassword()?.as_bool())
}

unsafe fn takes_text(e: &IUIAutomationElement) -> bool {
    let Ok(kind) = e.CurrentControlType() else { return false };
    let value = e.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId);
    let read_only = value.and_then(|v| v.CurrentIsReadOnly()).ok().map(|r| r.as_bool());
    if kind == UIA_DocumentControlTypeId {
        // In Word this is the text. In a browser engine it is the page, which has the focus when nothing on it has.
        let framework = e.CurrentFrameworkId().map(|f| f.to_string()).unwrap_or_default();
        return read_only != Some(true) && framework != "Chrome" && framework != "Gecko";
    }
    if kind == UIA_EditControlTypeId {
        return read_only != Some(true);
    }
    [UIA_GroupControlTypeId, UIA_ComboBoxControlTypeId, UIA_CustomControlTypeId].contains(&kind) && read_only == Some(false)
}

impl Screen for Front {
    type Field = IUIAutomationElement;

    fn look(&self, _: Instant) -> Look<IUIAutomationElement> {
        let mut area = RECT::default();
        unsafe {
            if let Ok(e) = self.automation.GetFocusedElement() {
                // Windows Terminal calls its screen a text.
                if takes_text(&e) || e.CurrentControlType().is_ok_and(|t| t == UIA_TextControlTypeId) {
                    return Look::Typing;
                }
            }
            let _ = GetWindowRect(self.window, &mut area);
        }
        Look::Fields { window: rect(area), fields: self.fields().unwrap_or_default() }
    }

    fn focus(&self, field: &IUIAutomationElement) -> bool {
        // The user may have switched to another window in the meantime.
        unsafe { GetForegroundWindow() == self.window && field.SetFocus().is_ok() }
    }
}
