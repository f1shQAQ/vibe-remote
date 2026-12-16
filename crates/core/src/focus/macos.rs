//! The Accessibility API.
use super::{Look, Rect, Screen};
use crate::cards::macos::{application, attribute, children, frame, set_true, settable, text, wake, Element};
use std::time::Instant;

pub struct Front {
    app: Element,
    pid: u32,
}

impl Front {
    pub fn open() -> Option<Self> {
        let pid = crate::foreground::current().pid;
        if pid == 0 || pid == std::process::id() {
            return None;
        }
        let app = application(pid)?;
        wake(&app);
        Some(Self { app, pid })
    }

    pub fn pid(&self) -> u32 {
        self.pid
    }

    /// `open` has already asked for the tree.
    pub fn wake(&self) {}
}

fn is_text(role: &str) -> bool {
    matches!(role, "AXTextArea" | "AXTextField")
}

/// Nothing to type into is found below these.
fn is_leaf(role: &str) -> bool {
    matches!(role, "AXStaticText" | "AXButton" | "AXImage" | "AXMenuButton" | "AXPopUpButton" | "AXCheckBox" | "AXScrollBar")
}

impl Screen for Front {
    type Field = Element;

    fn look(&self, until: Instant) -> Look<Element> {
        if let Some(e) = attribute(&self.app, "AXFocusedUIElement") {
            let role = text(&e, "AXRole");
            // Some editors use a role of their own, but a cursor that can be moved gives them away.
            if is_text(&role) || role == "AXComboBox" || settable(&e, "AXSelectedTextRange") {
                return Look::Typing;
            }
        }
        let window = attribute(&self.app, "AXFocusedWindow").or_else(|| attribute(&self.app, "AXMainWindow"));
        let Some((window, area)) = window.and_then(|w| frame(&w).map(|f| (w, f))) else {
            return Look::Fields { window: Rect::default(), fields: vec![] };
        };
        // From the end: the field comes after the conversation, which can be very long.
        let (mut stack, mut fields) = (vec![window], vec![]);
        while let Some(e) = stack.pop() {
            if Instant::now() > until {
                break;
            }
            let role = text(&e, "AXRole");
            if is_text(&role) {
                if !matches!(text(&e, "AXSubrole").as_str(), "AXSecureTextField" | "AXSearchField") {
                    fields.extend(frame(&e).map(|f| (f, e)));
                }
            } else if !is_leaf(&role) {
                stack.extend(children(&e));
            }
        }
        Look::Fields { window: area, fields }
    }

    fn focus(&self, field: &Element) -> bool {
        set_true(field, "AXFocused")
    }
}
