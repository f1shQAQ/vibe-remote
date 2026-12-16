//! Grok Bot has no approval interface. Its approval cards have ordinary buttons, though, and the system's accessibility
//! interface can press them. Each system has its own: UI Automation, AXUIElement and AT-SPI. This only happens while Grok Bot is in front, so the card is on screen when the pad
//! button is pressed. Verified against the labels of Grok Bot 1.11.3 in English and Chinese.

#[cfg(not(any(windows, target_os = "macos")))]
pub(crate) mod linux;
#[cfg(target_os = "macos")]
pub(crate) mod macos;
#[cfg(windows)]
mod windows;

#[cfg(not(any(windows, target_os = "macos")))]
pub use self::linux::{answer, prepare};
#[cfg(target_os = "macos")]
pub use self::macos::{answer, prepare};
#[cfg(windows)]
pub use self::windows::{answer, prepare};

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
    /// The program is not in front after all, so the press was not for it.
    NotInFront,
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

/// Whether a press may be meant for a card. On Linux the program in front is not known here, and `answer` finds out.
pub fn may_be_in_front(app: &str) -> bool {
    app == GROK_BOT || (app.is_empty() && cfg!(not(any(windows, target_os = "macos"))))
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
    fn other_programs_are_left_alone() {
        assert!(may_be_in_front(GROK_BOT) && !may_be_in_front("chrome"));
        assert_eq!(may_be_in_front(""), cfg!(target_os = "linux"));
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
