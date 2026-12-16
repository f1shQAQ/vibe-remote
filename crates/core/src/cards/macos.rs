//! The Accessibility API. It needs the same permission that sending keys needs.
use super::{choose, kind, Kind, Outcome, GROK_BOT};
use objc2_core_foundation::{CFBoolean, CFRetained, CFString, CFType};
use std::collections::VecDeque;
use std::ffi::c_void;
use std::ptr::NonNull;
use std::time::{Duration, Instant};

pub(crate) type Element = CFRetained<CFType>;

const MAX_TIME: Duration = Duration::from_secs(3);
const SUCCESS: i32 = 0;
const POINT: u32 = 1;
const SIZE: u32 = 2;

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXUIElementCreateApplication(pid: i32) -> *mut CFType;
    fn AXUIElementSetMessagingTimeout(element: &CFType, seconds: f32) -> i32;
    fn AXUIElementCopyAttributeValue(element: &CFType, name: &CFString, value: *mut *mut CFType) -> i32;
    fn AXUIElementSetAttributeValue(element: &CFType, name: &CFString, value: &CFType) -> i32;
    fn AXUIElementIsAttributeSettable(element: &CFType, name: &CFString, settable: *mut u8) -> i32;
    fn AXUIElementPerformAction(element: &CFType, name: &CFString) -> i32;
    fn AXUIElementGetTypeID() -> usize;
    fn AXValueGetTypeID() -> usize;
    fn AXValueGetValue(value: &CFType, kind: u32, out: *mut c_void) -> u8;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFGetTypeID(value: &CFType) -> usize;
    fn CFArrayGetTypeID() -> usize;
    fn CFArrayGetCount(array: &CFType) -> isize;
    fn CFArrayGetValueAtIndex(array: &CFType, index: isize) -> *mut CFType;
}

pub(crate) fn attribute(element: &CFType, name: &str) -> Option<Element> {
    let mut value = std::ptr::null_mut();
    let result = unsafe { AXUIElementCopyAttributeValue(element, &CFString::from_str(name), &mut value) };
    let value = NonNull::new(value)?;
    // "Copy" hands over a reference.
    let value = unsafe { CFRetained::from_raw(value) };
    (result == SUCCESS).then_some(value)
}

pub(crate) fn text(element: &CFType, name: &str) -> String {
    attribute(element, name).and_then(|v| v.downcast_ref::<CFString>().map(|s| s.to_string())).unwrap_or_default()
}

pub(crate) fn children(element: &CFType) -> Vec<Element> {
    let Some(list) = attribute(element, "AXChildren") else { return vec![] };
    unsafe {
        if CFGetTypeID(&list) != CFArrayGetTypeID() {
            return vec![];
        }
        let items = (0..CFArrayGetCount(&list)).filter_map(|i| NonNull::new(CFArrayGetValueAtIndex(&list, i)));
        // The array owns its items, so each one is retained.
        items.map(|p| CFRetained::retain(p)).filter(|e| CFGetTypeID(e) == AXUIElementGetTypeID()).collect()
    }
}

fn pair(element: &CFType, name: &str, kind: u32) -> Option<[f64; 2]> {
    let value = attribute(element, name)?;
    // CGPoint and CGSize are both two doubles.
    let mut out = [0f64; 2];
    let ok = unsafe { CFGetTypeID(&value) == AXValueGetTypeID() && AXValueGetValue(&value, kind, out.as_mut_ptr().cast()) != 0 };
    ok.then_some(out)
}

/// Position and size.
pub(crate) fn frame(element: &CFType) -> Option<[f64; 4]> {
    let ([x, y], [w, h]) = (pair(element, "AXPosition", POINT)?, pair(element, "AXSize", SIZE)?);
    Some([x, y, w, h])
}

/// A button scrolled out of sight still has a place, only not one inside the window.
fn inside(window: [f64; 4], [x, y, w, h]: [f64; 4]) -> bool {
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    w > 1.0 && h > 1.0 && cx >= window[0] && cx <= window[0] + window[2] && cy >= window[1] && cy <= window[1] + window[3]
}

/// Grok Bot itself, if it is in front.
fn grok_bot() -> Option<Element> {
    let front = crate::foreground::current();
    (front.app == GROK_BOT).then(|| application(front.pid)).flatten()
}

pub(crate) fn application(pid: u32) -> Option<Element> {
    unsafe {
        let app = CFRetained::from_raw(NonNull::new(AXUIElementCreateApplication(pid as i32))?);
        AXUIElementSetMessagingTimeout(&app, 1.0);
        Some(app)
    }
}

pub(crate) fn set_true(element: &CFType, name: &str) -> bool {
    unsafe { AXUIElementSetAttributeValue(element, &CFString::from_str(name), CFBoolean::new(true).as_ref()) == SUCCESS }
}

pub(crate) fn settable(element: &CFType, name: &str) -> bool {
    let mut yes = 0;
    unsafe { AXUIElementIsAttributeSettable(element, &CFString::from_str(name), &mut yes) == SUCCESS && yes != 0 }
}

/// Electron only builds its accessibility tree when an assistive program asks for it this way.
pub(crate) fn wake(app: &CFType) {
    set_true(app, "AXManualAccessibility");
}

/// Building the tree takes a moment, so it is asked for as soon as Grok Bot comes to the front.
pub fn prepare() {
    if let Some(app) = grok_bot() {
        wake(&app);
    }
}

/// The answer buttons that can be seen and used. `None` if not everything could be looked at: a second card may be hiding
/// in the rest.
fn buttons(app: &CFType) -> Option<Vec<(Kind, Element)>> {
    let window = attribute(app, "AXFocusedWindow").or_else(|| attribute(app, "AXMainWindow"))?;
    let area = frame(&window)?;
    let (start, mut found) = (Instant::now(), vec![]);
    let mut queue = VecDeque::from([window]);
    while let Some(e) = queue.pop_front() {
        if start.elapsed() > MAX_TIME {
            return None;
        }
        if text(&e, "AXRole") != "AXButton" {
            queue.extend(children(&e));
            continue;
        }
        let title = text(&e, "AXTitle");
        let label = if title.trim().is_empty() { text(&e, "AXDescription") } else { title };
        let Some(k) = kind(&label) else { continue };
        let enabled = attribute(&e, "AXEnabled").is_some_and(|v| v.downcast_ref::<CFBoolean>().is_some_and(|b| b.as_bool()));
        if enabled && frame(&e).is_some_and(|f| inside(area, f)) {
            found.push((k, e));
        }
    }
    Some(found)
}

/// Answers the card in the window in front. Looks only once: a card that appears a moment after the press has not been
/// read yet, and must not be answered by it.
pub fn answer(_: &str, allow: bool) -> Outcome {
    let Some(app) = grok_bot() else { return Outcome::NotInFront };
    wake(&app);
    let Some(buttons) = buttons(&app) else { return Outcome::Failed };
    let kinds: Vec<Kind> = buttons.iter().map(|(k, _)| *k).collect();
    match choose(&kinds, allow) {
        Err(outcome) => outcome,
        Ok(i) => match unsafe { AXUIElementPerformAction(&buttons[i].1, &CFString::from_str("AXPress")) } {
            SUCCESS => Outcome::Pressed,
            _ => Outcome::Failed,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_buttons_inside_the_window_count() {
        let window = [100.0, 100.0, 800.0, 600.0];
        assert!(inside(window, [200.0, 200.0, 80.0, 30.0]));
        assert!(!inside(window, [200.0, 20.0, 80.0, 30.0]), "scrolled out at the top");
        assert!(!inside(window, [200.0, 900.0, 80.0, 30.0]), "scrolled out at the bottom");
        assert!(!inside(window, [200.0, 200.0, 0.0, 0.0]), "hidden");
    }
}
