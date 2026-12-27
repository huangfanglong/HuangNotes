//! What leads out of a board. This is all that the boards need from around them.

use std::rc::Rc;

use huangnotes_base::Window;
use rune::{DragPayload, Tx};

/// Where a note opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Where {
    /// In place of the board.
    Here,
    /// On a second page next to the board.
    Beside,
    /// In a new tab.
    Tab,
}

type Open = Rc<dyn Fn(&mut Window, &str, Where, &mut Tx)>;
type Centre = Rc<dyn Fn(&mut Window, &str, &mut Tx)>;
type Dragged = Rc<dyn Fn(&DragPayload) -> Vec<String>>;

/// The window needs one: `w.set(Host::new(..))`, before the first board is shown.
#[derive(Clone)]
pub struct Host {
    open: Open,
    centre: Centre,
    dragged: Dragged,
    /// Whether fields underline words that the system doesn't know.
    pub spelling: bool,
}

impl Default for Host {
    /// Leads nowhere.
    fn default() -> Self {
        Self::new(|_, _, _, _| {}, |_, _, _| {})
    }
}

impl Host {
    /// `open` opens the note with this id. `centre` shows the connections of another note
    /// where those of one are shown now. If the page keeps its part and gives it the note
    /// with [`connections::centre`](crate::connections::centre), the notes that stay move
    /// to their new places.
    pub fn new(
        open: impl Fn(&mut Window, &str, Where, &mut Tx) + 'static,
        centre: impl Fn(&mut Window, &str, &mut Tx) + 'static,
    ) -> Self {
        Self { open: Rc::new(open), centre: Rc::new(centre), dragged: Rc::new(|_| Vec::new()), spelling: false }
    }

    /// Tells which notes something that is dragged stands for, such as a line of the tree.
    /// They can be dropped on a relation map.
    pub fn dragged(self, notes: impl Fn(&DragPayload) -> Vec<String> + 'static) -> Self {
        Self { dragged: Rc::new(notes), ..self }
    }

    pub fn spelling(self, spelling: bool) -> Self {
        Self { spelling, ..self }
    }

    pub(crate) fn of(w: &Window) -> Self {
        if w.has::<Self>() { w.the::<Self>().clone() } else { Self::default() }
    }

    pub(crate) fn notes_in(w: &Window, payload: &DragPayload) -> Vec<String> {
        (Self::of(w).dragged)(payload)
    }

    pub(crate) fn open(w: &mut Window, note: &str, place: Where, tx: &mut Tx) {
        (Self::of(w).open)(w, note, place, tx);
    }

    pub(crate) fn centre(w: &mut Window, note: &str, tx: &mut Tx) {
        (Self::of(w).centre)(w, note, tx);
    }
}
