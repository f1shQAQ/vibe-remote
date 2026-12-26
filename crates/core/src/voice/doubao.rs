//! Finds the Doubao toolbar, presses its microphone button and checks that Doubao really records.
//!
//! The toolbar window always exists. Doubao only hides it while another input method is active or no text field has the
//! focus, and its button works even then: Doubao takes over from the other input method, records, and gives it back.
//! Verified with Doubao input method 1.1.3.7 and 1.2.0.15.
use super::VoiceEvent;
use crate::foreground::process_name;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows::core::{w, Interface, BOOL};
use windows::Win32::Foundation::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const CLASS: &str = "OimeDirectUIWindow";
const PROCESS: &str = "imeservice";
/// Toolbar size and the middle of the microphone button, from Doubao's own layout.
const SIZE: (f64, f64) = (178.0, 45.0);
const BUTTON: (f64, f64) = (51.0, 20.0);

#[derive(Clone, Copy, Debug)]
pub struct Toolbar {
    hwnd: HWND,
    pid: u32,
    width: i32,
    height: i32,
}

/// Other windows of Doubao use the same class, so the shape tells the toolbar apart.
fn looks_like_toolbar(width: i32, height: i32) -> bool {
    height > 0 && (width as f64 / height as f64 - SIZE.0 / SIZE.1).abs() < 0.15
}

fn button_at(width: i32, height: i32) -> (i32, i32) {
    ((width as f64 * BUTTON.0 / SIZE.0) as i32, (height as f64 * BUTTON.1 / SIZE.1) as i32)
}

pub fn toolbar() -> Option<Toolbar> {
    unsafe extern "system" fn visit(hwnd: HWND, found: LPARAM) -> BOOL {
        let mut class = [0u16; 64];
        let n = GetClassNameW(hwnd, &mut class) as usize;
        if String::from_utf16_lossy(&class[..n]) != CLASS {
            return true.into();
        }
        let (mut r, mut pid) = (RECT::default(), 0);
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let _ = GetWindowRect(hwnd, &mut r);
        let (width, height) = (r.right - r.left, r.bottom - r.top);
        if !looks_like_toolbar(width, height) || process_name(pid).as_deref() != Some(PROCESS) {
            return true.into();
        }
        *(found.0 as *mut Option<Toolbar>) = Some(Toolbar { hwnd, pid, width, height });
        false.into()
    }
    let mut found: Option<Toolbar> = None;
    // Stopping early makes EnumWindows report an error.
    let _ = unsafe { EnumWindows(Some(visit), LPARAM(&mut found as *mut _ as isize)) };
    found
}

/// Reads Windows' list of recording programs. Never opens the microphone itself.
fn is_recording(pid: u32) -> bool {
    unsafe fn check(pid: u32) -> windows::core::Result<bool> {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let list = devices.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)?;
        for d in 0..list.GetCount()? {
            let manager: IAudioSessionManager2 = list.Item(d)?.Activate(CLSCTX_ALL, None)?;
            let sessions = manager.GetSessionEnumerator()?;
            for s in 0..sessions.GetCount()? {
                let session: IAudioSessionControl2 = sessions.GetSession(s)?.cast()?;
                if session.GetProcessId().unwrap_or(0) == pid && session.GetState()? == AudioSessionStateActive {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }
    unsafe { check(pid) }.unwrap_or(false)
}

fn wait(pid: u32, recording: bool, ms: u64) -> bool {
    let t = Instant::now();
    loop {
        if is_recording(pid) == recording {
            return true;
        }
        if t.elapsed() > Duration::from_millis(ms) {
            return false;
        }
        std::thread::sleep(Duration::from_millis(15));
    }
}

/// Doubao keeps this key while it stands in for another input method, from the switch until it has switched back.
fn standing_in() -> bool {
    let mut key = HKEY::default();
    unsafe {
        let open = RegOpenKeyExW(HKEY_CURRENT_USER, w!("Software\\DoubaoIme\\GlobalVoice"), None, KEY_READ, &mut key).is_ok();
        if open {
            let _ = RegCloseKey(key);
        }
        open
    }
}

fn click(bar: Toolbar) -> bool {
    let (x, y) = button_at(bar.width, bar.height);
    let at = LPARAM(((y << 16) | x) as isize);
    // All in one go. The real pointer is elsewhere, so Windows follows the move with a "mouse left" message, and
    // if that arrives between press and release the button forgets the press.
    let steps = [(WM_MOUSEMOVE, 0), (WM_LBUTTONDOWN, 1), (WM_LBUTTONUP, 0)];
    steps.into_iter().all(|(message, buttons)| unsafe { PostMessageW(Some(bar.hwnd), message, WPARAM(buttons), at) }.is_ok())
}

/// Call once in the helper process before anything else.
pub fn init() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
}

/// We pressed the button and have not yet seen the recording end.
static OURS: AtomicBool = AtomicBool::new(false);

pub fn start() -> VoiceEvent {
    let fail = |m: &str| VoiceEvent::Failed { message: m.into() };
    let Some(bar) = toolbar() else {
        return fail("没有找到豆包输入法，请确认它正在运行");
    };
    // The button is a toggle. If the user is already talking, pressing it would cut them off.
    if is_recording(bar.pid) {
        return if OURS.load(Relaxed) { VoiceEvent::Started } else { fail("豆包已经在录音") };
    }
    // After the last recording Doubao is still switching back for a moment and ignores the button.
    let t = Instant::now();
    while standing_in() && t.elapsed() < Duration::from_millis(1500) {
        std::thread::sleep(Duration::from_millis(15));
    }
    // A press can get lost. It is only repeated while Doubao is certainly not recording, and not about to: a second
    // press during the switch would cancel it.
    for (attempt, patience) in [900, 1500].into_iter().enumerate() {
        if (attempt == 0 || !standing_in()) && !click(bar) {
            return fail("点不到豆包的麦克风按钮");
        }
        OURS.store(true, Relaxed);
        if wait(bar.pid, true, patience) {
            return VoiceEvent::Started;
        }
    }
    fail("豆包没有开始录音。请检查麦克风；如果正在用别的输入法，还要在豆包设置里打开“全局唤起语音”")
}

/// Ends a recording we started, and only reports success once Doubao has really stopped.
pub fn stop() -> VoiceEvent {
    if !OURS.load(Relaxed) {
        return VoiceEvent::Stopped;
    }
    for _ in 0..5 {
        let Some(bar) = toolbar() else {
            std::thread::sleep(Duration::from_millis(300));
            continue;
        };
        if !is_recording(bar.pid) || (click(bar) && wait(bar.pid, false, 1200)) {
            OURS.store(false, Relaxed);
            return VoiceEvent::Stopped;
        }
    }
    VoiceEvent::Failed { message: "豆包可能还在录音，请点一下它工具栏上的麦克风".into() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shape_and_button_match_the_measured_toolbar() {
        assert!(looks_like_toolbar(312, 79) && looks_like_toolbar(178, 45));
        assert!(!looks_like_toolbar(403, 217) && !looks_like_toolbar(10, 0));
        assert!(!looks_like_toolbar(606, 89) && !looks_like_toolbar(232, 77), "other hidden windows of Doubao");
        assert_eq!(button_at(312, 79), (89, 35));
    }
}
