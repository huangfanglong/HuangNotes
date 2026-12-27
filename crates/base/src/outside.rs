//! Text that is dragged between the window and other programs. Of what is let go over the
//! window Rune hands on the plain words, and it doesn't know what a page has selected. The rest
//! is a matter for the system, which only the program speaks to.

use std::cell::RefCell;
use std::rc::Rc;

/// Text as other programs take it, without and with its formatting.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Words {
    pub text: String,
    pub html: String,
}

/// How text gets out of the window. The program puts it into the window; without it, text can
/// only be moved inside.
#[derive(Clone)]
pub struct Outside {
    /// Whether the pointer is over anything but the window.
    pub is_there: fn() -> bool,
    /// Has the system go on with what is being dragged.
    pub carry: Rc<dyn Fn(Words)>,
}

thread_local! {
    static DROPPED: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Keeps the formatted form of something that is let go over the window. Its plain words come
/// right after, the usual way.
pub fn note(html: Option<String>) {
    DROPPED.set(html);
}

/// The formatted form of the words that were just let go, if they have one.
pub fn dropped() -> Option<String> {
    DROPPED.take()
}
