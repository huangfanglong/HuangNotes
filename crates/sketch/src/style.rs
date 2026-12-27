//! How the selected elements look, and changing it: `actionProperties.tsx` and
//! `actionStyles.ts` of Excalidraw 0.18 (MIT).

use std::collections::HashSet;
use std::rc::Rc;

use huangnotes_base::Window;

use crate::bind::End;
use crate::element::{Arrowhead, Colour, Element, FillStyle, Font, Kind, StrokeStyle, TextAlign, VerticalAlign};
use crate::fonts;
use crate::frames::{FrameChange, Frames, Line};
use crate::math::round;
use crate::state::Sketch;
use crate::tool::{ArrowKind, Tool};

/// One thing that is different from now on.
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    Stroke(Colour),
    Background(Colour),
    Fill(FillStyle),
    StrokeWidth(f64),
    StrokeStyle(StrokeStyle),
    Roughness(f64),
    Opacity(f64),
    Round(bool),
    Arrow(ArrowKind),
    Head(End, Option<Arrowhead>),
    Font(Font),
    FontSize(f64),
    /// A little larger, or smaller.
    FontStep(bool),
    Align(TextAlign),
    Vertical(VerticalAlign),
}

/// What elements have in common, for the panel.
#[derive(Clone, Debug, PartialEq)]
pub enum Common<T> {
    Same(T),
    Several,
}

impl<T> Common<T> {
    pub fn same(self) -> Option<T> {
        if let Self::Same(value) = self { Some(value) } else { None }
    }
}

pub fn has_stroke(one: &Element) -> bool {
    matches!(
        one.kind,
        Kind::Rectangle
            | Kind::Diamond
            | Kind::Ellipse
            | Kind::Line(_)
            | Kind::Arrow(_)
            | Kind::Freedraw(_)
            | Kind::Text(_)
            | Kind::Embeddable
    )
}

pub fn has_background(one: &Element) -> bool {
    matches!(
        one.kind,
        Kind::Rectangle
            | Kind::Diamond
            | Kind::Ellipse
            | Kind::Line(_)
            | Kind::Freedraw(_)
            | Kind::Embeddable
            | Kind::Iframe
    )
}

pub fn has_width(one: &Element) -> bool {
    has_stroke(one) && !one.is_text()
}

pub fn has_dashes(one: &Element) -> bool {
    has_width(one) && !one.is_freedraw()
}

pub fn has_corners(one: &Element) -> bool {
    matches!(
        one.kind,
        Kind::Rectangle | Kind::Diamond | Kind::Line(_) | Kind::Image(_) | Kind::Embeddable | Kind::Iframe
    )
}

impl Sketch {
    /// The elements that a change is for: the text that is written, or what is selected
    /// together with its texts.
    pub(crate) fn targets(&self) -> Vec<Rc<Element>> {
        if let Some(writing) = &self.writing {
            return self.scene.get(&writing.id).into_iter().cloned().collect();
        }
        let picked = |one: &&Rc<Element>| {
            self.picked.contains(&one.id) || one.container().is_some_and(|holder| self.picked.contains(holder))
        };
        self.scene.live().filter(picked).cloned().collect()
    }

    /// What all targets have that have it at all, or what the next element will have.
    pub(crate) fn common<T: PartialEq>(&self, of: impl Fn(&Element) -> Option<T>, next: T) -> Common<T> {
        let mut found = None;
        for value in self.targets().iter().filter_map(|one| of(one)) {
            match &found {
                None => found = Some(value),
                Some(first) if *first != value => return Common::Several,
                Some(_) => {}
            }
        }
        Common::Same(found.unwrap_or(next))
    }

    pub(crate) fn restyle(&mut self, change: &Change) {
        self.restyle_for_now(change);
        self.settle();
    }

    /// The same without a step to go back, as long as a slider moves.
    pub(crate) fn restyle_for_now(&mut self, change: &Change) {
        let targets = self.targets();
        self.remember(change, &targets);
        let mut frames = FrameChange::default();
        for one in &targets {
            if one.is_frame() {
                match change {
                    Change::Stroke(colour) => frames.colour = Some(colour.clone()),
                    Change::StrokeWidth(width) => frames.width = Some(*width),
                    Change::Opacity(opacity) => {
                        self.scene.change(&one.id, |one| one.opacity = *opacity);
                    }
                    _ => {}
                }
            } else {
                self.restyle_one(one, change);
            }
        }
        if frames != FrameChange::default() {
            self.change_frames(&frames);
        }
    }

    /// The next element that is drawn looks like this, too.
    fn remember(&mut self, change: &Change, targets: &[Rc<Element>]) {
        let style = &mut self.style;
        match change.clone() {
            Change::Stroke(colour) => style.stroke = colour,
            Change::Background(colour) => style.background = colour,
            Change::Fill(fill) => style.fill = fill,
            Change::StrokeWidth(width) => style.stroke_width = width,
            Change::StrokeStyle(dashes) => style.stroke_style = dashes,
            Change::Roughness(roughness) => style.roughness = roughness,
            Change::Opacity(opacity) => style.opacity = opacity,
            Change::Round(round) => style.round = round,
            Change::Arrow(kind) => style.arrow = kind,
            Change::Head(End::Start, head) => style.start_head = head,
            Change::Head(End::End, head) => style.end_head = head,
            Change::Font(font) => style.font = font,
            Change::FontSize(size) => style.font_size = size,
            Change::FontStep(larger) => {
                let sizes: Vec<f64> =
                    targets.iter().filter_map(|one| Some(stepped(one.text()?.size, larger))).collect();
                match sizes[..] {
                    [] => style.font_size = stepped(style.font_size, larger),
                    [first, ..] if sizes.iter().all(|size| *size == first) => style.font_size = first,
                    _ => {}
                }
            }
            Change::Align(align) => style.align = align,
            Change::Vertical(_) => {}
        }
    }

    fn restyle_one(&mut self, one: &Rc<Element>, change: &Change) {
        let id = &one.id;
        let label = one.container().is_some();
        match change {
            Change::Stroke(colour) if has_stroke(one) => {
                self.scene.change(id, |one| one.stroke = colour.clone());
            }
            Change::Background(colour) if !label => {
                self.scene.change(id, |one| one.background = colour.clone());
            }
            Change::Fill(fill) if !label => {
                self.scene.change(id, |one| one.fill = fill.clone());
            }
            Change::StrokeWidth(width) if !label => {
                self.scene.change(id, |one| one.stroke_width = *width);
            }
            Change::StrokeStyle(dashes) if !label => {
                self.scene.change(id, |one| one.stroke_style = dashes.clone());
            }
            Change::Roughness(roughness) if !label => {
                // Drawn anew by another hand.
                self.scene.change(id, |one| (one.roughness, one.seed) = (*roughness, crate::chance::integer()));
            }
            Change::Opacity(opacity) => {
                self.scene.change(id, |one| one.opacity = *opacity);
            }
            Change::Round(round) if !label && !one.is_arrow() => {
                self.scene.change(id, |one| one.roundness = if *round { one.usual_roundness() } else { None });
            }
            Change::Arrow(kind) if one.is_arrow() => {
                self.set_arrow_kind(id, *kind == ArrowKind::Elbow, *kind == ArrowKind::Round);
                self.scene.follow_container(id, true, false);
            }
            Change::Head(end, head) if one.is_arrow() => {
                self.scene.change(id, |one| {
                    if let Some(linear) = one.linear_mut() {
                        match end {
                            End::Start => linear.start_head = head.clone(),
                            End::End => linear.end_head = head.clone(),
                        }
                    }
                });
            }
            Change::Font(_) | Change::FontSize(_) | Change::FontStep(_) | Change::Align(_) | Change::Vertical(_) => {
                self.restyle_text(one, change);
            }
            _ => {}
        }
    }

    fn restyle_text(&mut self, one: &Rc<Element>, change: &Change) {
        let Some(own) = one.text() else { return };
        self.scene.change(&one.id, |one| {
            let Some(text) = one.text_mut() else { return };
            match change {
                Change::Font(font) => {
                    text.font = font.clone();
                    text.line_height = fonts::metrics_of(font).line_height;
                }
                Change::FontSize(size) => text.size = *size,
                Change::FontStep(larger) => text.size = stepped(text.size, *larger),
                Change::Align(align) => text.align = align.clone(),
                Change::Vertical(vertical) if text.container.is_some() => text.vertical = vertical.clone(),
                _ => {}
            }
        });
        self.scene.redraw_text(&one.id);
        let resized = matches!(change, Change::FontSize(_) | Change::FontStep(_));
        if resized && own.container.is_none() && own.auto_resize {
            // It grows from where its lines start, and to both sides up and down.
            self.scene.change(&one.id, |now| {
                let more = one.width - now.width;
                now.x = one.x
                    + match own.align {
                        TextAlign::Center => more / 2.0,
                        TextAlign::Right => more,
                        _ => 0.0,
                    };
                now.y = one.y + (one.height - now.height) / 2.0;
            });
        }
        if let Some(container) = own.container.clone() {
            self.heights.remove(&container);
            self.scene.follow(&container, &HashSet::new(), None);
        }
        self.scene.follow(&one.id, &HashSet::new(), None);
    }

    /// Changes the selected frames, and the ones that are drawn from now on.
    pub(crate) fn change_frames(&mut self, change: &FrameChange) {
        let chosen: Vec<Rc<Element>> = self.chosen().into_iter().filter(|one| one.is_frame()).collect();
        if change.fit.is_none() {
            let before = crate::state::frame_line(self, &chosen);
            self.frames.next = Some(Line {
                colour: change.colour.clone().unwrap_or(before.colour),
                width: change.width.unwrap_or(before.width),
            });
        }
        for frame in chosen {
            Frames::change(&mut self.scene, &frame.id, change);
        }
        self.frames.forget();
    }

    /// Whether the panel is about frames only.
    pub(crate) fn about_frames(&self) -> bool {
        let chosen = self.chosen();
        if chosen.is_empty() { self.tool == Tool::Frame } else { chosen.iter().all(|one| one.is_frame()) }
    }

    /// Keeps how the first selected element looks.
    pub(crate) fn copy_style(&mut self, w: &mut Window) {
        let Some(one) = self.chosen().first().cloned() else { return };
        let label = self.scene.label_of(&one).cloned();
        w.set(CopiedStyle(one, label));
        w.toast("Copied the style.");
    }

    pub(crate) fn paste_style(&mut self, w: &Window) {
        if !w.has::<CopiedStyle>() {
            return;
        }
        let CopiedStyle(from, label) = w.the::<CopiedStyle>();
        for one in self.targets() {
            let from = if one.container().is_some() { label.as_ref() } else { Some(from) };
            let Some(from) = from else { continue };
            self.scene.change(&one.id, |one| {
                if one.is_frame() {
                    one.opacity = from.opacity;
                    return;
                }
                (one.background, one.stroke, one.fill) =
                    (from.background.clone(), from.stroke.clone(), from.fill.clone());
                (one.stroke_width, one.stroke_style) = (from.stroke_width, from.stroke_style.clone());
                (one.opacity, one.roughness) = (from.opacity, from.roughness);
                one.roundness = from.roundness.and_then(|own| {
                    let usual = one.usual_roundness()?;
                    Some(if usual.kind == own.kind { own } else { usual })
                });
                if let (Some(text), Some(own)) = (one.text_mut(), from.text()) {
                    (text.size, text.font, text.line_height) = (own.size, own.font.clone(), own.line_height);
                    text.align = own.align.clone();
                }
                if from.is_arrow()
                    && one.is_arrow()
                    && let (Some(linear), Some(own)) = (one.linear_mut(), from.linear())
                {
                    (linear.start_head, linear.end_head) = (own.start_head.clone(), own.end_head.clone());
                }
            });
            if one.is_text() {
                self.scene.redraw_text(&one.id);
            }
            if one.is_frame() {
                let line = FrameChange { colour: Some(from.stroke.clone()), ..FrameChange::default() };
                Frames::change(&mut self.scene, &one.id, &line);
            }
        }
        self.settle();
    }
}

/// How the element looked whose style was copied, and its text.
struct CopiedStyle(Rc<Element>, Option<Rc<Element>>);

fn stepped(size: f64, larger: bool) -> f64 {
    const STEP: f64 = 1.1;
    round(if larger { size * STEP } else { size / STEP }).max(1.0)
}
