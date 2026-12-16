//! Voice typing needs a text field to type into. If none has the focus, the main one of the window in front gets it before
//! the recording starts. A field that already has the focus is never left: that is where the user wants to type.
//! This goes through the same accessibility interfaces as `cards`.
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[cfg(not(any(windows, target_os = "macos")))]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

#[cfg(not(any(windows, target_os = "macos")))]
use self::linux::Front;
#[cfg(target_os = "macos")]
use self::macos::Front;
#[cfg(windows)]
use self::windows::Front;

/// Time for looking around. The user is already talking, so it has to be short.
const BUDGET: Duration = Duration::from_millis(700);
/// The recording starts after this time at the latest, with or without a text field.
pub const MAX_WAIT_MS: u64 = 1000;
/// A browser engine builds its accessibility tree only once it is asked to, and has nothing to show until then.
const WAKING: Duration = Duration::from_millis(2500);
const RETRY: Duration = Duration::from_millis(80);
/// Lets the program notice its new focus before the input method starts.
const SETTLE: Duration = Duration::from_millis(40);

/// Left, top, width, height.
type Rect = [f64; 4];

enum Look<F> {
    /// The focus is in something that takes text.
    Typing,
    Fields { window: Rect, fields: Vec<(Rect, F)> },
}

/// The window in front.
trait Screen {
    type Field;
    fn look(&self, until: Instant) -> Look<Self::Field>;
    fn focus(&self, field: &Self::Field) -> bool;
}

/// Asks the program in front to get its accessibility tree ready, so that a later press finds the field at once.
pub fn prepare() {
    if let Some(front) = Front::open() {
        waking(front.pid());
        front.wake();
    }
}

/// Makes sure that the focus is in a text field, if there is one. `wanted` turns false when the button was released or the
/// recording has started without waiting any longer; the focus must not move after that.
pub fn focus_input(wanted: &AtomicBool) {
    if let Some(front) = Front::open() {
        let waking = waking(front.pid());
        select(&front, wanted, waking);
    }
}

/// Whether this program has only just been asked for its tree.
fn waking(pid: u32) -> bool {
    static LAST: Mutex<Option<(u32, Instant)>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap();
    match *last {
        Some((p, since)) if p == pid => since.elapsed() < WAKING,
        _ => {
            *last = Some((pid, Instant::now()));
            true
        }
    }
}

fn select<S: Screen>(screen: &S, wanted: &AtomicBool, waking: bool) {
    let until = Instant::now() + BUDGET;
    loop {
        let Look::Fields { window, fields } = screen.look(until) else { return };
        if !wanted.load(Relaxed) {
            return;
        }
        let places: Vec<Rect> = fields.iter().map(|(r, _)| *r).collect();
        if let Some(i) = choose(window, &places) {
            if screen.focus(&fields[i].1) {
                std::thread::sleep(SETTLE);
            }
            return;
        }
        if !waking || Instant::now() + RETRY >= until {
            return;
        }
        std::thread::sleep(RETRY);
    }
}

/// Picks the main text field: agents have theirs at the bottom, a document fills the window. Address bars and search
/// boxes are at the top, and the hidden helper fields of code editors are tiny.
fn choose(window: Rect, fields: &[Rect]) -> Option<usize> {
    let [wx, wy, ww, wh] = window;
    let mut best: Option<(i64, f64, usize)> = None;
    for (i, [x, y, w, h]) in fields.iter().copied().enumerate() {
        // Only the visible part counts: a long document reaches far out of its window.
        let (left, right) = (x.max(wx), (x + w).min(wx + ww));
        let (top, bottom) = (y.max(wy), (y + h).min(wy + wh));
        if right - left < ww * 0.1 || bottom - top < 8.0 || (top + bottom) / 2.0 < wy + wh * 0.2 {
            continue;
        }
        // Fields side by side rarely end on exactly the same line. Then the wider one wins.
        let (row, width) = ((bottom / 24.0).round() as i64, right - left);
        if best.is_none_or(|(r, w, _)| row > r || (row == r && width > w)) {
            best = Some((row, width, i));
        }
    }
    best.map(|(.., i)| i)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    const WINDOW: Rect = [100.0, 50.0, 1200.0, 800.0];
    const CHAT: Rect = [400.0, 760.0, 800.0, 60.0];
    const ADDRESS: Rect = [300.0, 60.0, 700.0, 30.0];

    #[test]
    fn the_chat_box_wins_over_search_and_address_bars() {
        assert_eq!(choose(WINDOW, &[ADDRESS, CHAT, [110.0, 120.0, 200.0, 30.0]]), Some(1));
        assert_eq!(choose(WINDOW, &[ADDRESS]), None);
        assert_eq!(choose(WINDOW, &[]), None);
    }

    #[test]
    fn a_new_chat_in_the_middle_and_a_long_document_count() {
        assert_eq!(choose(WINDOW, &[[400.0, 400.0, 700.0, 100.0]]), Some(0));
        assert_eq!(choose(WINDOW, &[[200.0, -3000.0, 900.0, 9000.0]]), Some(0));
    }

    #[test]
    fn hidden_and_scrolled_out_fields_do_not_count() {
        assert_eq!(choose(WINDOW, &[[500.0, 700.0, 1.0, 20.0], [400.0, 2000.0, 800.0, 60.0], [400.0, 700.0, 0.0, 0.0]]), None);
    }

    #[test]
    fn the_wider_of_two_neighbours_wins() {
        assert_eq!(choose(WINDOW, &[[110.0, 762.0, 250.0, 60.0], CHAT]), Some(1));
    }

    /// Shows nothing until it was looked at `empty` times.
    struct Fake {
        typing: bool,
        empty: Cell<u32>,
        focused: RefCell<Vec<&'static str>>,
    }

    impl Screen for Fake {
        type Field = &'static str;
        fn look(&self, _: Instant) -> Look<&'static str> {
            if self.typing {
                return Look::Typing;
            }
            let left = self.empty.get();
            self.empty.set(left.saturating_sub(1));
            let fields = if left > 0 { vec![] } else { vec![(ADDRESS, "address"), (CHAT, "chat")] };
            Look::Fields { window: WINDOW, fields }
        }
        fn focus(&self, field: &&'static str) -> bool {
            self.focused.borrow_mut().push(field);
            true
        }
    }

    fn focused(typing: bool, empty: u32, wanted: bool, waking: bool) -> Vec<&'static str> {
        let fake = Fake { typing, empty: Cell::new(empty), focused: Default::default() };
        select(&fake, &AtomicBool::new(wanted), waking);
        fake.focused.into_inner()
    }

    #[test]
    fn moves_the_focus_only_when_needed_and_wanted() {
        assert_eq!(focused(false, 0, true, false), ["chat"]);
        assert!(focused(true, 0, true, false).is_empty(), "already typing somewhere");
        assert!(focused(false, 0, false, false).is_empty(), "button released");
    }

    #[test]
    fn waits_for_a_tree_that_is_being_built() {
        assert_eq!(focused(false, 2, true, true), ["chat"]);
        assert!(focused(false, 2, true, false).is_empty());
    }
}
