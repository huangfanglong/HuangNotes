//! What can be chosen for the elements that are selected, or for the next one.

use std::rc::Rc;

use huangnotes_base::fonts::{NORMAL, T2, ui};
use huangnotes_base::theme::Theme;
use huangnotes_base::ui::bars::fitted;
use huangnotes_base::ui::slider::{Range, slider};
use huangnotes_base::ui::{self, On, R2, R3};
use huangnotes_base::{Id, Window};
use rune::{Color, Cx, El, col, el, row, text};

use super::bar::{EDGE, aside};
use super::colours::{self, For};
use super::{Does, act, faces, key, marks};
use crate::arrange::Side;
use crate::bind::End;
use crate::element::{Arrowhead, Element, FillStyle, StrokeStyle, TRANSPARENT, TextAlign, VerticalAlign};
use crate::frames::{self, FrameChange};
use crate::state::{Sketch, frame_line};
use crate::style::{Change, Common, has_background, has_corners, has_dashes, has_stroke, has_width};
use crate::tool::{ArrowKind, Tool};

pub const WIDTH: f32 = 204.0;
/// Below the menu.
pub const TOP: f32 = 62.0;

const HEADS: [(Option<Arrowhead>, &str); 12] = [
    (None, "None"),
    (Some(Arrowhead::Arrow), "Arrow"),
    (Some(Arrowhead::Bar), "Bar"),
    (Some(Arrowhead::Circle), "Circle"),
    (Some(Arrowhead::CircleOutline), "Circle, hollow"),
    (Some(Arrowhead::Triangle), "Triangle"),
    (Some(Arrowhead::TriangleOutline), "Triangle, hollow"),
    (Some(Arrowhead::Diamond), "Diamond"),
    (Some(Arrowhead::DiamondOutline), "Diamond, hollow"),
    (Some(Arrowhead::CrowfootOne), "One"),
    (Some(Arrowhead::CrowfootMany), "Many"),
    (Some(Arrowhead::CrowfootOneOrMany), "One or many"),
];

struct Panel<'a> {
    id: Id<Sketch>,
    sketch: &'a Sketch,
    w: &'a Window,
    t: &'a Theme,
    targets: Vec<Rc<Element>>,
    chosen: Vec<Rc<Element>>,
}

/// One of several things in a row.
struct Choice {
    name: String,
    mark: El,
    on: bool,
    change: Change,
}

impl Panel<'_> {
    /// Whether what is selected, or what the tool draws, has something.
    fn has(&self, of: impl Fn(&Element) -> bool) -> bool {
        if self.targets.is_empty() {
            self.sketch.next_element().is_some_and(|one| of(&one))
        } else {
            self.targets.iter().any(|one| of(one))
        }
    }

    /// `key` stays the same, whatever the title says.
    fn section(&self, key: &'static str, title: &str, content: El) -> El {
        let title = text(title.to_owned()).font(ui(T2, NORMAL)).color(self.t.ink_3).a11y_hidden();
        col().key(key).w_full().gap(4.0).child(title).child(content)
    }

    fn choices(&self, name: &'static str, all: Vec<Choice>) -> El {
        let t = self.t;
        let one = |choice: Choice| {
            let Choice { name: label, mark, on, change } = choice;
            let base = el()
                .role("radio")
                .label(label.clone())
                .help(label.clone())
                .checked(on)
                .focusable(true)
                .press_on_return();
            let base = aside(base).key(key(self.id, &format!("{name}-{label}"))).size(30.0, 30.0).center().radius(R2);
            let base =
                if on { base.fill(t.tint).border(1.0, t.accent) } else { base.fill(t.well).hover_fill(t.side_over) };
            base.child(mark).does(self.id, move |sketch, _, _| sketch.restyle(&change))
        };
        let row = row().role("radiogroup").label(name).focus_group().w_full().flex_wrap().gap(5.0);
        self.section(name, name, row.children(all.into_iter().map(one)))
    }

    fn mark(&self) -> Color {
        self.t.ink
    }

    fn colour(&self, name: &'static str, what: For) -> El {
        self.section(name, name, colours::row(self.id, self.sketch, what, self.w))
    }

    fn fill(&self) -> El {
        let now =
            self.sketch.common(|one| has_background(one).then(|| one.fill.clone()), self.sketch.style.fill.clone());
        let all = [
            (FillStyle::Hachure, "Lines"),
            (FillStyle::CrossHatch, "Crossed lines"),
            (FillStyle::Zigzag, "Zigzag"),
            (FillStyle::Solid, "Solid"),
        ];
        let choice = |(fill, name): (FillStyle, &str)| Choice {
            name: name.into(),
            mark: marks::fill(&fill, self.mark()),
            on: now == Common::Same(fill.clone()),
            change: Change::Fill(fill),
        };
        self.choices("Fill", all.into_iter().map(choice).collect())
    }

    fn width(&self) -> El {
        let now = self.sketch.common(|one| has_width(one).then_some(one.stroke_width), self.sketch.style.stroke_width);
        let choice = |(width, name, thick): (f64, &str, f32)| Choice {
            name: name.into(),
            mark: marks::width(thick, self.mark()),
            on: now == Common::Same(width),
            change: Change::StrokeWidth(width),
        };
        self.choices(
            "Stroke width",
            [(1.0, "Thin", 1.2), (2.0, "Bold", 2.4), (4.0, "Extra bold", 4.0)].map(choice).into(),
        )
    }

    fn dashes(&self) -> El {
        let now = self
            .sketch
            .common(|one| has_dashes(one).then(|| one.stroke_style.clone()), self.sketch.style.stroke_style.clone());
        let all = [(StrokeStyle::Solid, "Solid"), (StrokeStyle::Dashed, "Dashed"), (StrokeStyle::Dotted, "Dotted")];
        let choice = |(style, name): (StrokeStyle, &str)| Choice {
            name: name.into(),
            mark: marks::dashes(&style, self.mark()),
            on: now == Common::Same(style.clone()),
            change: Change::StrokeStyle(style),
        };
        self.choices("Stroke style", all.map(choice).into())
    }

    fn roughness(&self) -> El {
        let now = self.sketch.common(|one| has_dashes(one).then_some(one.roughness), self.sketch.style.roughness);
        let choice = |(roughness, name): (f64, &str)| Choice {
            name: name.into(),
            mark: marks::roughness(roughness, self.mark()),
            on: now == Common::Same(roughness),
            change: Change::Roughness(roughness),
        };
        self.choices("Sloppiness", [(0.0, "Architect"), (1.0, "Artist"), (2.0, "Cartoonist")].map(choice).into())
    }

    fn corners(&self) -> El {
        let now =
            self.sketch.common(|one| has_corners(one).then_some(one.roundness.is_some()), self.sketch.style.round);
        let choice = |(round, name): (bool, &str)| Choice {
            name: name.into(),
            mark: marks::corner(round, self.mark()),
            on: now == Common::Same(round),
            change: Change::Round(round),
        };
        self.choices("Edges", [(false, "Sharp"), (true, "Round")].map(choice).into())
    }

    fn arrows(&self) -> El {
        let now = self.sketch.common(|one| one.is_arrow().then(|| kind_of(one)), self.sketch.style.arrow);
        let choice = |(kind, name): (ArrowKind, &str)| Choice {
            name: name.into(),
            mark: marks::arrow(kind, self.mark()),
            on: now == Common::Same(kind),
            change: Change::Arrow(kind),
        };
        let all = [(ArrowKind::Sharp, "Straight"), (ArrowKind::Round, "Curved"), (ArrowKind::Elbow, "With corners")];
        self.choices("Arrow type", all.map(choice).into())
    }

    fn heads(&self) -> El {
        let t = self.t;
        let one = |end: End, name: &'static str| {
            let style = &self.sketch.style;
            let next = if end == End::Start { style.start_head.clone() } else { style.end_head.clone() };
            let of = |one: &Element| {
                let linear = one.linear().filter(|_| one.is_arrow())?;
                Some(if end == End::Start { linear.start_head.clone() } else { linear.end_head.clone() })
            };
            let now = self.sketch.common(of, next).same();
            let label = now
                .as_ref()
                .map_or("Several", |now| HEADS.iter().find(|(head, _)| head == now).map_or("Dot", |(_, name)| name));
            let base = row().role("button").label(format!("{name}: {label}")).help(format!("{name}: {label}"));
            let base =
                aside(base.focusable(true).press_on_return()).key(key(self.id, name)).has_popup(rune::HasPopup::Menu);
            let mark = marks::head(now.flatten().as_ref(), end == End::Start, t.dark);
            let base = base.w(64.0).h(30.0).center().radius(R2).fill(t.well).hover_fill(t.side_over).child(mark);
            let (id, back) = (self.id, key(self.id, name));
            base.on_press(move |w: &mut Window, tx: &mut rune::Tx| {
                let entries = HEADS.into_iter().map(|(head, name)| {
                    let item = ui::menu::Item::new(name).run(move |w, tx| {
                        let change = Change::Head(end, head.clone());
                        act(id, w, tx, |sketch, _, _| sketch.restyle(&change));
                    });
                    item.into()
                });
                w.open_menu_for(key(id, "canvas"), ui::menu::At::Below(back.clone()), entries.collect(), tx);
            })
        };
        let pair = row()
            .gap(5.0)
            .child(one(End::Start, "Arrowhead at the start"))
            .child(one(End::End, "Arrowhead at the end"));
        self.section("Arrowheads", "Arrowheads", pair)
    }

    fn sizes(&self) -> El {
        let t = self.t;
        let now = self.sketch.common(|one| Some(one.text()?.size), self.sketch.style.font_size);
        let choice = |(size, name, letter): (f64, &str, &'static str)| Choice {
            name: name.into(),
            mark: text(letter).font(ui(T2, NORMAL)).color(t.ink).a11y_hidden(),
            on: now == Common::Same(size),
            change: Change::FontSize(size),
        };
        let all = [(16.0, "Small", "S"), (20.0, "Medium", "M"), (28.0, "Large", "L"), (36.0, "Very large", "XL")];
        self.choices("Font size", all.map(choice).into())
    }

    fn aligns(&self) -> El {
        let t = self.t;
        let now = self.sketch.common(|one| Some(one.text()?.align.clone()), self.sketch.style.align.clone());
        let choice = |(align, name, icon): (TextAlign, &str, &str)| Choice {
            name: name.into(),
            mark: huangnotes_base::icons::glyph(icon, 17.0, t.ink),
            on: now == Common::Same(align.clone()),
            change: Change::Align(align),
        };
        let all = [
            (TextAlign::Left, "Left", "text-align-left"),
            (TextAlign::Center, "Centre", "text-align-center"),
            (TextAlign::Right, "Right", "text-align-right"),
        ];
        self.choices("Text align", all.map(choice).into())
    }

    fn verticals(&self) -> El {
        let t = self.t;
        let of = |one: &Element| one.text().filter(|text| text.container.is_some()).map(|text| text.vertical.clone());
        let now = self.sketch.common(of, VerticalAlign::Middle);
        let choice = |(align, name, icon): (VerticalAlign, &str, &str)| Choice {
            name: name.into(),
            mark: huangnotes_base::icons::glyph(icon, 17.0, t.ink),
            on: now == Common::Same(align.clone()),
            change: Change::Vertical(align),
        };
        let all = [
            (VerticalAlign::Top, "Top", "align-top-simple"),
            (VerticalAlign::Middle, "Middle", "align-center-vertical-simple"),
            (VerticalAlign::Bottom, "Bottom", "align-bottom-simple"),
        ];
        self.choices("Height in the shape", all.map(choice).into())
    }

    fn opacity(&self) -> El {
        let now = self.sketch.common(|one| Some(one.opacity), self.sketch.style.opacity).same().unwrap_or(100.0);
        let id = self.id;
        let range = Range { min: 0.0, max: 100.0, step: 10.0 };
        let words = format!("{now} percent");
        let slide =
            slider(self.t, key(id, "opacity"), "Opacity", range, now as f32, &words, move |w, value, meant, tx| {
                act(id, w, tx, |sketch, _, _| {
                    let change = Change::Opacity(f64::from(value));
                    if meant { sketch.restyle(&change) } else { sketch.restyle_for_now(&change) }
                });
            });
        self.section("Opacity", &format!("Opacity {}%", now.round()), slide)
    }

    fn frame(&self) -> El {
        let (id, t) = (self.id, self.t);
        let line = frame_line(self.sketch, &self.chosen);
        let range = Range { min: 1.0, max: 20.0, step: 1.0 };
        let words = format!("{} pixels", line.width);
        let width = slider(
            t,
            key(id, "frame-width"),
            "Stroke width",
            range,
            line.width as f32,
            &words,
            move |w, value, meant, tx| {
                act(id, w, tx, |sketch, _, _| {
                    sketch.change_frames(&FrameChange { width: Some(f64::from(value)), ..FrameChange::default() });
                    if meant {
                        sketch.settle();
                    }
                });
            },
        );
        let mut all = col().key("Frame").w_full().gap(14.0).child(self.section(
            "Stroke width",
            &format!("Stroke width {}", line.width),
            width,
        ));
        if let Some(first) = self.chosen.iter().find(|one| one.is_frame()) {
            let fits = frames::fits(first);
            let fit = ui::toggle(t, fits, "Fit to contents", None).key(key(id, "frame-fit"));
            all = all.child(aside(fit).does(id, move |sketch, _, _| {
                sketch.change_frames(&FrameChange { fit: Some(!fits), ..FrameChange::default() });
                sketch.settle();
            }));
        }
        all
    }

    /// A row of buttons that do something at once.
    fn buttons(&self, name: &'static str, all: Vec<El>) -> El {
        self.section(name, name, row().w_full().flex_wrap().gap(3.0).children(all))
    }

    fn button(
        &self,
        icon: &str,
        label: &str,
        keys: Option<&str>,
        run: impl Fn(&mut Sketch, &mut Window, &mut rune::Tx) + 'static,
    ) -> El {
        let base = ui::with_keys(ui::icon_button(self.t, On::Page, icon, label, 17.0, false), keys);
        aside(base).key(key(self.id, label)).does(self.id, run)
    }

    fn layers(&self) -> El {
        let all = vec![
            self.button("arrow-line-down", "Send to back", Some("Mod+Shift+["), |sketch, _, _| {
                sketch.shift(false, true)
            }),
            self.button("arrow-down", "Send backward", Some("Mod+["), |sketch, _, _| sketch.shift(false, false)),
            self.button("arrow-up", "Bring forward", Some("Mod+]"), |sketch, _, _| sketch.shift(true, false)),
            self.button("arrow-line-up", "Bring to front", Some("Mod+Shift+]"), |sketch, _, _| {
                sketch.shift(true, true)
            }),
        ];
        self.buttons("Layers", all)
    }

    fn align(&self) -> El {
        let by = |across: bool, side: Side| {
            move |sketch: &mut Sketch, _: &mut Window, _: &mut rune::Tx| sketch.align(across, side)
        };
        let mut all = vec![
            self.button("align-left", "Align left", Some("Mod+Shift+ArrowLeft"), by(true, Side::Start)),
            self.button("align-center-horizontal", "Centre horizontally", None, by(true, Side::Middle)),
            self.button("align-right", "Align right", Some("Mod+Shift+ArrowRight"), by(true, Side::End)),
            self.button("align-top", "Align top", Some("Mod+Shift+ArrowUp"), by(false, Side::Start)),
            self.button("align-center-vertical", "Centre vertically", None, by(false, Side::Middle)),
            self.button("align-bottom", "Align bottom", Some("Mod+Shift+ArrowDown"), by(false, Side::End)),
        ];
        if self.sketch.can_distribute() {
            all.push(self.button("columns", "Distribute horizontally", None, |sketch, _, _| sketch.distribute(true)));
            all.push(self.button("rows", "Distribute vertically", None, |sketch, _, _| sketch.distribute(false)));
        }
        self.buttons("Align", all)
    }

    fn actions(&self) -> El {
        let (sketch, id) = (self.sketch, self.id);
        let mut all = vec![
            self.button("copy", "Duplicate", Some("Mod+D"), |sketch, _, _| sketch.duplicate()),
            self.button("trash", "Delete", Some("Delete"), |sketch, _, _| sketch.delete_picked()),
        ];
        if sketch.can_group() {
            all.push(self.button("bounding-box", "Group", Some("Mod+G"), |sketch, _, _| sketch.group()));
        }
        if !sketch.groups.is_empty() {
            all.push(self.button("selection-slash", "Ungroup", Some("Mod+Shift+G"), |sketch, _, _| sketch.ungroup()));
        }
        if let [one] = &self.chosen[..] {
            all.push(self.button("link-simple", "Link", Some("Mod+K"), move |sketch, _, tx| sketch.open_link(id, tx)));
            if one.is_image() {
                all.push(self.button("crop", "Crop", Some("Enter"), |sketch, _, _| sketch.begin_cropping()));
            }
            if one.is_linear() && !one.is_elbow() {
                all.push(self.button("bezier-curve", "Change the points", Some("Mod+Enter"), |sketch, _, _| {
                    sketch.open_line(true)
                }));
            }
        }
        self.buttons("Actions", all)
    }

    fn all(&self) -> Vec<El> {
        let sketch = self.sketch;
        if sketch.about_frames() {
            let mut all = vec![self.colour("Stroke", For::Stroke), self.frame()];
            if !self.chosen.is_empty() {
                all.extend([self.opacity(), self.layers()]);
                all.extend(sketch.can_align().then(|| self.align()));
                all.push(self.actions());
            }
            return all;
        }
        let mut all = Vec::new();
        let filled = |one: &Element| has_background(one) && &*one.background != TRANSPARENT;
        all.extend(self.has(has_stroke).then(|| self.colour("Stroke", For::Stroke)));
        all.extend(self.has(has_background).then(|| self.colour("Background", For::Background)));
        all.extend(self.has(filled).then(|| self.fill()));
        all.extend(self.has(has_width).then(|| self.width()));
        all.extend(self.has(has_dashes).then(|| self.dashes()));
        all.extend(self.has(has_dashes).then(|| self.roughness()));
        all.extend(self.has(has_corners).then(|| self.corners()));
        all.extend(self.has(Element::is_arrow).then(|| self.arrows()));
        if self.has(Element::is_text) {
            all.push(self.section("Font family", "Font family", faces::button(self.id, sketch, self.w)));
            all.extend([self.sizes(), self.aligns()]);
        }
        let in_shape = |one: &Element| {
            one.container().is_some_and(|holder| sketch.scene.get(holder).is_some_and(|one| !one.is_arrow()))
        };
        all.extend(self.targets.iter().any(|one| in_shape(one)).then(|| self.verticals()));
        all.extend(self.has(Element::is_arrow).then(|| self.heads()));
        all.push(self.opacity());
        if !self.chosen.is_empty() && sketch.writing.is_none() {
            all.push(self.layers());
            all.extend(sketch.can_align().then(|| self.align()));
            all.push(self.actions());
        }
        all
    }
}

pub fn kind_of(arrow: &Element) -> ArrowKind {
    if arrow.is_elbow() {
        ArrowKind::Elbow
    } else if arrow.roundness.is_some() {
        ArrowKind::Round
    } else {
        ArrowKind::Sharp
    }
}

pub fn view(id: Id<Sketch>, sketch: &Sketch, w: &Window, _: &mut Cx<Window>) -> Option<El> {
    let t = &w.theme;
    let (targets, chosen) = (sketch.targets(), sketch.chosen());
    if !sketch.has_looks() || sketch.ui.zen {
        return None;
    }
    let narrow = sketch.is_narrow();
    if narrow && !sketch.ui.panel {
        return None;
    }
    let panel = Panel { id, sketch, w, t, targets, chosen };
    let height = sketch.room.map_or(600.0, |(_, height)| height as f32);
    let base = col().key(key(id, "panel")).role("region").label("Properties");
    let base = base.hit().radius(R3).border(1.0, t.line).fill(t.page).preserve_focus_on_press(true).clip_rounded(R3);
    if narrow {
        // Below the drawing, its parts beside each other.
        let parts = panel.all().into_iter().map(|part| part.w(WIDTH - 26.0));
        let inside = row().w_full().flex_wrap().gap(12.0).padding(12.0).children(parts);
        let base = base.max_h((height * 0.45).max(120.0)).pin(Some(EDGE), None, Some(EDGE), Some(62.0));
        return Some(base.child(fitted(t, key(id, "panel-rows"), inside)));
    }
    let (top, inside) = (sketch.top(), col().w_full().gap(14.0).padding(12.0).children(panel.all()));
    let base = base.absolute(EDGE, top).w(WIDTH).max_h((height - top - 62.0).max(120.0));
    Some(base.child(fitted(t, key(id, "panel-rows"), inside)))
}

impl Sketch {
    /// Whether there is anything whose look can be chosen now.
    pub(super) fn has_looks(&self) -> bool {
        self.cropping.is_none() && (self.tool.draws() || !self.targets().is_empty())
    }

    /// What the tool would draw next.
    fn next_element(&self) -> Option<Element> {
        use crate::element::{Freedraw, Kind, Linear};
        let kind = match self.tool {
            Tool::Rectangle => Kind::Rectangle,
            Tool::Diamond => Kind::Diamond,
            Tool::Ellipse => Kind::Ellipse,
            Tool::Arrow => Kind::Arrow(Linear::default()),
            Tool::Line => Kind::Line(Linear::default()),
            Tool::Freedraw => Kind::Freedraw(Freedraw::default()),
            Tool::Text => Kind::Text(self.style.words("")),
            _ => return None,
        };
        Some(self.style.draw(kind, crate::math::pt(0.0, 0.0)))
    }

    pub(crate) fn can_distribute(&self) -> bool {
        self.can_align() && self.scene.units(&self.picked) > 2
    }
}
