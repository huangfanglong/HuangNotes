//! Where the selected elements are and how large, in numbers that can be changed.

use std::rc::Rc;

use huangnotes_base::fonts::{NORMAL, T2, numeral, ui};
use huangnotes_base::ui::{R1, R2, R3, bare_field};
use huangnotes_base::{Id, Window};
use rune::{Cursor, Drag, El, Key, KeyEvent, Phase, TextEdit, Tx, col, row, text};

use super::bar::EDGE;
use super::{act, key};
use crate::crop::whole_size;
use crate::element::{Element, Name};
use crate::handle::Handle;
use crate::math::{Bounds, Point, pt, within_turn};
use crate::resize::Way;
use crate::scene::Scene;
use crate::state::Sketch;
use crate::style::{Change, Common};

/// One of the numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Number {
    X,
    Y,
    Width,
    Height,
    Angle,
    FontSize,
    /// How many lines of the grid are between two that are stronger.
    Grid,
}

impl Number {
    fn label(self) -> &'static str {
        match self {
            Self::X => "Left",
            Self::Y => "Top",
            Self::Width => "Width",
            Self::Height => "Height",
            Self::Angle => "Angle",
            Self::FontSize => "Letters",
            Self::Grid => "Strong line every",
        }
    }

    /// With Shift held, a drag stops at the multiples of this.
    fn step(self) -> f64 {
        match self {
            Self::Angle => 15.0,
            Self::FontSize => 4.0,
            Self::Grid => 5.0,
            _ => 10.0,
        }
    }

    /// How far a drag goes for one more.
    fn points(self) -> f64 {
        if self == Self::Grid { 8.0 } else { 1.0 }
    }
}

/// A number that is being typed.
pub struct Typing {
    number: Number,
    edit: TextEdit,
}

/// A number whose name is dragged, and the sketch as it was before.
pub struct Pulling {
    number: Number,
    from: f64,
    origin: Scene,
}

/// What several numbers have in common, if there are any.
fn common(mut all: impl Iterator<Item = f64>) -> Option<Common<f64>> {
    let first = all.next()?;
    Some(if all.all(|one| (one - first).abs() < 0.005) { Common::Same(first) } else { Common::Several })
}

fn written(n: f64) -> String {
    let n = (n * 100.0).round() / 100.0;
    format!("{}", if n == 0.0 { 0.0 } else { n })
}

impl Sketch {
    fn around_picked(&self) -> Option<Bounds> {
        match &self.chosen()[..] {
            // Without its turn, as the numbers of the element are.
            [one] => Some(if one.is_linear() || one.is_freedraw() { self.scene.coords(one) } else { one.frame_box() }),
            all => self.scene.common_bounds(all),
        }
    }

    /// The selected elements that have an angle of their own. Of several, those in groups are
    /// only turned together.
    fn with_angle(&self) -> impl Iterator<Item = Rc<Element>> {
        let chosen = self.chosen();
        let several = chosen.len() > 1;
        chosen.into_iter().filter(move |one| !one.is_frame() && !one.is_elbow() && !(several && !one.groups.is_empty()))
    }

    fn number(&self, number: Number) -> Option<Common<f64>> {
        if number == Number::Grid {
            return self.grid.then_some(Common::Same(self.grid_step as f64));
        }
        let around = self.around_picked()?;
        Some(Common::Same(match number {
            Number::X => around.x1,
            Number::Y => around.y1,
            Number::Width => around.width(),
            Number::Height => around.height(),
            Number::Angle => return common(self.with_angle().map(|one| one.angle.to_degrees())),
            Number::FontSize => return common(self.targets().iter().filter_map(|one| Some(one.text()?.size))),
            Number::Grid => return None,
        }))
    }

    pub(super) fn set_number(&mut self, number: Number, value: f64) {
        self.put_number(number, value);
        self.settle();
    }

    /// The same without a step to go back, as long as it is dragged.
    fn put_number(&mut self, number: Number, value: f64) {
        if number == Number::Grid && value.is_finite() {
            self.grid_step = value.round().clamp(1.0, 100.0) as usize;
            return;
        }
        let Some(around) = self.around_picked().filter(|_| value.is_finite()) else { return };
        let ids: Vec<Name> = self.chosen().iter().filter(|one| !one.locked).map(|one| one.id.clone()).collect();
        let origin = self.scene.copy();
        let drag = |sketch: &mut Self, by: Point| sketch.scene.drag(&origin, &ids, by, pt(0.0, 0.0), None);
        let least = 1.0;
        match (number, &ids[..]) {
            (_, []) => return,
            (Number::X, _) => drag(self, pt(value - around.x1, 0.0)),
            (Number::Y, _) => drag(self, pt(0.0, value - around.y1)),
            (Number::Angle, _) => {
                let turned: Vec<Rc<Element>> = self.with_angle().filter(|one| !one.locked).collect();
                turned.iter().for_each(|one| self.scene.set_angle(one, within_turn(value.to_radians())));
            }
            (Number::FontSize, _) => return self.restyle_for_now(&Change::FontSize(value.max(least))),
            (Number::Width | Number::Height, [one]) => {
                let across = number == Number::Width;
                let size =
                    if across { (value.max(least), around.height()) } else { (around.width(), value.max(least)) };
                let picture = self.scene.get(one).is_some_and(|one| one.is_image() || one.is_text());
                let way = Way { ratio: picture, center: false };
                self.scene.resize_to(&origin, one, size, if across { Handle::E } else { Handle::S }, way);
            }
            (Number::Width | Number::Height, _) => {
                let across = number == Number::Width;
                let place = if across {
                    pt(around.x1 + value.max(least), around.y2)
                } else {
                    pt(around.x2, around.y1 + value.max(least))
                };
                let handle = if across { Handle::E } else { Handle::S };
                self.scene.resize_all(&origin, &ids, handle, place, Way { ratio: false, center: false });
            }
            (Number::Grid, _) => return,
        }
        self.update_frames(None);
    }

    /// Drags the name of a number to the side, to change it.
    fn pull_number(&mut self, number: Number, drag: &Drag, shift: bool) {
        if drag.phase == Phase::Down {
            self.finish_typing();
            let from = self.number(number).and_then(Common::same);
            self.ui.pulling = from.map(|from| Pulling { number, from, origin: self.scene.copy() });
            return;
        }
        let Some(pulling) = self.ui.pulling.take().filter(|pulling| pulling.number == number) else { return };
        let by = (f64::from(drag.dx) / number.points()).round();
        let step = number.step();
        let value = if shift { ((pulling.from + by) / step).round() * step } else { pulling.from + by };
        if number != Number::Grid {
            self.scene = pulling.origin.copy();
        }
        match drag.phase {
            Phase::Move => {
                if by != 0.0 {
                    self.put_number(number, value);
                }
                self.ui.pulling = Some(pulling);
            }
            _ if drag.cancelled || by == 0.0 => self.put_number(number, pulling.from),
            _ => self.set_number(number, value),
        }
    }

    fn finish_typing(&mut self) {
        let Some(typing) = self.ui.typing.take() else { return };
        let Ok(value) = typing.edit.text.trim().replace(',', ".").trim_end_matches('°').parse::<f64>() else { return };
        let same = |now: Common<f64>| now.same().is_some_and(|now| written(now) == written(value));
        if self.number(typing.number).is_some_and(|now| !same(now)) {
            self.set_number(typing.number, value);
        }
    }
}

fn field(id: Id<Sketch>, sketch: &Sketch, w: &Window, number: Number) -> Option<El> {
    let t = &w.theme;
    let words = |now: Common<f64>| TextEdit::new(now.same().map(written).unwrap_or_default());
    let typing = sketch.ui.typing.as_ref().filter(|typing| typing.number == number);
    let shown = words(sketch.number(number)?);
    let name = key(id, &format!("number-{}", number.label()));
    let field = bare_field(t, typing.map_or(&shown, |typing| &typing.edit), "Several").key(name).label(number.label());
    let field = field.font(numeral(T2, NORMAL)).h(26.0).on_edit_opt(move |w: &mut Window| {
        let sketch = w.get_mut(id)?;
        if sketch.ui.typing.as_ref().is_none_or(|typing| typing.number != number) {
            sketch.finish_typing();
            sketch.ui.typing = Some(Typing { number, edit: words(sketch.number(number)?) });
        }
        Some(&mut sketch.ui.typing.as_mut()?.edit)
    });
    let field = field
        .on_focus_change(move |w: &mut Window, on, tx: &mut Tx| {
            if !on {
                act(id, w, tx, |sketch, _, _| sketch.finish_typing());
            }
        })
        .on_key_preview(move |w: &mut Window, event: &KeyEvent, tx: &mut Tx| {
            let step = match event.key {
                Key::Up => 1.0,
                Key::Down => -1.0,
                Key::Enter | Key::Escape => {
                    let keep = event.key == Key::Enter;
                    act(id, w, tx, |sketch, _, tx| {
                        if keep {
                            sketch.finish_typing();
                        }
                        sketch.ui.typing = None;
                        tx.focus(key(id, "canvas"), false);
                    });
                    return true;
                }
                _ => return false,
            };
            act(id, w, tx, |sketch, _, _| {
                sketch.finish_typing();
                let far = if event.mods.shift { 10.0 } else { 1.0 };
                if let Some(Common::Same(now)) = sketch.number(number) {
                    sketch.set_number(number, now + step * far);
                }
            });
            true
        });
    let grid = number == Number::Grid;
    let label = text(number.label()).font(ui(T2, NORMAL)).color(t.ink_3).a11y_hidden();
    let label = if grid { label } else { label.w(48.0) };
    let label = label
        .key(key(id, &format!("pull-{}", number.label())))
        .cursor(Cursor::ResizeColumn)
        .preserve_focus_on_press(true)
        .on_drag(move |w: &mut Window, drag: &mut Drag, tx: &mut Tx| {
            let shift = tx.mods().shift;
            act(id, w, tx, |sketch, _, _| sketch.pull_number(number, drag, shift));
        });
    let base = row()
        .key(number.label())
        .w(if grid { 257.0 } else { 126.0 })
        .h(28.0)
        .px(8.0)
        .gap(4.0)
        .items_center()
        .radius(R1)
        .fill(t.well)
        .child(label)
        .child(field.grow(1.0).shrink());
    Some(base)
}

pub fn view(id: Id<Sketch>, sketch: &Sketch, w: &Window) -> Option<El> {
    if !sketch.ui.numbers || sketch.ui.zen {
        return None;
    }
    let t = &w.theme;
    let line = |name: &str, value: String| {
        let name = text(name.to_owned()).font(ui(T2, NORMAL)).color(t.ink_3);
        row().w_full().justify_between().child(name).child(text(value).font(numeral(T2, NORMAL)).color(t.ink))
    };
    let all = sketch.scene.common_bounds(sketch.scene.live()).unwrap_or(Bounds::new(0.0, 0.0, 0.0, 0.0));
    let count = sketch.scene.live().count();
    let mut base = col()
        .gap(5.0)
        .child(line("Elements", count.to_string()))
        .child(line("Whole drawing", format!("{} × {}", all.width().round(), all.height().round())));
    base = base.children(field(id, sketch, w, Number::Grid));
    if sketch.picked.len() > 1 {
        base = base.child(line("Selected", sketch.picked.len().to_string()));
    }
    if let Some(one) = sketch.cropping.as_ref().and_then(|one| sketch.scene.get(one)) {
        let (width, height) = whole_size(one);
        base = base.child(line("Whole picture", format!("{} × {}", width.round(), height.round())));
    }
    if !sketch.picked.is_empty() && !sketch.readonly {
        let numbers = [Number::X, Number::Y, Number::Width, Number::Height, Number::Angle, Number::FontSize];
        let fields = numbers.into_iter().filter_map(|number| field(id, sketch, w, number));
        base = base.child(row().w(257.0).flex_wrap().gap(5.0).pt(4.0).children(fields));
    }
    let base = base.key(key(id, "numbers")).role("region").label("Size and place").w(281.0).padding(12.0);
    let base = base.hit().radius(R3.max(R2)).border(1.0, t.line).fill(t.page);
    Some(base.pin(None, None, Some(EDGE), Some(62.0)))
}
