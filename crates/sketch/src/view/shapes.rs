//! The shapes that are kept for all sketches, in a panel to take them from.

use std::collections::HashMap;

use huangnotes_base::fonts::{NORMAL, STRONG, T2, T3, ui};
use huangnotes_base::ui::bars::fitted;
use huangnotes_base::ui::menu::{At, Entry, Item};
use huangnotes_base::ui::{On, R2, R3, icon_button};
use huangnotes_base::{CallError, Id, Window, attempt};
use rune::{DragPayload, El, FileDialogOptions, Key, KeyEvent, PointerEvent, Tx, col, el, row, text};

use super::bar::{EDGE, aside};
use super::{Does, act, key};
use crate::export::Export;
use crate::math::{Point, pt};
use crate::shapes::{self, Shape, Shapes};
use crate::state::Sketch;

const WIDTH: f32 = 224.0;
/// Of one shape.
const TILE: f32 = 62.0;

/// A shape on its way to the canvas, by its name.
pub struct Taken(pub String);

impl Sketch {
    pub(crate) fn show_shapes(&mut self, w: &mut Window, on: bool) {
        self.ui.shapes = on;
        if on {
            shapes::load(w);
        }
    }

    /// Puts a shape in, with its middle at a place.
    pub(super) fn put_shape(&mut self, w: &Window, name: &str, at: Point) {
        let Some(shape) = w.the::<Shapes>().0.iter().find(|shape| shape.key == name) else { return };
        self.put_elements(shape.part.scene.live().cloned().collect(), HashMap::new(), at, false);
    }
}

/// Asks for a file with shapes.
fn choose(tx: &mut Tx) {
    let options = FileDialogOptions::new().filter("Shapes of Excalidraw", &["excalidrawlib"]);
    tx.open_file(options, |w: &mut Window, answer, _| match answer {
        Ok(Some(path)) => attempt(async move { shapes::take_file(&path).await }),
        Ok(None) => {}
        Err(error) => w.fail(&CallError::new("dialog", format!("The files couldn't be shown ({error})."))),
    });
}

fn tile(id: Id<Sketch>, at: usize, shape: &Shape, w: &Window) -> El {
    let t = &w.theme;
    let how = Export { scale: 1.0, background: false, dark: t.dark };
    let room = f64::from(TILE) - 12.0;
    let own = key(id, &format!("shape-{at}"));
    let base = el().key(own.clone()).role("button").label(format!("Shape {}", at + 1)).help("Put it into the sketch");
    let base = aside(base.focusable(true).press_on_return()).size(TILE, TILE).center().radius(R2).hover_fill(t.well);
    let (put, taken, gone, asked) = (shape.key.clone(), shape.key.clone(), shape.key.clone(), shape.key.clone());
    base.child(shape.part.small(&how, room, room).inert())
        .on_drag_payload(move |_: &Window| Some(DragPayload::new(Taken(taken.clone()))))
        .on_press(move |w: &mut Window, tx: &mut Tx| {
            act(id, w, tx, |sketch, w, _| {
                let middle = sketch.sight().center();
                sketch.put_shape(w, &put, middle);
            });
            super::enter(id, tx);
        })
        .on_key(move |w: &mut Window, event: &KeyEvent, _: &mut Tx| {
            let removes = matches!(event.key, Key::Delete | Key::Backspace);
            if removes {
                shapes::remove(w, &gone);
            }
            removes
        })
        .on_secondary_press_local(move |w: &mut Window, at: PointerEvent, tx: &mut Tx| {
            let name = asked.clone();
            let remove = Item::new("Remove from the shapes").icon("trash").danger();
            let remove = remove.run(move |w, _| shapes::remove(w, &name));
            w.open_menu_for(own.clone(), At::Point(at.window_x, at.window_y), vec![Entry::Item(remove)], tx);
        })
}

pub fn view(id: Id<Sketch>, sketch: &Sketch, w: &Window) -> Option<El> {
    if !sketch.ui.shapes || sketch.ui.zen || sketch.readonly || !w.has::<Shapes>() {
        return None;
    }
    let t = &w.theme;
    let all = &w.the::<Shapes>().0;
    let add = icon_button(t, On::Page, "folder-open", "Add shapes from a file…", 16.0, false);
    let add = aside(add).key(key(id, "shapes-add")).on_press(|_: &mut Window, tx: &mut Tx| choose(tx));
    let close = aside(icon_button(t, On::Page, "x", "Close", 16.0, false)).key(key(id, "shapes-close"));
    let close = close.does(id, |sketch, w, _| sketch.show_shapes(w, false));
    let title = text("Shapes").font(ui(T3, STRONG)).color(t.ink).grow(1.0);
    let head = row().w_full().pl(12.0).pr(6.0).h(38.0).items_center().child(title).child(add).child(close);
    let words =
        "Nothing is kept yet. Select something, press it with the other button and choose “Keep for all sketches”.";
    let inside = if all.is_empty() {
        let words = text(words).font(ui(T2, NORMAL)).color(t.ink_3).wrap();
        el().w_full().px(12.0).pb(12.0).child(words)
    } else {
        let tiles = all.iter().enumerate().map(|(at, shape)| tile(id, at, shape, w));
        row().w_full().flex_wrap().gap(4.0).px(12.0).pb(12.0).children(tiles)
    };
    let top = sketch.top();
    let most = sketch.room.map_or(400.0, |(_, height)| height as f32) - top - 62.0;
    let base = col().key(key(id, "shapes")).role("region").label("Shapes").w(WIDTH).max_h(most.max(140.0));
    let base = base.hit().radius(R3).border(1.0, t.line).fill(t.page).clip_rounded(R3).preserve_focus_on_press(true);
    Some(base.child(head).child(fitted(t, key(id, "shapes-rows"), inside)).pin(None, Some(top), Some(EDGE), None))
}

/// Takes what is dragged from the panel to the canvas.
pub fn taking(id: Id<Sketch>, canvas: El) -> El {
    canvas.accepts_payload(|_: &Window, payload| payload.is::<Taken>()).on_payload_drop_as(
        move |w: &mut Window, what: &Taken, at: PointerEvent, tx: &mut Tx| {
            act(id, w, tx, |sketch, w, _| {
                let place = sketch.eye.to_sketch(pt(at.x.into(), at.y.into()));
                sketch.put_shape(w, &what.0, place);
            });
            super::enter(id, tx);
        },
    )
}
