//! AT-SPI, the accessibility interface of Linux desktops. It also says which window is active, on X11 and on Wayland.
use super::{choose, kind, Kind, Outcome};
use std::collections::VecDeque;
use std::time::{Duration, Instant};
use zbus::blocking::{connection::Builder, Connection};
use zbus::zvariant::{OwnedObjectPath, OwnedValue};

const ACCESSIBLE: &str = "org.a11y.atspi.Accessible";
const COMPONENT: &str = "org.a11y.atspi.Component";
const ROOT: &str = "/org/a11y/atspi/accessible/root";
const MAX_TIME: Duration = Duration::from_secs(3);
const CALL_TIME: Duration = Duration::from_secs(1);

const ROLE_PUSH_BUTTON: u32 = 43;
const STATE_ACTIVE: u32 = 1;
pub(crate) const STATE_ENABLED: u32 = 8;
pub(crate) const STATE_SENSITIVE: u32 = 24;
pub(crate) const STATE_SHOWING: u32 = 25;

/// The program's bus name and the object in it.
pub(crate) type Node = (String, OwnedObjectPath);

pub(crate) struct Tree(Connection);

impl Tree {
    pub(crate) fn open() -> zbus::Result<Self> {
        let session = Builder::session()?.method_timeout(CALL_TIME).build()?;
        let reply = session.call_method(Some("org.a11y.Bus"), "/org/a11y/bus", Some("org.a11y.Bus"), "GetAddress", &())?;
        let address: String = reply.body().deserialize()?;
        Ok(Self(Builder::address(address.as_str())?.method_timeout(CALL_TIME).build()?))
    }

    pub(crate) fn children(&self, (bus, path): &Node) -> zbus::Result<Vec<Node>> {
        self.0.call_method(Some(bus.as_str()), path.as_str(), Some(ACCESSIBLE), "GetChildren", &())?.body().deserialize()
    }

    pub(crate) fn role(&self, (bus, path): &Node) -> zbus::Result<u32> {
        self.0.call_method(Some(bus.as_str()), path.as_str(), Some(ACCESSIBLE), "GetRole", &())?.body().deserialize()
    }

    pub(crate) fn states(&self, (bus, path): &Node) -> zbus::Result<Vec<u32>> {
        self.0.call_method(Some(bus.as_str()), path.as_str(), Some(ACCESSIBLE), "GetState", &())?.body().deserialize()
    }

    fn name(&self, (bus, path): &Node) -> zbus::Result<String> {
        let args = (ACCESSIBLE, "Name");
        let reply = self.0.call_method(Some(bus.as_str()), path.as_str(), Some("org.freedesktop.DBus.Properties"), "Get", &args)?;
        let value: OwnedValue = reply.body().deserialize()?;
        Ok(String::try_from(value)?)
    }

    /// The active window, provided that it belongs to a program with a suitable name. One that does not answer is not in front.
    pub(crate) fn active_window(&self, suits: impl Fn(&str) -> bool) -> zbus::Result<Option<Node>> {
        let root = ("org.a11y.atspi.Registry".to_string(), OwnedObjectPath::try_from(ROOT)?);
        for program in self.children(&root)? {
            if !self.name(&program).is_ok_and(|n| suits(&n)) {
                continue;
            }
            let windows = self.children(&program).unwrap_or_default();
            if let Some(w) = windows.into_iter().find(|w| self.states(w).is_ok_and(|s| has(&s, STATE_ACTIVE))) {
                return Ok(Some(w));
            }
        }
        Ok(None)
    }

    /// The answer buttons that can be seen and used. Fails if not everything could be looked at in time: a second card
    /// may be hiding in the rest.
    fn buttons(&self, window: Node) -> zbus::Result<Vec<(Kind, Node)>> {
        let (start, mut found) = (Instant::now(), vec![]);
        let mut queue = VecDeque::from([window]);
        while let Some(node) = queue.pop_front() {
            if start.elapsed() > MAX_TIME {
                return Err(zbus::Error::Failure("too many elements".into()));
            }
            if self.role(&node)? != ROLE_PUSH_BUTTON {
                queue.extend(self.children(&node)?);
                continue;
            }
            let Some(k) = kind(&self.name(&node)?) else { continue };
            let states = self.states(&node)?;
            if [STATE_ENABLED, STATE_SENSITIVE, STATE_SHOWING].iter().all(|s| has(&states, *s)) {
                found.push((k, node));
            }
        }
        Ok(found)
    }

    /// Left, top, width and height within the window.
    pub(crate) fn place(&self, (bus, path): &Node) -> zbus::Result<[f64; 4]> {
        const IN_WINDOW: u32 = 1;
        let reply = self.0.call_method(Some(bus.as_str()), path.as_str(), Some(COMPONENT), "GetExtents", &IN_WINDOW)?;
        let (x, y, w, h): (i32, i32, i32, i32) = reply.body().deserialize()?;
        Ok([x, y, w, h].map(f64::from))
    }

    pub(crate) fn grab_focus(&self, (bus, path): &Node) -> zbus::Result<bool> {
        self.0.call_method(Some(bus.as_str()), path.as_str(), Some(COMPONENT), "GrabFocus", &())?.body().deserialize()
    }

    fn press(&self, (bus, path): &Node) -> zbus::Result<bool> {
        self.0.call_method(Some(bus.as_str()), path.as_str(), Some("org.a11y.atspi.Action"), "DoAction", &0i32)?.body().deserialize()
    }
}

/// States come as a bit set in two halves.
pub(crate) fn has(states: &[u32], state: u32) -> bool {
    states.get(state as usize / 32).is_some_and(|s| s & (1 << (state % 32)) != 0)
}

/// Packages may name the program "grok-bot".
pub(crate) fn same_program(name: &str, app: &str) -> bool {
    name.trim().to_lowercase().replace(['-', '_'], " ") == app
}

/// Nothing to do: asking for the buttons is all it takes, provided that the program offers them.
pub fn prepare() {}

/// Answers the card in the active window, provided that it belongs to `app`. Looks only once: a card that appears a moment
/// after the press has not been read yet, and must not be answered by it.
pub fn answer(app: &str, allow: bool) -> Outcome {
    // Without AT-SPI nothing is known about the program in front, and the press was most likely not meant for a card.
    let Ok(tree) = Tree::open() else { return Outcome::NotInFront };
    let Ok(Some(window)) = tree.active_window(|name| same_program(name, app)) else { return Outcome::NotInFront };
    let Ok(buttons) = tree.buttons(window) else { return Outcome::Failed };
    let kinds: Vec<Kind> = buttons.iter().map(|(k, _)| *k).collect();
    match choose(&kinds, allow) {
        Err(outcome) => outcome,
        Ok(i) if tree.press(&buttons[i].1).unwrap_or(false) => Outcome::Pressed,
        Ok(_) => Outcome::Failed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_both_halves_of_the_states() {
        let states = [(1 << STATE_ACTIVE) | (1 << STATE_SHOWING), 1];
        assert!(has(&states, STATE_ACTIVE) && has(&states, STATE_SHOWING) && has(&states, 32));
        assert!(!has(&states, STATE_ENABLED) && !has(&states, 33) && !has(&[], STATE_ACTIVE));
    }

    #[test]
    fn knows_the_program_by_its_package_name_too() {
        assert!(same_program("Grok Bot", super::super::GROK_BOT) && same_program("grok-bot", super::super::GROK_BOT));
        assert!(!same_program("Grok", super::super::GROK_BOT));
    }
}
