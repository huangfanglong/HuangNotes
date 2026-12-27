//! The canvas: it shows the elements, and takes the pointer.

use huangnotes_base::keyboard::Keyboard;
use huangnotes_base::tasks::{self, ms, sleep};
use huangnotes_base::{Id, Window, with};
use rune::{
    Cursor, Cx, Drag, El, MagnifyEvent, Mods, Phase, PhysicalInput, PhysicalKeyCode, PixelsWrap, PointerButton,
    PointerEvent, PointerKind, PointerMetrics, Shape, Tx, WheelEvent, canvas, el,
};

use super::{act, colours, find_fonts, key, menus, overlay, shapes};
use crate::clipboard;
use crate::colour;
use crate::element::TRANSPARENT;
use crate::flow::Walk;
use crate::fonts;
use crate::gesture::{Keys, Pointer};
use crate::math::{Point, pt};
use crate::paint::Painter;
use crate::pictures::State;
use crate::state::{GRID, Sketch};
use crate::tool::Tool;

/// How long the trail of the laser pointer can be seen, in seconds.
pub const TRAIL: f64 = 0.9;

pub fn keys_of(mods: Mods) -> Keys {
    Keys { shift: mods.shift, command: mods.cmd, alt: mods.alt }
}

fn pointer_of(kind: PointerKind, metrics: Option<PointerMetrics>) -> Pointer {
    match kind {
        PointerKind::Mouse => Pointer::Mouse,
        PointerKind::Touch => Pointer::Touch,
        // One without a sense for pressure draws like a mouse.
        PointerKind::Pen => metrics
            .and_then(|metrics| metrics.pressure)
            .map_or(Pointer::Mouse, |pressure| Pointer::Pen(f64::from(pressure))),
    }
}

pub fn view(id: Id<Sketch>, sketch: &Sketch, w: &Window, _: &mut Cx<Window>) -> El {
    let t = &w.theme;
    let ground = (&*sketch.background != TRANSPARENT).then(|| colour::shown(&sketch.background, t.dark).color());
    let mut painter = Painter::new(&sketch.scene, &sketch.pictures, sketch.eye, t.dark, &sketch.erased);
    painter.name = key(id, "element");
    painter.hidden = sketch.writing.as_ref().map(|writing| &writing.id);
    painter.cropping = sketch.cropping.as_ref();
    if sketch.gesture.as_ref().is_some_and(|gesture| gesture.is_dragging()) {
        painter.dragged = Some((&sketch.picked, sketch.target.as_ref()));
    }
    let gesture = sketch.gesture.as_ref();
    let cursor = match gesture {
        Some(gesture) if gesture.is_panning() => Cursor::Grabbing,
        None if sketch.ui.space => Cursor::Grab,
        _ => sketch.ui.cursor,
    };
    let base = el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).clip_soft(0.0);
    let base = match ground {
        Some(ground) => base.fill(ground),
        None => base,
    };
    let own = key(id, "canvas");
    let base = base
        .key(own.clone())
        .role("img")
        .label(format!("Canvas with {} elements", sketch.scene.live().count()))
        .focusable(true)
        .no_focus_ring()
        .cursor(cursor)
        .instant_changes()
        .on_layout_tx(move |w: &mut Window, [_, _, width, height]: [f32; 4], tx: &mut Tx| {
            act(id, w, tx, |sketch, _, _| {
                if sketch.room.is_none() {
                    find_fonts(fonts::used(sketch.scene.live().map(|one| &**one)));
                }
                sketch.set_room(f64::from(width), f64::from(height));
            });
        })
        .pointer_buttons([PointerButton::Middle])
        .on_drag(move |w: &mut Window, d: &mut Drag, tx: &mut Tx| {
            let link = w.lend(id, |sketch, w| sketch.on_drag(id, d, w, tx)).flatten();
            // Only now, because the sketch may be closed by where it leads.
            if let Some(link) = link {
                super::link::follow(id, w, &link, tx);
            }
        })
        .on_pointer_move_local(move |w: &mut Window, at: PointerEvent, tx: &mut Tx| {
            let mut changed = false;
            act(id, w, tx, |sketch, _, tx| changed = sketch.on_hover(&at, tx) || sketch.ui.picking.is_some());
            if !changed {
                tx.live_only();
            }
        })
        .on_secondary_press_local(move |w: &mut Window, at: PointerEvent, tx: &mut Tx| {
            act(id, w, tx, |sketch, w, tx| menus::on_canvas(id, sketch, &at, w, tx));
        })
        .on_wheel(move |w: &mut Window, event: WheelEvent, tx: &mut Tx| {
            act(id, w, tx, |sketch, _, _| sketch.on_wheel(&event));
            true
        })
        .on_magnify(move |w: &mut Window, event: MagnifyEvent, tx: &mut Tx| {
            act(id, w, tx, |sketch, _, _| sketch.on_magnify(&event));
            true
        })
        .on_focus_change(move |w: &mut Window, on, _: &mut Tx| {
            if on {
                let paste = move |w: &mut Window, content: &rune::ClipboardContent, tx: &mut Tx| {
                    clipboard::on_paste(id, w, content, false, tx);
                };
                w.take_keyboard(own.clone(), Keyboard::default().paste(paste));
            } else {
                w.leave_keyboard(&own);
                w.get_mut(id).into_iter().for_each(|sketch| sketch.ui.space = false);
            }
        })
        .on_physical_input(move |w: &mut Window, input: &PhysicalInput, tx: &mut Tx| {
            act(id, w, tx, |sketch, _, _| sketch.on_physical(input));
            false
        })
        .on_drop_files(move |w: &mut Window, files: &[std::path::PathBuf], tx: &mut Tx| {
            clipboard::on_drop(id, w, files, tx);
        });
    let base = if sketch.readonly { base } else { shapes::taking(id, base) };
    base.children(sketch.grid.then(|| grid(sketch, w)))
        .children(painter.all(sketch.sight()))
        .child(overlay::view(sketch, w))
        .children(in_hand(sketch))
        .children(colours::under_pointer(sketch, w))
        .children(super::link::marks(id, sketch, w))
}

/// The picture that the next press puts down, small beside the pointer.
fn in_hand(sketch: &Sketch) -> Option<El> {
    const SIZE: f64 = 96.0;
    let one = sketch.in_hand.as_ref().and_then(|id| sketch.scene.get(id)).filter(|_| sketch.gesture.is_none())?;
    let State::Here(picture) = sketch.pictures.state(one.image()?.file.as_ref()) else { return None };
    let (at, (width, height)) = (sketch.ui.at?, sketch.natural_size(one)?);
    let part = (SIZE / width.max(height)).min(1.0);
    let (w, h) = ((width * part) as f32, (height * part) as f32);
    let place = [0.0, 0.0, w, h];
    let base = el().key("in-hand").absolute(at.x as f32 + 4.0, at.y as f32 + 4.0).size(w, h);
    Some(base.pixels_wrap(picture.pixels(), place, PixelsWrap::Extend).opacity(0.8).inert())
}

/// Lines in both directions, some of them stronger.
fn grid(sketch: &Sketch, w: &Window) -> El {
    let (width, height) = sketch.room.unwrap_or_default();
    let zoom = sketch.eye.zoom;
    let start = sketch.eye.to_sketch(pt(0.0, 0.0));
    let step = GRID * zoom;
    let mut shape = Shape::new();
    for (from, length, other, level) in [(start.x, width, height, false), (start.y, height, width, true)] {
        let first = (from / GRID).floor() as i64;
        let count = (length / step).ceil() as i64 + 1;
        for at in first..=first + count {
            let strong = at.rem_euclid(sketch.grid_step as i64) == 0;
            if !strong && step < 10.0 {
                continue;
            }
            let place = (((at as f64 * GRID - from) * zoom).round() + 0.5) as f32;
            let (a, b) =
                if level { ([0.0, place], [other as f32, place]) } else { ([place, 0.0], [place, other as f32]) };
            shape = shape.stroke([a, b], 1.0, if strong { w.theme.line_strong.alpha(0.7) } else { w.theme.line });
        }
    }
    canvas(shape).key("grid").absolute(0.0, 0.0).size(width as f32, height as f32).inert()
}

impl Sketch {
    fn place(&self, x: f32, y: f32) -> Point {
        self.eye.to_sketch(pt(f64::from(x), f64::from(y)))
    }

    /// Returns the link that was pressed in a sketch that can only be read.
    fn on_drag(&mut self, id: Id<Self>, d: &Drag, w: &mut Window, tx: &mut Tx) -> Option<String> {
        let p = self.place(d.x, d.y);
        let keys = keys_of(tx.mods());
        let pointer = pointer_of(d.pointer_kind(), d.metrics());
        self.ui.keys = keys;
        self.ui.at = Some(pt(d.x.into(), d.y.into()));
        match d.phase {
            Phase::Down => {
                tx.focus(key(id, "canvas"), false);
                let before = self.tool;
                if let Some(what) = self.ui.picking.take() {
                    self.set_colour(what, &self.colour_at(p, w.theme.dark));
                    return None;
                }
                // The press that ended a text doesn't begin another one.
                let ended = self.ui.written.take().is_some_and(|at| tx.clock() - at < 0.05);
                if ended && self.tool == Tool::Text {
                    return None;
                }
                self.ui.link = self.readonly.then(|| self.link_at(p)).flatten();
                // The click that ends a line is no half of a double one.
                let selects = before == Tool::Select && self.multi.is_none();
                self.ui.double = std::mem::replace(&mut self.ui.selected, selects) && selects && d.clicks == 2;
                let pans = tx.button() == PointerButton::Middle || self.ui.space;
                let erases = d.metrics().is_some_and(|metrics| metrics.eraser) && !self.readonly;
                if pans {
                    self.tool = Tool::Hand;
                } else if erases {
                    self.before_eraser = Some(before);
                    self.tool = Tool::Eraser;
                }
                self.press(p, keys, pointer);
                if pans {
                    self.tool = before;
                }
                self.mark_trail(id, p, tx);
            }
            Phase::Move => {
                self.pull(p, keys, pointer);
                self.mark_trail(id, p, tx);
            }
            Phase::Up if d.cancelled() => {
                self.cancel();
                self.give_back_eraser();
            }
            Phase::Up => {
                self.release(p, keys, pointer);
                self.give_back_eraser();
                if let Some(link) = self.ui.link.take().filter(|_| d.dx.hypot(d.dy) < 4.0) {
                    return Some(link);
                }
                if std::mem::take(&mut self.ui.double) {
                    self.double_click(p, keys);
                }
                self.ui.cursor = self.hover(p, keys, pointer);
            }
        }
        self.look_at_writing(id, w, tx);
        None
    }

    fn give_back_eraser(&mut self) {
        if let Some(tool) = self.before_eraser.take() {
            self.tool = tool;
        }
    }

    /// Returns whether anything looks different now.
    fn on_hover(&mut self, at: &PointerEvent, tx: &mut Tx) -> bool {
        if self.gesture.is_some() {
            return false;
        }
        let p = self.place(at.x, at.y);
        self.ui.at = Some(pt(at.x.into(), at.y.into()));
        let look = |sketch: &Self| {
            let over = sketch.line.as_ref().map(|line| (line.over, line.over_middle, line.loose));
            (sketch.ui.cursor, over, sketch.suggested.clone(), sketch.guides.len())
        };
        let before = look(self);
        self.ui.cursor = self.hover(p, keys_of(tx.mods()), pointer_of(at.pointer_kind(), at.metrics()));
        self.multi.is_some()
            || self.in_hand.is_some()
            || self.line.as_ref().is_some_and(|line| line.loose)
            || !self.guides.is_empty()
            || look(self) != before
    }

    fn on_physical(&mut self, input: &PhysicalInput) {
        let mods = match input {
            PhysicalInput::Modifiers(mods) => *mods,
            PhysicalInput::Key { key: PhysicalKeyCode::Space, pressed: false, mods, .. } => {
                self.ui.space = false;
                *mods
            }
            PhysicalInput::FocusLost => {
                self.ui.space = false;
                Mods::default()
            }
            PhysicalInput::Key { .. } => return,
        };
        let keys = keys_of(mods);
        if !keys.command {
            self.finish_growing();
        }
        if !keys.alt {
            self.walk = Walk::default();
        }
        // Shift, Ctrl and Alt also change what is being dragged when the pointer rests.
        if std::mem::replace(&mut self.ui.keys, keys) != keys
            && let Some(at) = self.ui.at.filter(|_| self.gesture.is_some())
        {
            self.pull(self.eye.to_sketch(at), keys, Pointer::Mouse);
        }
    }

    fn on_wheel(&mut self, event: &WheelEvent) {
        let at = pt(f64::from(event.x), f64::from(event.y));
        if event.mods.cmd && !event.touch {
            self.wheel_zoom(at, f64::from(event.dy));
        } else if event.mods.shift && event.dx == 0.0 {
            self.scroll_by(f64::from(event.dy), 0.0);
        } else {
            self.scroll_by(f64::from(event.dx), f64::from(event.dy));
        }
    }

    /// The closer the view, the larger the steps.
    fn wheel_zoom(&mut self, at: Point, dy: f64) {
        let part = dy.clamp(-10.0, 10.0) / 100.0;
        let more = self.eye.zoom.max(1.0).log10() * dy.signum() * (dy.abs() / 20.0).min(1.0);
        self.zoom_at(self.eye.zoom + part + if dy == 0.0 { 0.0 } else { more }, at);
    }

    fn on_magnify(&mut self, event: &MagnifyEvent) {
        let at = pt(f64::from(event.x), f64::from(event.y));
        // A wheel with Control comes as a pinch: so much for a notch, or for a pixel.
        match event.ticks {
            Some(ticks) if event.wheel => self.wheel_zoom(at, f64::from(ticks) * 100.0),
            None if event.wheel => self.wheel_zoom(at, f64::from(event.delta) * 200.0),
            _ => self.zoom_at(self.eye.zoom * (1.0 + f64::from(event.delta)), at),
        }
    }

    /// The laser pointer leaves a trail that fades away.
    fn mark_trail(&mut self, id: Id<Self>, p: Point, tx: &mut Tx) {
        if !matches!(self.tool, Tool::Laser | Tool::Eraser)
            || self.gesture.as_ref().is_none_or(|gesture| gesture.is_panning())
        {
            return;
        }
        self.ui.trail.push((p, tx.clock()));
        if !std::mem::replace(&mut self.ui.trailing, true) {
            tasks::spawn(async move {
                let mut on = true;
                while on {
                    sleep(ms(24)).await;
                    on = with(move |w, tx| w.get_mut(id).is_some_and(|sketch| sketch.fade_trail(tx.clock()))).await;
                }
            });
        }
    }

    fn fade_trail(&mut self, now: f64) -> bool {
        self.ui.now = now;
        self.ui.trail.retain(|(_, at)| now - at < TRAIL);
        self.ui.trailing = !self.ui.trail.is_empty();
        self.ui.trailing
    }
}
