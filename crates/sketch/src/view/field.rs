//! The fields that lie over the canvas while a text or the name of a frame is written.

use huangnotes_base::fonts::{NORMAL, ui};
use huangnotes_base::ui::R1;
use huangnotes_base::{Id, Window};
use rune::tok::{OpticalSize, TextStyle};
use rune::{Align, El, Key, KeyEvent, TextEdit, Tx, text_input};

use super::{act, key, keys};
use crate::element::{Name, TextAlign};
use crate::math::pt;
use crate::select::TITLE;
use crate::state::Sketch;
use crate::{colour, fonts, svg, text};

/// So much can be written before the field gets its new width.
const AHEAD: f64 = 240.0;

pub fn view(id: Id<Sketch>, sketch: &Sketch, w: &Window) -> Option<El> {
    let writing = sketch.writing.as_ref()?;
    let t = &w.theme;
    let element = sketch.scene.get(&writing.id)?;
    let own = element.text()?;
    let zoom = sketch.eye.zoom;
    let coords = sketch.scene.coords(element);
    let container = sketch.scene.container_of(element);
    // Text that is broken into lines has a width of its own.
    let most = match container {
        Some(container) => Some(text::most_width(container, own)),
        None => (!own.auto_resize).then_some(element.width),
    };
    let wide = most.map_or(element.width * zoom + AHEAD, |most| most * zoom) as f32 + 2.0;
    let style = fonts::style(&own.font, own.size * zoom, own.line_height);
    let style = TextStyle { optical_size: OpticalSize::Fixed(own.size as f32), ..style };
    let align = match own.align {
        TextAlign::Center => Align::Center,
        TextAlign::Right => Align::End,
        _ => Align::Start,
    };
    let start = sketch.eye.to_screen(coords.start());
    let width = (element.width * zoom) as f32;
    let left = match align {
        Align::Center => (width - wide) / 2.0,
        Align::End => width - wide,
        _ => 0.0,
    };
    // Its letters stand where they stand on the canvas.
    let baseline = rune::text::measure_line_metrics("x", style, None).first().map_or(0.0, |line| line.baseline);
    let first = (svg::lines_of(element, own).first * zoom) as f32;
    let height = (element.height * zoom) as f32;
    let colour = colour::shown(&element.stroke, t.dark);
    let middle = pt(f64::from(width) / 2.0 - f64::from(left), f64::from(height) / 2.0);
    let field = text_input(&writing.edit, style)
        .key(key(id, "text"))
        .label("Text")
        .absolute(start.x as f32 + left, start.y as f32 + first - baseline)
        .size(wide, height + style.line_height)
        .align(align)
        .color(colour.color())
        .caret(colour.solid().color(), t.selection())
        .no_focus_ring()
        .instant_changes()
        .opacity((element.opacity / 100.0) as f32)
        .on_edit_opt(move |w: &mut Window| Some(&mut w.get_mut(id)?.writing.as_mut()?.edit))
        .on_input_change(move |w: &mut Window, tx: &mut Tx| {
            act(id, w, tx, |sketch, _, _| {
                sketch.written();
                sketch.typed();
            });
        })
        .on_focus_change(move |w: &mut Window, on, tx: &mut Tx| {
            // The lists of the panel take the keyboard as well, but the writing goes on after that.
            act(id, w, tx, |sketch, _, tx| {
                if !on && sketch.ui.open.is_none() && sketch.writing.is_some() {
                    sketch.finish_writing();
                    sketch.ui.written = Some(tx.clock());
                }
            });
        })
        .on_key_preview(move |w: &mut Window, event: &KeyEvent, tx: &mut Tx| keys::on_text_key(id, w, event, tx));
    let field = if most.is_some() { field.wrap_anywhere() } else { field };
    let field = if element.angle == 0.0 {
        field
    } else {
        let origin = (middle.x as f32 / wide, middle.y as f32 / (height + style.line_height).max(1.0));
        field.origin(origin.0, origin.1).rotate(element.angle as f32)
    };
    Some(field)
}

/// The name of a frame, where it is shown.
pub fn naming(id: Id<Sketch>, sketch: &Sketch, w: &Window) -> Option<El> {
    let (frame, edit) = sketch.ui.naming.as_ref()?;
    let t = &w.theme;
    let frame = sketch.scene.get(frame)?;
    let at = sketch.eye.to_screen(frame.at());
    let field = text_input(edit, ui(TITLE, NORMAL)).single_line().key(key(id, "frame-name")).label("Name of the frame");
    let field = field.absolute(at.x as f32 - 5.0, at.y as f32 - 28.0).w(220.0).h(24.0).px(4.0).align_y(Align::Center);
    Some(
        field
            .radius(R1)
            .fill(t.page)
            .border(1.0, t.accent)
            .no_focus_ring()
            .color(t.ink)
            .caret(t.accent, t.selection())
            .on_edit_opt(move |w: &mut Window| Some(&mut w.get_mut(id)?.ui.naming.as_mut()?.1))
            .on_focus_change(move |w: &mut Window, on, tx: &mut Tx| {
                if !on {
                    act(id, w, tx, |sketch, _, _| sketch.finish_naming(true));
                }
            })
            .on_key_preview(move |w: &mut Window, event: &KeyEvent, tx: &mut Tx| {
                let keep = match event.key {
                    Key::Enter => true,
                    Key::Escape => false,
                    _ => return false,
                };
                act(id, w, tx, |sketch, _, tx| {
                    sketch.finish_naming(keep);
                    tx.focus(key(id, "canvas"), false);
                });
                true
            }),
    )
}

impl Sketch {
    /// Gives the keyboard to a text that has just been begun.
    pub(super) fn look_at_writing(&mut self, id: Id<Self>, _: &mut Window, tx: &mut Tx) {
        if let Some(writing) = &mut self.writing
            && std::mem::take(&mut writing.fresh)
        {
            tx.focus_when_shown(key(id, "text"), false);
        }
        if self.ui.naming.is_some() && !tx.focused_path().is_some_and(|path| path.ends_with("frame-name")) {
            tx.focus_when_shown(key(id, "frame-name"), true);
        }
    }

    pub(super) fn begin_naming(&mut self, frame: &Name) {
        let Some(one) = self.scene.get(frame).filter(|one| one.is_frame()) else { return };
        let mut edit = TextEdit::new(svg::frame_title(one));
        (edit.anchor, edit.focus) = (0, edit.text.len());
        self.ui.naming = Some((frame.clone(), edit));
    }

    fn finish_naming(&mut self, keep: bool) {
        let Some((frame, edit)) = self.ui.naming.take() else { return };
        let same = self.scene.get(&frame).is_some_and(|one| svg::frame_title(one) == edit.text);
        if keep && !same {
            self.rename_frame(&frame, &edit.text);
        }
    }
}
