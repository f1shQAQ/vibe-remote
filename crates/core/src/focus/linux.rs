//! AT-SPI.
use super::{Look, Rect, Screen};
use crate::cards::linux::{has, same_program, Node, Tree, STATE_ENABLED, STATE_SENSITIVE, STATE_SHOWING};
use std::time::Instant;

const ROLE_PASSWORD_TEXT: u32 = 40;
const ROLE_TERMINAL: u32 = 60;
const STATE_EDITABLE: u32 = 7;
const STATE_FOCUSABLE: u32 = 11;
const STATE_FOCUSED: u32 = 12;

pub struct Front {
    tree: Tree,
    window: Node,
}

impl Front {
    pub fn open() -> Option<Self> {
        let tree = Tree::open().ok()?;
        let window = tree.active_window(|name| !same_program(name, "vibe remote") && !same_program(name, "viberemote")).ok()??;
        Some(Self { tree, window })
    }

    /// Not known, and only needed for programs that have to be woken.
    pub fn pid(&self) -> u32 {
        0
    }

    pub fn wake(&self) {}
}

impl Screen for Front {
    type Field = Node;

    fn look(&self, until: Instant) -> Look<Node> {
        let nothing = || Look::Fields { window: Rect::default(), fields: vec![] };
        let Ok([_, _, w, h]) = self.tree.place(&self.window) else { return nothing() };
        // From the end: the field comes after the conversation, which can be very long.
        let (mut stack, mut fields) = (self.tree.children(&self.window).unwrap_or_default(), vec![]);
        while let Some(node) = stack.pop() {
            if Instant::now() > until {
                // The focus may be in the part that was not looked at, and must not be taken from there.
                return nothing();
            }
            let Ok(states) = self.tree.states(&node) else { continue };
            if !has(&states, STATE_SHOWING) {
                continue;
            }
            let (editable, focused) = (has(&states, STATE_EDITABLE), has(&states, STATE_FOCUSED));
            if focused && (editable || self.tree.role(&node).is_ok_and(|r| r == ROLE_TERMINAL)) {
                return Look::Typing;
            }
            let usable = [STATE_ENABLED, STATE_SENSITIVE, STATE_FOCUSABLE].iter().all(|s| has(&states, *s));
            if editable && usable && self.tree.role(&node).is_ok_and(|r| r != ROLE_PASSWORD_TEXT) {
                fields.extend(self.tree.place(&node).map(|p| (p, node)));
            } else {
                stack.extend(self.tree.children(&node).unwrap_or_default());
            }
        }
        // Places are relative to the window; Wayland does not tell where that is.
        Look::Fields { window: [0.0, 0.0, w, h], fields }
    }

    fn focus(&self, field: &Node) -> bool {
        self.tree.grab_focus(field).unwrap_or(false)
    }
}
