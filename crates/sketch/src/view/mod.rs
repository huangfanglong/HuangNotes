//! How an open sketch looks, and what can be pressed in it.

mod bar;
mod canvas;
mod chart;
mod colours;
mod faces;
mod field;
mod find;
mod help;
mod keys;
mod link;
mod marks;
mod menus;
mod numbers;
mod overlay;
mod panel;
mod save;
mod scroll;
mod shapes;

use huangnotes_base::ui::ABOVE;
use huangnotes_base::{Id, Window};
use rune::{Cursor, Cx, El, TextEdit, Tx, el};

use bar::EDGE;

use crate::element::Name;
use crate::gesture::Keys;
use crate::math::Point;
use crate::state::Sketch;
use crate::table::Table;

pub(crate) use faces::{FaceList, Trying, find as find_fonts};
pub(crate) use save::Save;

/// What is open above the sketch. There is one at a time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Open {
    /// All colours for lines, for what is between them, or for the canvas.
    Colours(colours::For),
    Faces,
    Link,
    Save,
    /// Which chart to make of numbers that were pasted.
    Table,
    Help,
}

/// What only the window has to know of a sketch.
#[derive(Default)]
pub struct Ui {
    pub cursor: Cursor,
    /// Where the pointer is on the canvas.
    pub at: Option<Point>,
    pub keys: Keys,
    /// Held to move the view.
    pub space: bool,
    /// Where the view was when a bar at the edge was taken.
    scrolled: Option<Point>,
    /// The last thing was a step with an arrow key.
    pub nudged: bool,
    /// The last press was with the tool for selecting, and this one is the second half of a
    /// double click.
    selected: bool,
    double: bool,
    pub open: Option<Open>,
    /// The number of a colour, or an address.
    pub words: TextEdit,
    /// The next press takes the colour that is there.
    pub picking: Option<colours::For>,
    /// Numbers that were pasted, and where.
    pub table: Option<(Table, Point)>,
    /// Only the canvas is to be seen.
    pub zen: bool,
    /// Places and sizes in numbers are shown.
    pub numbers: bool,
    /// The shapes that are kept for all sketches are shown.
    pub shapes: bool,
    /// The panel is shown where it doesn't have a place of its own.
    pub panel: bool,
    pub typing: Option<numbers::Typing>,
    pub pulling: Option<numbers::Pulling>,
    pub faces: Option<FaceList>,
    pub save: Save,
    /// When a text lost the keyboard, and was finished by that.
    written: Option<f64>,
    /// Pressed in a sketch that can only be read.
    link: Option<String>,
    /// The frame that gets another name, and that name.
    pub naming: Option<(Name, TextEdit)>,
    /// Where the laser pointer or the eraser was, and when.
    pub trail: Vec<(Point, f64)>,
    trailing: bool,
    now: f64,
}

/// A key that only this sketch has in the whole window.
pub fn key(id: Id<Sketch>, name: &str) -> String {
    format!("sketch-{}-{name}", id.number())
}

/// Gives the keyboard to the canvas.
pub fn enter(id: Id<Sketch>, tx: &mut Tx) {
    tx.focus_when_shown(key(id, "canvas"), false);
}

/// Does something with the sketch that needs the window as well.
pub fn act(id: Id<Sketch>, w: &mut Window, tx: &mut Tx, work: impl FnOnce(&mut Sketch, &mut Window, &mut Tx)) {
    w.lend(id, |sketch, w| work(sketch, w, tx));
}

/// A press that does something with the sketch.
pub(crate) trait Does {
    fn does(self, id: Id<Sketch>, work: impl Fn(&mut Sketch, &mut Window, &mut Tx) + 'static) -> El;
}

impl Does for El {
    fn does(self, id: Id<Sketch>, work: impl Fn(&mut Sketch, &mut Window, &mut Tx) + 'static) -> El {
        self.on_press(move |w: &mut Window, tx: &mut Tx| act(id, w, tx, &work))
    }
}

pub fn view(id: Id<Sketch>, w: &Window, cx: &mut Cx<Window>) -> El {
    let (Some(sketch), t) = (w.get(id), &w.theme) else { return el() };
    let mut base = el()
        .key(key(id, "all"))
        .role("group")
        .label("Sketch")
        .w_full()
        .h_full()
        .grow(1.0)
        .min_h(0.0)
        .clip_soft(0.0)
        .fill(t.page)
        .on_key(move |w: &mut Window, event: &rune::KeyEvent, tx: &mut Tx| keys::on_key(id, w, event, tx))
        .on_unmount(move |w: &mut Window, tx: &mut Tx| act(id, w, tx, |sketch, _, _| sketch.leave()))
        .child(canvas::view(id, sketch, w, cx))
        .children(scroll::bars(id, sketch, w))
        .children(field::view(id, sketch, w))
        .children(field::naming(id, sketch, w))
        .children(link::shown(id, sketch, w))
        .children(numbers::view(id, sketch, w));
    if !sketch.readonly {
        base = base.children(panel::view(id, sketch, w, cx)).children(shapes::view(id, sketch, w));
    }
    base = base.children(bar::view(id, sketch, w)).children(find::view(id, sketch, w));
    // A dialog is in the middle of the window, not of the sketch.
    let (width, height) = cx.window_size();
    let whole = |dialog: El| el().absolute(0.0, 0.0).size(width, height).child(dialog);
    let above = match &sketch.ui.open {
        Some(Open::Colours(what)) => Some(colours::all(id, sketch, *what, w)),
        Some(Open::Faces) => faces::popup(id, sketch, w, cx),
        Some(Open::Link) => Some(link::edit(id, sketch, w)),
        Some(Open::Save) => Some(whole(save::view(id, sketch, w))),
        Some(Open::Table) => chart::view(id, sketch, w).map(whole),
        Some(Open::Help) => Some(whole(help::view(id, w))),
        None => None,
    };
    match above {
        Some(above) => base.portal(ABOVE, above),
        None => base,
    }
}

impl Sketch {
    /// Whether the canvas has no room for a panel beside it, as in a window that is split.
    pub(crate) fn is_narrow(&self) -> bool {
        self.room.is_some_and(|(width, _)| width < 580.0)
    }

    /// Where a panel begins, below the tools. Those take several rows if they have to.
    pub(crate) fn top(&self) -> f32 {
        const TOOLS: f32 = 460.0;
        let beside = 2.0 * (EDGE + 46.0);
        let room = self.room.map_or(TOOLS, |(width, _)| (width as f32 - beside).max(60.0));
        panel::TOP + 31.0 * ((TOOLS / room).ceil() - 1.0).max(0.0)
    }

    /// Ends everything that was only begun, because the sketch isn't shown any longer.
    pub(crate) fn leave(&mut self) {
        self.close();
        self.cancel();
        self.finish_writing();
        self.finish_growing();
        self.ui.space = false;
    }

    /// Closes whatever is open above the sketch.
    pub(crate) fn close(&mut self) {
        self.close_faces();
        self.ui.open = None;
    }
}
