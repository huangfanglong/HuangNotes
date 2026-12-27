//! Pasting and input methods, for parts that take letters without a field. Rune tells
//! only the window about both, so whatever has the keyboard says here that it wants them.

use std::rc::Rc;

use rune::{ClipboardContent, Ime, Tx};

use crate::window::Window;

type Paste = Rc<dyn Fn(&mut Window, &ClipboardContent, &mut Tx)>;
type Compose = Rc<dyn Fn(&mut Window, &Ime, &mut Tx) -> bool>;

/// What the part that has the keyboard wants to be told.
#[derive(Clone, Default)]
pub struct Keyboard {
    owner: Option<String>,
    paste: Option<Paste>,
    compose: Option<Compose>,
}

impl Keyboard {
    /// Hands over what is pasted while no field has the keyboard.
    pub fn paste(mut self, paste: impl Fn(&mut Window, &ClipboardContent, &mut Tx) + 'static) -> Self {
        self.paste = Some(Rc::new(paste));
        self
    }

    /// Hands over what an input method writes. The part has to draw its caret with
    /// `.ime_cursor()`, and says whether it took it.
    pub fn compose(mut self, compose: impl Fn(&mut Window, &Ime, &mut Tx) -> bool + 'static) -> Self {
        self.compose = Some(Rc::new(compose));
        self
    }
}

impl Window {
    /// For `.on_focus_change`: takes the keyboard for an element, by its key.
    pub fn take_keyboard(&mut self, owner: impl Into<String>, keyboard: Keyboard) {
        self.keyboard = Keyboard { owner: Some(owner.into()), ..keyboard };
    }

    /// Lets go of it, if nobody else has taken it since.
    pub fn leave_keyboard(&mut self, owner: &str) {
        if self.keyboard.owner.as_deref() == Some(owner) {
            self.keyboard = Keyboard::default();
        }
    }
}

pub(crate) fn paste(w: &mut Window, content: &ClipboardContent, tx: &mut Tx) {
    if let Some(paste) = w.keyboard.paste.clone() {
        paste(w, content, tx);
    }
}

pub(crate) fn compose(w: &mut Window, event: &Ime, tx: &mut Tx) -> bool {
    w.keyboard.compose.clone().is_some_and(|compose| compose(w, event, tx))
}
