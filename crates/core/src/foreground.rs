//! Which program is in front.

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Foreground {
    /// Lower-case program name without `.exe`.
    pub app: String,
    pub pid: u32,
}

#[cfg(windows)]
pub fn current() -> Foreground {
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId, IsWindowVisible};
    let mut pid = 0;
    unsafe {
        let window = GetForegroundWindow();
        // Right after a window hides it can still count as the foreground window.
        if IsWindowVisible(window).as_bool() {
            GetWindowThreadProcessId(window, Some(&mut pid));
        }
    }
    Foreground { app: process_name(pid).unwrap_or_default(), pid }
}

#[cfg(windows)]
pub fn process_name(pid: u32) -> Option<String> {
    use windows::core::PWSTR;
    use windows::Win32::{Foundation::CloseHandle, System::Threading::*};
    if pid == 0 {
        return None;
    }
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(process);
        ok.ok()?;
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        Some(crate::config::normalize_app(path.rsplit('\\').next()?))
    }
}

#[cfg(target_os = "macos")]
pub fn current() -> Foreground {
    let Some(app) = objc2_app_kit::NSWorkspace::sharedWorkspace().frontmostApplication() else { return Foreground::default() };
    let name = app.localizedName().map(|n| n.to_string()).unwrap_or_default();
    Foreground { app: crate::config::normalize_app(&name), pid: app.processIdentifier() as u32 }
}

/// Not available: Wayland does not tell programs which window is in front.
#[cfg(not(any(windows, target_os = "macos")))]
pub fn current() -> Foreground {
    Foreground::default()
}
